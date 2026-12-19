// Test-only Qt bridge loaded by ci/catalog-keys.sh into the real desktop process.
#include <QGuiApplication>
#include <QQuickWindow>
#include <QQuickItem>
#include <QJSValue>
#include <QTest>
#include <QTimer>

void exerciseSchedule(QQuickWindow *desktop);
void exerciseVolume(QQuickWindow *desktop);
void exerciseRouteGaps(QQuickWindow *desktop);
void exerciseMapStyles(QQuickWindow *desktop);

namespace {
QQuickItem *volume(QQuickItem *item) {
    if (!item || !item->isVisible()) return nullptr;
    if (item->property("bins").isValid() && item->property("yaw").isValid()) return item;
    for (auto *child : item->childItems()) {
        if (auto *view = volume(child)) return view;
    }
    return nullptr;
}

void exerciseLoad(QQuickWindow *window) {
    QQuickItem *scene = nullptr;
    if (!QTest::qWaitFor([&] {
        scene = volume(window->contentItem());
        return scene && scene->property("bins").value<QJSValue>().property("length").toInt() == 2;
    }, 10000)) qFatal("Load did not open");
    auto key = [window](Qt::Key k) { QTest::keyClick(window, k); };
    auto *strip = scene->findChild<QQuickItem *>("loadVolume");
    if (!strip) qFatal("Missing load volume");
    // The ListView focus scope forwards focus to its current delegate.
    for (int i = 0; i < 80 && !strip->hasActiveFocus(); ++i) key(Qt::Key_Tab);
    if (!strip->hasActiveFocus()) qFatal("Tab did not reach the 3D load");
    auto select = [&](Qt::Key k, const QString &id) {
        key(k);
        if (scene->property("selection").toString() != id) qFatal("Wrong load selection: expected %s", qPrintable(id));
    };
    select(Qt::Key_Right, "C-100");
    select(Qt::Key_Right, "C-101");
    select(Qt::Key_Left, "C-100");
    const double yaw = scene->property("yaw").toDouble();
    key(Qt::Key_Right);
    scene->setProperty("yaw", yaw + 0.4);
    QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
    if (scene->property("selection").toString() != "C-100" || scene->property("yaw").toDouble() != yaw)
        qFatal("Back did not restore both load selection and camera");
    qInfo() << "Tab and arrows selected C-100, C-101, C-100 in 3D";
    QCoreApplication::quit();
}

QQuickItem *catalog(QQuickItem *item) {
    if (!item || !item->isVisible()) return nullptr;
    if (item->property("shownModels").isValid()) return item;
    for (auto *child : item->childItems()) {
        if (auto *view = catalog(child)) return view;
    }
    return nullptr;
}

void exercise() {
    auto *window = qobject_cast<QQuickWindow *>(QGuiApplication::focusWindow());
    if (!window) qFatal("Desktop has no active window");
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Schedule") return exerciseSchedule(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Volume") return exerciseVolume(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Routes") return exerciseRouteGaps(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Map") return exerciseMapStyles(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Load") return exerciseLoad(window);
    auto key = [window](Qt::Key k) { QTest::keyClick(window, k); };
    QTest::keyClick(window, Qt::Key_P, Qt::ControlModifier);
    for (auto k : {Qt::Key_M, Qt::Key_O, Qt::Key_D, Qt::Key_E, Qt::Key_L, Qt::Key_S}) key(k);
    key(Qt::Key_Return);
    if (!QTest::qWaitFor([&] { return catalog(window->contentItem()) != nullptr; }, 3000))
        qFatal("Palette did not open Models");
    auto *view = catalog(window->contentItem());
    auto shown = [view]() { return view->property("shownModels").value<QJSValue>().property("length").toInt(); };
    if (!QTest::qWaitFor([&] { return shown() == 4; }, 15000)) qFatal("Stock models did not load");
    key(Qt::Key_Slash);
    key(Qt::Key_Z);
    key(Qt::Key_Z);
    if (view->property("modelQuery").toString() != "zz" || shown() != 0) qFatal("Search did not filter the models");
    key(Qt::Key_Escape);
    if (!view->property("modelQuery").toString().isEmpty() || shown() != 4) qFatal("Escape did not restore the catalog");
    key(Qt::Key_Tab);
    auto *row = window->activeFocusItem();
    // Qt can expose a Repeater delegate's modelData as a JS object or a native map.
    auto data = row ? row->property("modelData") : QVariant();
    if (data.isValid() && data.metaType() == QMetaType::fromType<QJSValue>())
        data = data.value<QJSValue>().toVariant();
    const auto id = data.toMap().value("id").toString();
    const auto first = view->property("shownModels").value<QJSValue>().property(0).property("id").toString();
    if (id.isEmpty() || id != first) qFatal("Tab did not focus the first model row: %s", row ? row->metaObject()->className() : "no focus");
    const auto button = qEnvironmentVariable("STUDIO_TEST_KEY");
    key(button == "Space" ? Qt::Key_Space : button == "Enter" ? Qt::Key_Enter : Qt::Key_Return);
    if (!QTest::qWaitFor([&] { return view->property("modelId").toString() == id && view->property("card").value<QJSValue>().isObject(); }, 10000))
        qFatal("Activation did not load the focused model");
    qInfo().noquote() << "Escape, Tab," << button << "opened" << id;
    QCoreApplication::quit();
}

void start() {
    QTimer::singleShot(0, [] {
        if (!QTest::qWaitFor([] { return QGuiApplication::focusWindow() != nullptr; }, 5000)) qFatal("Studio never mapped");
        exercise();
    });
}
}
Q_COREAPP_STARTUP_FUNCTION(start)
