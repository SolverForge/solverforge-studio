#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QUrl>

#include <emscripten.h>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <emscripten/val.h>

extern "C" bool studio_web_initialize();
extern "C" void studio_complete(void *, const char *, size_t);

// Rust owns the callback until this one-shot reply is delivered. Never
// block the browser thread or put workspace credentials in the WASM heap.
extern "C" void studio_request(void *callback, const char *data, size_t size)
{
    static QNetworkAccessManager network;
    const auto origin = emscripten::val::global("location")["origin"].as<std::string>();
    QNetworkRequest request(QUrl(QString::fromStdString(origin) + "/api/ui"));
    request.setHeader(QNetworkRequest::ContentTypeHeader, "application/json");
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::ManualRedirectPolicy);
    auto *reply = network.post(request, QByteArray(data, size));
    QObject::connect(reply, &QNetworkReply::finished, reply, [reply, callback] {
        const auto bytes = reply->readAll();
        studio_complete(callback, bytes.constData(), bytes.size());
        reply->deleteLater();
    });
}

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
