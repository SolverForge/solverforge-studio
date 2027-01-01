#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QUrl>
#include <QTimer>

#include <emscripten.h>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <emscripten/val.h>

extern "C" bool studio_web_initialize();
extern "C" void studio_complete(void *, const char *, size_t);

// Rust owns the callback until this one-shot reply is delivered. Never
// block the browser thread or put workspace credentials in the WASM heap.
static void postRequest(void *callback, const QByteArray &body, unsigned retries)
{
    static QNetworkAccessManager network;
    const auto origin = emscripten::val::global("location")["origin"].as<std::string>();
    QNetworkRequest request(QUrl(QString::fromStdString(origin) + "/api/ui"));
    request.setHeader(QNetworkRequest::ContentTypeHeader, "application/json");
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::ManualRedirectPolicy);
    auto *reply = network.post(request, body);
    QObject::connect(reply, &QNetworkReply::finished, reply, [reply, callback, body, retries] {
        const auto status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        // Retry only cursor reads. Never replay a prompt or a project write.
        if (retries && (!status || status == 429 || status >= 500)) {
            reply->deleteLater();
            QTimer::singleShot(250 << (5 - retries), [callback, body, retries] {
                postRequest(callback, body, retries - 1);
            });
            return;
        }
        const auto bytes = reply->readAll();
        studio_complete(callback, bytes.constData(), bytes.size());
        reply->deleteLater();
    });
}

extern "C" void studio_request(void *callback, const char *data, size_t size, int poll)
{
    postRequest(callback, QByteArray(data, size), poll ? 5 : 0);
}

extern "C" EMSCRIPTEN_KEEPALIVE void studio_picker_reply(void *callback, const char *data, size_t size)
{
    studio_complete(callback, data, size);
}

// The browser owns the selection. Only copy supported project inputs;
// never send the browser's fake local path to the appliance.
EM_JS(void, studio_pick, (void *callback, int mode), {
    const input = document.createElement('input');
    input.type = 'file';
    input.hidden = true;
    input.webkitdirectory = mode === 1;
    input.multiple = mode === 4 || mode === 5;
    if (mode === 5) input.accept = '.png,.jpeg,.jpg,.gif,.webp';
    if (mode === 2 || mode === 3) input.accept = '.json';
    document.body.append(input);
    function finish(value) {
        input.remove();
        const text = JSON.stringify(value);
        const size = lengthBytesUTF8(text);
        const ptr = _malloc(size + 1);
        stringToUTF8(text, ptr, size + 1);
        _studio_picker_reply(callback, ptr, size);
        _free(ptr);
    }
    input.oncancel = () => finish({ok:false, error:'Selection cancelled'});
    input.onchange = async () => {
        const files = [];
        let size = 0;
        try {
            for (const file of input.files) {
                const parts = mode === 1 ? file.webkitRelativePath.split('/').slice(1) : [file.name];
                if (parts.some(s => s.startsWith('.') || ['target','node_modules'].includes(s))) continue;
                if (mode === 5) {
                    if (!/[.](png|jpeg|jpg|gif|webp)$/i.test(file.name)) throw Error('Choose PNG, JPEG, GIF or WebP');
                } else if (!/[.](json|lp|mps|toml|rs|md|txt|csv|sol|lock)$/i.test(file.name) ||
                    /^(credentials|secrets?|auth|tokens?)[.]/i.test(file.name)) continue;
                size += file.size;
                files.push({file, name:parts.join('/')});
            }
            if (mode === 5 && files.length > 10) throw Error('Attach up to ten images');
            if (!files.length || files.length > 512 || size > 10485760)
                throw Error('Choose 1–512 project files, up to 10 MiB total');
            if (mode === 3) return finish({ok:true, text:await files[0].file.text()});
            for (const entry of files) {
                entry.data = await new Promise((resolve, reject) => {
                    const reader = new FileReader();
                    reader.onload = () => resolve(reader.result.split(',')[1]);
                    reader.onerror = () => reject(Error('Could not read ' + entry.name));
                    reader.readAsDataURL(entry.file);
                });
                delete entry.file;
            }
        } catch (error) { return finish({ok:false, error:error.message}); }
        finish({ok:true, files});
    };
    input.click();
});

EM_JS(void, studio_download, (const char *bytes, size_t size, const char *name, size_t count), {
    const data = Uint8Array.from(atob(UTF8ToString(bytes, size)), c => c.charCodeAt(0));
    const link = document.createElement('a');
    link.href = URL.createObjectURL(new Blob([data], {type:'application/octet-stream'}));
    link.download = UTF8ToString(name, count);
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 30000);
});

int main(int argc, char **argv)
{
    // The browser owns the event loop after main returns. Both Qt objects
    // must live for the lifetime of the module, not this stack frame.
    static QGuiApplication app(argc, argv);
    if (!studio_web_initialize())
        return 1;
    static QQmlApplicationEngine engine;
    const auto query = emscripten::val::global("location")["search"].as<std::string>();
    engine.load(QUrl(query == "?workspace"
        ? QStringLiteral("qrc:/qt/qml/ai/solverforge/studio/qml/Main.qml")
        : QStringLiteral("qrc:/Instruments.qml")));
    return engine.rootObjects().isEmpty() ? 1 : 0;
}
