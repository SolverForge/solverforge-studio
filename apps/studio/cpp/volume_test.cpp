// Exercise the same component the formulation and dispatch views instantiate.
#include <QElapsedTimer>
#include <QtCore/qtenvironmentvariables.h>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSignalSpy>
#include <QTest>
#include "test_frame.h"
#include <algorithm>
#include <cmath>

void exerciseVolume(QQuickWindow *desktop) {
    QQmlComponent component(qmlEngine(desktop), "ai.solverforge.studio", "CapacityVolume");
    if (!component.isReady()) qFatal("%s", qPrintable(component.errorString()));
    QVariantList items;
    for (int i = 0; i < 1000; ++i)
        items << QVariantMap{{"id", QString("Crate-%1").arg(i)}, {"quantity", 1}};
    QVariantMap bin{{"items", items}, {"id", "Truck"}, {"capacity", 1000}, {"load", 1000}};
    QQuickWindow window;
    const int width = qEnvironmentVariableIntValue("STUDIO_TEST_WIDTH");
    window.resize(width, width == 1920 ? 1080 : width == 1280 ? 800 : 900);
    auto *scene = qobject_cast<QQuickItem *>(component.createWithInitialProperties({{"bins", QVariantList{bin}}, {"unit", "crates"}}));
    if (!scene) qFatal("%s", qPrintable(component.errorString()));
    scene->setParent(&window);
    scene->setParentItem(window.contentItem());
    scene->setSize(window.size());
    window.show();
    if (!QTest::qWaitForWindowExposed(&window)) qFatal("Volume not exposed");
    QTest::qWait(250);
    const auto image = window.grabWindow();
    if (image.isNull()) qFatal("Cannot capture the volume");
    int colored = 0;
    for (int y = image.height()/3; y < 2*image.height()/3; y += 8)
        for (int x = image.width()/3; x < 2*image.width()/3; x += 8) {
            const auto pixel = image.pixelColor(x,y);
            if (pixel.green() > pixel.red() + 20) ++colored;
        }
    if (colored < 100) qFatal("Crates not visible");
    qInfo() << "Volume API" << window.rendererInterface()->graphicsApi() << "colored samples" << colored;
    QSignalSpy picks(scene, SIGNAL(picked(QString,QString)));
    auto projected = [&](double x, double y, double z) {
        const double yaw = scene->property("yaw").toDouble();
        const double c = std::cos(yaw), s = std::sin(yaw);
        const double t = std::sin(0.44), u = std::cos(0.44);
        auto *strip = scene->findChild<QQuickItem *>("loadVolume");
        const double h = strip->height() - 36;
        const double scale = 0.91 * std::min(strip->width() / (22*c + 11*s), h / ((22*s + 11*c)*t + 5*u));
        const QPointF local(strip->width()/2 + scale*(c*x-s*y), h/2 + scale*((s*x+c*y)*t-u*z));
        return strip->mapToScene(local);
    };
    // A truncated triangle stream still paints the middle and passes hit testing.
    // Check both ends of the depth order against the rendered frame.
    auto verifyFace = [&](QPointF center) {
        const auto point = (center * window.devicePixelRatio()).toPoint();
        if (!image.rect().contains(point)) qFatal("Face outside volume");
        const auto pixel = image.pixelColor(point);
        if (pixel.green() <= pixel.red() + 20)
            qFatal("Missing crate face at %d,%d", point.x(), point.y());
    };
    for (int i = 0; i < 22; ++i) {
        verifyFace(projected(i - 10.5, -5, 2.5 - 0.0175));
        verifyFace(projected(i - 10.5, 5.5 - 0.0175, -2));
    }
    auto pick = [&](int i) {
        picks.clear();
        // The last layer starts at slot 968. Aim at the center of a known roof.
        const double gap = scene->property("exploded").toBool() ? 0.14 : 0.0175;
        const auto roof = projected(i%22 - 10.5, -5, 2.5 - gap);
        QTest::mouseClick(&window, Qt::LeftButton, Qt::NoModifier, roof.toPoint());
        if (picks.size() != 1 || picks.first().last().toString() != QString("Crate-%1").arg(968+i%22))
            qFatal("Wrong crate at step %d: %s", i, picks.isEmpty() ? "no hit" : qPrintable(picks.first().last().toString()));
        return picks.first().last().toString();
    };
    QElapsedTimer clock;
    auto measure = [&](auto manipulate) {
        TestFrame frames(&window);
        clock.start();
        manipulate();
        if (!frames.wait(3000)) qFatal("Missing load frame");
        return clock.nsecsElapsed() / 1e6;
    };
    QList<double> orbit, selection;
    QSet<QString> seen;
    for (int i = 0; i < 80; ++i) {
        orbit << measure([&] { scene->setProperty("yaw", i * 0.019); });
        selection << measure([&] {
            auto id = pick(i);
            seen.insert(id);
            scene->setProperty("selection", id);
            scene->setProperty("exploded", i % 2 == 0);
        });
    }
    if (seen.size() != 22) qFatal("Picking did not follow orbit");
    // Two physical crates occupy the same footprint. A section through the
    // lower crate must remove the upper one from picking as well as drawing.
    QVariantList boxes;
    for (int i = 0; i < 2; ++i) {
        boxes << QVariantMap{{"id", QString("Crate-%1").arg(i)}, {"origin", QVariantList{0,0,i}},
                             {"extent", QVariantList{2,2,1}}, {"orientation", "xyz"}};
    }
    bin["geometry"] = QVariantMap{{"size", QVariantList{2,2,2}}, {"boxes", boxes}};
    bin["items"] = items.mid(0, 2);
    bin["capacity"] = bin["load"] = 2;
    scene->setProperty("lengthUnit", "m");
    scene->setProperty("bins", QVariantList{bin});
    scene->setProperty("pitch", 1.56);
    scene->setProperty("yaw", 0.0);
    scene->setProperty("pan", QPointF(390, 0));
    auto verify = [&](const QString &id) {
        QTest::qWait(100);
        picks.clear();
        QTest::mouseClick(&window, Qt::LeftButton, Qt::NoModifier, QPoint(window.width()/2 + 390, window.height()/2));
        if (picks.size() != 1 || picks.first().last().toString() != id)
            qFatal("Expected physical pick %s", qPrintable(id));
    };
    verify("Crate-1");
    scene->setProperty("section", 0.4);
    verify("Crate-0");
    scene->setProperty("section", 1.0);
    scene->setProperty("selection", "Crate-0");
    scene->setProperty("isolated", true);
    verify("Crate-0");
    auto p95 = [](QList<double> values) {
        std::sort(values.begin(), values.end());
        return values.at((values.size() * 95 + 99) / 100 - 1);
    };
    qInfo() << "Orbit ms" << orbit << "Selection ms" << selection;
    qInfo() << "Volume 1000" << window.size() << window.devicePixelRatio() << QQuickWindow::sceneGraphBackend()
            << "distinct picks" << seen.size() << "p95 ms orbit" << p95(orbit) << "selection" << p95(selection);
    QCoreApplication::quit();
}
