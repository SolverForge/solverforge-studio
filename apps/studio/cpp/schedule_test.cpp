// Exercise the compiled desktop component with a deterministic 10,000-item schedule.
#include <QElapsedTimer>
#include <functional>
#include <QtCore/qtenvironmentvariables.h>

#include <QGuiApplication>
#include <QJSValue>
#include <QJsonDocument>
#include <QList>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSignalSpy>
#include <QTest>
#include "test_frame.h"

#include <algorithm>
#include <cmath>

static double p95(QList<double> values) {
    std::sort(values.begin(), values.end());
    return values.at((values.size() * 95 + 99) / 100 - 1);
}

// Match the desktop's JSON.parse boundary. A QVariantList property can make
// Qt copy the entire sequence on indexed reads in the trace and schedule.
static QVariant desktopData(QQmlEngine *engine, const QVariant &value) {
    const auto json = QJsonDocument::fromVariant(value).toJson(QJsonDocument::Compact);
    auto parsed = engine->globalObject().property("JSON").property("parse").call({QString::fromUtf8(json)});
    if (parsed.isError()) qFatal("%s", qPrintable(parsed.toString()));
    return QVariant::fromValue(parsed);
}

// Google polyline encoding, the exact inverse of RouteDrawing's decoder, so a
// span's decoded points are known without trusting either side to agree by
// accident.
static QString encodeSpan(const QList<QPointF> &points) {
    auto chunk = [](qint64 value) {
        value = value < 0 ? -2 * value - 1 : 2 * value;
        QString out;
        while (value >= 0x20) {
            out += QChar(static_cast<char>((0x20 | (value & 0x1f)) + 63));
            value >>= 5;
        }
        out += QChar(static_cast<char>(value + 63));
        return out;
    };
    QString out;
    qint64 previousLat = 0, previousLon = 0;
    for (const auto &point : points) {
        const qint64 lat = qRound(point.x() * 1e5), lon = qRound(point.y() * 1e5);
        out += chunk(lat - previousLat);
        out += chunk(lon - previousLon);
        previousLat = lat;
        previousLon = lon;
    }
    return out;
}

static void exerciseTrace(QQmlEngine *engine) {
    QQmlComponent component(engine, "ai.solverforge.studio", "SearchTrace");
    QVariantList reports;
    for (int i = 1; i <= 20000; ++i) {
        reports << QVariantMap{{"elapsed_ms", i}, {"saved", i == 1 || i == 15000 || i == 20000},
                               {"score", i == 2 ? "15" : i == 3 ? "-9" : "0"}};
    }
    QQuickWindow window;
    window.resize(1024, 140);
    auto *trace = qobject_cast<QQuickItem *>(component.createWithInitialProperties(
        {{"points", desktopData(engine, reports)}, {"interactive", true}, {"monoFamily", "monospace"}}));
    if (!trace) qFatal("%s", qPrintable(component.errorString()));
    trace->setParent(&window);
    trace->setParentItem(window.contentItem());
    trace->setSize(window.size());
    window.show();
    window.requestActivate();
    if (!QTest::qWaitForWindowActive(&window)) qFatal("Trace not active");
    auto *plot = trace->findChild<QQuickItem *>("convergencePlot");
    if (!plot) qFatal("Missing convergence plot");
    auto *interval = trace->findChild<QQuickItem *>("feasibleInterval");
    if (!interval || interval->isVisible()) qFatal("Missing telemetry appeared feasible");
    trace->setProperty("firstFeasibleMs", 5000);
    if (!interval->isVisible() || !qFuzzyCompare(interval->x() * 4, interval->parentItem()->width()))
        qFatal("Feasible interval is not aligned with the score history");
    trace->setProperty("firstFeasibleMs", 0);
    if (!interval->isVisible() || interval->x() != 0) qFatal("Lost feasibility at time zero");
    const auto indices = plot->property("samples").value<QJSValue>().property(0).toVariant().toList();
    if (indices.size() < 4 || indices.size() > 4 * plot->width() || indices[0].toInt() != 0 ||
        indices[1].toInt() != 1 || indices[2].toInt() != 2 || indices.last().toInt() != 19999)
        qFatal("Trace lost extrema or drew too many vertices: %lld", static_cast<long long>(indices.size()));
    QSignalSpy seek(trace, SIGNAL(inspect(QVariant)));
    auto expect = [&](int time) {
        if (seek.size() != 1) qFatal("Expected one seek to %d", time);
        auto item = seek.takeFirst().first();
        if (item.canConvert<QJSValue>()) item = item.value<QJSValue>().toVariant();
        if (item.toMap().value("elapsed_ms").toInt() != time) qFatal("Wrong snapshot at %d", time);
        trace->setProperty("selectedMs", time);
    };
    for (int x : {1, int(plot->width() / 2), int(plot->width() - 1)}) {
        QTest::mouseClick(&window, Qt::LeftButton, {}, plot->mapToScene(QPointF(x, 40)).toPoint());
        expect(x > plot->width() * 0.75 ? 20000 : 1);
    }
    QTest::keyClick(&window, Qt::Key_Left);
    expect(15000);
    QTest::keyClick(&window, Qt::Key_Home);
    expect(1);
    QTest::keyClick(&window, Qt::Key_End);
    expect(20000);
    qInfo() << "Trace 20000 reports, extrema preserved, vertices" << indices.size();
}

// A running solve replaces the plan while its rows are drawn. Rows leave before
// their bars do; ci/catalog-keys.sh fails on any script error that logs.
static void exercisePlanChanges(QQmlEngine *engine) {
    QQmlComponent component(engine, "ai.solverforge.studio", "PlanDrawing");
    auto plan = [&](bool board, int rows, int shift) {
        QVariantList lanes;
        for (int i = 0; i < rows; ++i) {
            QVariantList items;
            for (int j = 0; j < 4; ++j) {
                const auto id = QString("Shift %1").arg((i * 4 + j + shift) % (rows * 4));
                items << QVariantMap{{"id", id}, {"label", id}, {"startMinute", j * 300 + shift}, {"endMinute", j * 300 + shift + 200}};
            }
            lanes << QVariantMap{{"id", i ? QString("employee:%1").arg(i) : "open"}, {"label", QString("Row %1").arg(i)}, {"items", items}};
        }
        if (board) return desktopData(engine, QVariantMap{{"kind", "assignments"}, {"boards", QVariantList{QVariantMap{{"title", "Board"}, {"lanes", lanes}}}}});
        return desktopData(engine, QVariantMap{{"kind", "timeline"}, {"model", QVariantMap{{"lanes", lanes}}}});
    };
    QQuickWindow window;
    window.resize(1280, 720);
    auto *drawing = qobject_cast<QQuickItem *>(component.createWithInitialProperties({{"planData", plan(false, 8, 0)}, {"searchKeys", QStringList{}}}));
    if (!drawing) qFatal("%s", qPrintable(component.errorString()));
    drawing->setParent(&window);
    drawing->setParentItem(window.contentItem());
    drawing->setSize(window.size());
    window.show();
    if (!QTest::qWaitForWindowExposed(&window)) qFatal("Changing plan not shown");
    auto *grid = drawing->findChild<QQuickItem *>("scheduleGrid");
    for (bool board : {false, true}) {
        for (int n = 1; n <= 12; ++n) {
            const int rows = n % 3 ? 8 : 2;
            drawing->setProperty("planData", plan(board, rows, n));
            // Every other plan arrives before the last one has settled.
            if (n % 2) QTest::qWait(30);
            if (!grid || grid->property("count").toInt() != rows + board) qFatal("Plan %d drew the wrong rows", n);
        }
    }
    drawing->setProperty("planData", desktopData(engine, QVariantMap{}));
    QTest::qWait(30);
    qInfo() << "Plans replaced while drawn";
}

void exerciseSchedule(QQuickWindow *desktop) {
    auto *engine = qmlEngine(desktop);
    if (!engine) qFatal("Desktop QML engine not found");
    exerciseTrace(engine);
    exercisePlanChanges(engine);
    QQmlComponent component(engine, "ai.solverforge.studio", "PlanDrawing");
    if (!component.isReady()) qFatal("%s", qPrintable(component.errorString()));
    QVariantList lanes;
    for (int i = 0; i < 500; ++i) {
        QVariantList items;
        for (int j = 0; j < 20; ++j) {
            auto id = QStringLiteral("Task %1/%2").arg(i).arg(j);
            items << QVariantMap{{"id", id}, {"label", id}, {"startMinute", j * 72}, {"endMinute", j * 72 + 70}};
        }
        lanes << QVariantMap{{"id", QString("employee:%1").arg(i)}, {"label", QString("Resource %1").arg(i)}, {"items", items}};
    }
    const QVariantMap data{{"kind", "timeline"}, {"title", "Schedule"}, {"model", QVariantMap{{"lanes", lanes}}}};
    QQuickWindow window;
    const int width = qEnvironmentVariableIntValue("STUDIO_TEST_WIDTH");
    sizeTestWindow(window, width);
    auto *drawing = qobject_cast<QQuickItem *>(component.createWithInitialProperties({{"planData", desktopData(engine, data)}, {"searchKeys", QStringList{}}}));
    if (!drawing) qFatal("%s", qPrintable(component.errorString()));
    drawing->setParent(&window);
    drawing->setParentItem(window.contentItem());
    drawing->setSize(window.size());
    window.show();
    window.requestActivate();
    if (!QTest::qWaitForWindowActive(&window)) qFatal("Schedule not active");
    auto *grid = drawing->findChild<QQuickItem *>("scheduleGrid");
    if (!grid || grid->property("count").toInt() != 500) qFatal("Missing lanes");
    for (int i = 0; i < 16 && !grid->hasActiveFocus(); ++i) QTest::keyClick(&window, Qt::Key_Tab);
    if (!grid->hasActiveFocus()) qFatal("Schedule unreachable by Tab");
    QTest::keyClick(&window, Qt::Key_Backtab, Qt::ShiftModifier);
    QTest::keyClick(&window, Qt::Key_Space);
    if (drawing->property("first").toInt() != 1260 || !grid->hasActiveFocus()) qFatal("Keyboard zoom lost focus");
    QTest::keyClick(&window, Qt::Key_Right);
    if (drawing->property("detail").toString() != "Task 0/17") qFatal("Missing task across zoom boundary");
    QTest::keyClick(&window, Qt::Key_Escape);
    if (drawing->property("span").toInt() != 1440) qFatal("Escape did not restore the full day");
    QTest::qWait(100);
    QElapsedTimer clock;
    clock.start();
    QList<double> intervals, feedback;
    qint64 last = 0;
    for (int i = 0; i < 120; ++i) {
        TestFrame frames(&window);
        auto start = clock.nsecsElapsed();
        QTest::keyPress(&window, Qt::Key_Down);
        if (drawing->property("detail").toString() != QString("Task %1/0").arg(i)) qFatal("Wrong task at lane %d", i);
        if (!frames.wait(2000)) qFatal("No frame for lane %d", i);
        auto end = clock.nsecsElapsed();
        QTest::keyRelease(&window, Qt::Key_Down);
        feedback << (end - start) / 1e6;
        if (last) intervals << (end - last) / 1e6;
        last = end;
    }
    if (grid->property("contentY").toReal() <= 0) qFatal("Selection did not scroll the schedule");
    QTest::keyClick(&window, Qt::Key_Right);
    QTest::keyClick(&window, Qt::Key_Up);
    if (drawing->property("detail").toString() != "Task 118/1") qFatal("Lost task column");
    QTest::keyClick(&window, Qt::Key_Left);
    if (drawing->property("detail").toString() != "Task 118/0") qFatal("Left failed");
    qInfo() << "Schedule 10000" << window.size() << "scale" << window.devicePixelRatio()
            << QGuiApplication::platformName() << QQuickWindow::sceneGraphBackend();
    qInfo() << "Frame intervals ms" << intervals;
    qInfo() << "Input to frame ms" << feedback;
    qInfo() << "Schedule p95 ms frame" << p95(intervals) << "selection" << p95(feedback);
    auto reveal = [&](const QString &id, bool expected) {
        bool found = false;
        if (!QMetaObject::invokeMethod(drawing, "revealAssignment", Q_RETURN_ARG(bool, found), Q_ARG(QString, id)) || found != expected)
            qFatal("Cannot locate changed assignment %s", qPrintable(id));
    };
    reveal("Task 499/19", true);
    if (drawing->property("selectedLane").toInt() != 499 || drawing->property("selectedEntry").toInt() != 19)
        qFatal("Wrong change selected on the schedule");
    reveal("missing", false);
    drawing->setProperty("editableRoster", true);
    reveal("Task 0/0", true);
    QTest::qWait(150);
    QSignalSpy proposed(drawing, SIGNAL(propose(QString,QString)));
    const auto start = grid->mapToScene(QPointF(230, 18)).toPoint();
    QTest::mousePress(&window, Qt::LeftButton, Qt::NoModifier, start);
    for (int dy = 4; dy <= 56; dy += 4)
        QTest::mouseMove(&window, start + QPoint(0, dy), 12);
    QTest::mouseRelease(&window, Qt::LeftButton, Qt::NoModifier, start + QPoint(0, 56));
    if (proposed.size() != 1 || proposed.first() != QVariantList{"Task 0/0", "employee:1"})
        qFatal("Roster drag did not propose the selected shift on the destination lane");
    QTest::keyClick(&window, Qt::Key_Tab);
    QTest::keyClick(&window, Qt::Key_Down);
    QTest::keyClick(&window, Qt::Key_Tab);
    QTest::keyClick(&window, Qt::Key_Space);
    if (proposed.size() != 2 || proposed.last() != QVariantList{"Task 0/0", "employee:2"})
        qFatal("Keyboard move did not reach the selected employee");
    drawing->setProperty("editableRoster", false);
    grid->forceActiveFocus();
    QVariantMap open{{"id", "open-task"}, {"label", "Open task"}};
    QVariantMap group{{"title", "Team"}, {"unassigned", QVariantList{open}}, {"lanes", QVariantList{}}};
    drawing->setProperty("planData", QVariantMap{{"kind", "assignments"}, {"boards", QVariantList{group}}});
    QSignalSpy ranked(drawing, SIGNAL(rank(QString)));
    drawing->setProperty("canRank", false);
    reveal("Team:open-task", true);
    if (drawing->property("detail").toString() != "Open task") qFatal("Wrong board item");
    QTest::keyClick(&window, Qt::Key_Right);
    QTest::keyClick(&window, Qt::Key_Return);
    if (!ranked.isEmpty() || drawing->property("detail").toString() != "Open task")
        qFatal("Held plans must allow selection without requesting Fill");
    drawing->setProperty("canRank", true);
    QTest::keyClick(&window, Qt::Key_Return);
    if (ranked.size() != 1 || ranked.first().first().toString() != "open-task") qFatal("Wrong Fill request");
    qInfo() << "Schedule arrows and board Fill passed";
    QCoreApplication::quit();
}
// The map draws what the engine reports and nothing else: vehicle A has one
// routed leg and one legless gap, vehicle B is routed end to end. The gaps
// shown follow the focused route, and the spans decode to their stretches.
void exerciseRouteGaps(QQuickWindow *desktop) {
    auto *engine = qmlEngine(desktop);
    QQmlComponent component(engine, "ai.solverforge.studio", "RouteDrawing");
    if (!component.isReady()) qFatal("%s", qPrintable(component.errorString()));
    // Main exposes the live controller as `focused`; wait for the shell to
    // have built it before borrowing it for the standalone map.
    std::function<QVariant(QObject *)> controller = [&](QObject *item) -> QVariant {
        if (!item) return QVariant();
        const QVariant app = item->property("focused");
        if (app.isValid() && !app.isNull()) return app;
        if (auto *quick = qobject_cast<QQuickItem *>(item)) {
            for (auto *child : quick->childItems())
                if (auto found = controller(child); found.isValid() && !found.isNull()) return found;
        }
        return QVariant();
    };
    QVariant app;
    if (!QTest::qWaitFor([&] {
            app = controller(desktop);
            if (!app.isValid() || app.isNull()) app = controller(desktop->contentItem());
            return app.isValid() && !app.isNull();
        }, 20000))
        qFatal("The desktop never exposed its controller: %s",
               qPrintable(desktop->property("focused").isValid()
                              ? QStringLiteral("window property invalid or null")
                              : QStringLiteral("window has no focused property")));

    const QPointF depot{45.0, 7.6}, stop{45.01, 7.61}, far{45.2, 7.9}, end{45.21, 7.91};
    const QString routed = encodeSpan({depot, stop});
    const QString second = encodeSpan({far, end});
    const QString whole = encodeSpan({depot, stop, end});
    const QVariantMap gapFrom{{"kind", "stop"}, {"id", "S1"}, {"label", "S1"},
                              {"lat", stop.x()}, {"lon", stop.y()}};
    const QVariantMap gapTo{{"kind", "stop"}, {"id", "S2"}, {"label", "S2"}, {"lat", far.x()}, {"lon", far.y()}};
    const QVariantMap vehicleA{
        {"id", "A"}, {"label", "Van A"}, {"color", "#71DFBE"}, {"stats", QVariantList{}},
        {"start", QVariantMap{{"label", "A depot"}, {"lat", depot.x()}, {"lon", depot.y()}}},
        {"end", QVariantMap{{"label", "A end"}, {"lat", end.x()}, {"lon", end.y()}}},
        {"stops", QVariantList{QVariantMap{{"id", "S1"}, {"label", "S1"}, {"lat", stop.x()},
                                           {"lon", stop.y()}, {"broken", QVariantList{}}}, gapTo}},
        {"spans", QVariantList{routed, second}},
        {"gaps", QVariantList{QVariantMap{{"leg", 1}, {"reason", "unreachable"},
                                          {"from", gapFrom}, {"to", gapTo}}}},
        {"access", QVariantList{QVariantMap{{"lat", depot.x()}, {"lon", depot.y()}, {"meters", 12.0}},
                                QVariantMap{{"lat", stop.x()}, {"lon", stop.y()}, {"meters", 3.0}},
                                QVariantMap{{"lat", far.x()}, {"lon", far.y()}, {"meters", 0.0}},
                                QVariantMap{{"lat", end.x()}, {"lon", end.y()}, {"meters", 4.0}}}}};
    const QVariantMap vehicleB{
        {"id", "B"}, {"label", "Van B"}, {"color", "#8FB7FF"}, {"stats", QVariantList{}},
        {"start", QVariantMap{{"label", "B depot"}, {"lat", depot.x()}, {"lon", depot.y()}}},
        {"end", QVariantMap{{"label", "B end"}, {"lat", end.x()}, {"lon", end.y()}}},
        {"stops", QVariantList{}}, {"path", whole}, {"spans", QVariantList{whole}},
        {"gaps", QVariantList{}}, {"access", QVariantList{}}};
    const QVariantMap routes{{"vehicles", QVariantList{vehicleA, vehicleB}},
                             {"unassigned", QVariantList{}},
                             {"timeline", QVariantMap{{"model", QVariantMap{{"lanes", QVariantList{}}}}}},
                             {"title", "Routes"}, {"subtitle", QString("")}};
    QQuickWindow window;
    window.resize(1024, 640);
    auto *map = qobject_cast<QQuickItem *>(component.createWithInitialProperties(
        {{"routes", desktopData(engine, routes)}, {"canRank", false}, {"app", app}}));
    if (!map) qFatal("%s", qPrintable(component.errorString()));
    map->setParent(&window);
    map->setParentItem(window.contentItem());
    map->setSize(window.size());
    window.show();
    if (!QTest::qWaitForWindowExposed(&window)) qFatal("Route map not exposed");
    QTest::qWait(150);

    const auto gapsValue = map->property("gaps").value<QJSValue>();
    if (gapsValue.property("length").toInt() != 1) qFatal("Expected one gap across routes");
    if (gapsValue.property(0).property("route").toInt() != 0) qFatal("The gap is on the wrong route");
    if (gapsValue.property(0).property("gap").property("reason").toString() != "unreachable")
        qFatal("The gap lost its reason");
    const auto paths = map->property("paths").value<QJSValue>();
    if (paths.property("length").toInt() != 2) qFatal("Expected two vehicles");
    if (paths.property(0).property("length").toInt() != 2) qFatal("Van A must draw two spans");
    if (paths.property(1).property("length").toInt() != 1) qFatal("Van B must draw one span");

    const auto van = paths.property(0);
    if (van.property(0).property(1).property("lat").toNumber() != stop.x() ||
        van.property(1).property(0).property("lat").toNumber() != far.x())
        qFatal("Route spans must stop and restart on opposite sides of the gap");
    map->setProperty("routeId", "B");
    if (map->property("gaps").value<QJSValue>().property("length").toInt() != 0)
        qFatal("A routed route must show no gap");
    map->setProperty("routeId", "A");
    const auto vanGaps = map->property("gaps").value<QJSValue>();
    if (vanGaps.property("length").toInt() != 1) qFatal("Van A must show exactly one gap");
    if (vanGaps.property(0).property("gap").property("leg").toInt() != 1)
        qFatal("The gap is on the wrong leg");
    if (vanGaps.property(0).property("gap").property("from").property("id").toString() != "S1")
        qFatal("The gap lost its stop");
    qInfo() << "Route gaps ok";
    QCoreApplication::quit();
}

// The four styles change drawing only: the same routes view keeps its
// vehicles, spans and gaps, and only the basemap layer reacts.
void exerciseMapStyles(QQuickWindow *desktop) {
    auto *engine = qmlEngine(desktop);
    QQmlComponent component(engine, "ai.solverforge.studio", "RouteDrawing");
    if (!component.isReady()) qFatal("%s", qPrintable(component.errorString()));
    if (!QTest::qWaitFor([&] { return desktop->property("hasProject").toBool(); }, 15000))
        qFatal("Map test requires an open project");
    const QVariant app = desktop->property("focused");

    const QPointF depot{45.0, 7.6}, stop{45.01, 7.61};
    const QString span = encodeSpan({depot, stop});
    const QVariantMap vehicle{
        {"id", "A"}, {"label", "Van A"}, {"color", "#71DFBE"}, {"stats", QVariantList{}},
        {"start", QVariantMap{{"label", "Depot"}, {"lat", depot.x()}, {"lon", depot.y()}}},
        {"end", QVariantMap{{"label", "End"}, {"lat", stop.x()}, {"lon", stop.y()}}},
        {"stops", QVariantList{
            QVariantMap{{"id", "S1"}, {"label", "First"}, {"lat", depot.x()}, {"lon", depot.y()}},
            QVariantMap{{"id", "S2"}, {"label", "Second"}, {"lat", stop.x()}, {"lon", stop.y()}}}},
        {"path", span}, {"spans", QVariantList{span}},
        {"gaps", QVariantList{}}, {"access", QVariantList{}}};
    const QVariantMap routes{{"vehicles", QVariantList{vehicle}},
                             {"unassigned", QVariantList{}},
                             {"timeline", QVariantMap{{"model", QVariantMap{{"lanes", QVariantList{}}}}}},
                             {"title", "Routes"}, {"subtitle", QString("")}};
    QQuickWindow window;
    window.resize(1440, 900);
    auto *map = qobject_cast<QQuickItem *>(component.createWithInitialProperties(
        {{"routes", desktopData(engine, routes)}, {"canRank", false}, {"app", app}}));
    if (!map) qFatal("%s", qPrintable(component.errorString()));
    map->setParent(&window);
    map->setParentItem(window.contentItem());
    map->setSize(window.size());
    window.show();
    if (!QTest::qWaitForWindowExposed(&window)) qFatal("Route map not exposed");
    auto ready = [](QQuickItem *item) {
        return QTest::qWaitFor([&] {
            return !item->property("styleProject").toString().isEmpty() &&
                   item->property("styleTag").toString().isEmpty();
        }, 5000) && item->property("styleError").toString().isEmpty();
    };
    if (!ready(map)) qFatal("Could not load the project style");
    map->setProperty("routeId", "A");
    const auto paths = map->property("paths").value<QJSValue>().toVariant();
    const auto gaps = map->property("gaps").value<QJSValue>().toVariant();
    auto *tiles = map->findChild<QQuickItem *>("streetTiles");
    auto *streets = map->findChild<QQuickItem *>("streetLayer");
    auto *background = map->findChild<QQuickItem *>("basemap");
    auto *grid = map->findChild<QQuickItem *>("perspectiveGrid");
    if (!tiles || !streets || !background || !grid) qFatal("Missing street layer");
    const QStringList names{"original", "schematic", "hacker", "grid"};
    for (int index = 0; index < names.size(); ++index) {
        if (index) {
            map->forceActiveFocus();
            QTest::keyClick(&window, Qt::Key_M);
        }
        if (!ready(map) || map->property("styleIndex").toInt() != index ||
            tiles->property("style").toString() != names[index] ||
            tiles->isVisible() != (index != 1) || streets->isVisible() != (index != 1) ||
            background->property("styled").toBool() != (index >= 2) ||
            grid->isVisible() != (index == 3) ||
            map->property("mono").toBool() != (index == 2) || map->property("synth").toBool() != (index == 3))
            qFatal("Incorrect map layers for %s", qPrintable(names[index]));
        if (map->property("paths").value<QJSValue>().toVariant() != paths ||
            map->property("gaps").value<QJSValue>().toVariant() != gaps)
            qFatal("Style changed the route");
        if (index && map->property("stopId").toString() != "S2") qFatal("Style lost the selected stop");
        QTest::qWait(100);
        QList<double> feedback, intervals;
        QElapsedTimer clock;
        clock.start();
        qint64 last = 0;
        for (int i = 0; i < 40; ++i) {
            TestFrame frames(&window);
            const int row = i % 2;
            const auto start = clock.nsecsElapsed();
            if (!QMetaObject::invokeMethod(map, "locate", Q_ARG(int, row)) ||
                map->property("activeStop").toInt() != row) qFatal("Failed to select stop %d", row);
            if (!frames.wait(2000)) qFatal("No frame for stop %d", row);
            const auto end = clock.nsecsElapsed();
            feedback << (end - start) / 1e6;
            if (last) intervals << (end - last) / 1e6;
            last = end;
        }
        qInfo() << "Map" << names[index] << window.size() << "p95 ms frame" << p95(intervals)
                << "selection" << p95(feedback);
    }
    delete map;
    auto *restored = qobject_cast<QQuickItem *>(component.createWithInitialProperties(
        {{"routes", desktopData(engine, routes)}, {"canRank", false}, {"app", app}}));
    if (!restored || !ready(restored) || !restored->property("synth").toBool())
        qFatal("Reopening the map lost the saved project style");
    delete restored;
    qInfo() << "Map styles ok";
    QCoreApplication::quit();
}
