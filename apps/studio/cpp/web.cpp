#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QUrl>

extern "C" bool studio_web_initialize();

int main(int argc, char **argv)
{
    // The browser owns the event loop after main returns. Both Qt objects
    // must live for the lifetime of the module, not this stack frame.
    static QGuiApplication app(argc, argv);
    if (!studio_web_initialize())
        return 1;
    static QQmlApplicationEngine engine;
    engine.load(QUrl(QStringLiteral("qrc:/Instruments.qml")));
    return engine.rootObjects().isEmpty() ? 1 : 0;
}
