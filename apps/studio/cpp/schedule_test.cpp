// Exercise the compiled desktop component with a deterministic 10,000-item schedule.
#include <QElapsedTimer>
#include <QtCore/qtenvironmentvariables.h>

#include <QGuiApplication>
#include <QJSValue>
#include <QJsonDocument>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSignalSpy>
#include <QTest>

#include <algorithm>

// Match the desktop's JSON.parse boundary. A QVariantList property can make
// Qt copy the entire sequence on indexed reads in the trace and schedule.
static QVariant desktopData(QQmlEngine *engine, const QVariant &value) {
    const auto json = QJsonDocument::fromVariant(value).toJson(QJsonDocument::Compact);
    auto parsed = engine->globalObject().property("JSON").property("parse").call({QString::fromUtf8(json)});
    if (parsed.isError()) qFatal("%s", qPrintable(parsed.toString()));
    return QVariant::fromValue(parsed);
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

void exerciseSchedule(QQuickWindow *desktop) {
    auto *engine = qmlEngine(desktop);
    if (!engine) qFatal("Desktop QML engine not found");
    exerciseTrace(engine);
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
    window.resize(width, width == 1920 ? 1080 : width == 1280 ? 800 : 900);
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
    QSignalSpy frames(&window, &QQuickWindow::frameSwapped);
    QList<double> intervals, feedback;
    qint64 last = 0;
    for (int i = 0; i < 120; ++i) {
        frames.clear();
        auto start = clock.nsecsElapsed();
        QTest::keyPress(&window, Qt::Key_Down);
        if (drawing->property("detail").toString() != QString("Task %1/0").arg(i)) qFatal("Wrong task at lane %d", i);
        if (frames.isEmpty() && !frames.wait(2000)) qFatal("No frame for lane %d", i);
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
    auto p95 = [](QList<double> values) {
        std::sort(values.begin(), values.end());
        return values.at((values.size() * 95 + 99) / 100 - 1);
    };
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
