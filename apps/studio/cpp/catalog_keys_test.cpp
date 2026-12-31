// Test-only Qt bridge loaded by ci/catalog-keys.sh into the real desktop process.
#include <functional>
#include <QClipboard>
#include <QGuiApplication>
#include <QStyleHints>
#include <QFont>
#include <QQuickWindow>
#include <QQuickItem>
#include <QJSValue>
#include <QJSValueIterator>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QSignalSpy>
#include <QTest>
#include "test_frame.h"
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

QQuickItem *visibleNamed(QQuickItem *item, const QString &name) {
    if (!item->isVisible()) return nullptr;
    if (item->objectName() == name) return item;
    for (auto *child : item->childItems()) {
        if (auto *match = visibleNamed(child, name)) return match;
    }
    return nullptr;
}

void exerciseExperimentCells(QQuickWindow *desktop) {
    auto *engine = qmlEngine(desktop);
    QQmlComponent component(engine, "ai.solverforge.studio", "ExperimentMatrix");
    // Put the best repeat second to catch a tap bubbling up to the whole cell.
    auto data = engine->evaluate(R"JS(({
        versions: [{model:'roster', profile:'standard', build:'0123456789abcdef'}],
        datasets: [{id:'week', name:'Week'}, {id:'final', name:'Final', held_out:true, held_out_runs:1}],
        report: {cells:[{column:0, dataset_id:'week', version:{model:'roster'},
            feasible:2, best:{run_id:'second', score:'8soft'}, samples:[
                {run_id:'first', status:'completed', feasible:true, score:'2soft', quality_place:2},
                {run_id:'second', status:'completed', feasible:true, score:'8soft', quality_place:1},
                {run_id:'failed', status:'failed'}]}]}
    }))JS");
    QVariantMap inputs{{"seconds", 5}, {"repeats", 3}, {"selectedRun", ""}, {"frontierOnly", false}};
    for (auto key : {"versions", "datasets", "report"})
        inputs.insert(key, QVariant::fromValue(data.property(key)));
    QQuickWindow window;
    window.resize(1024, 360);
    auto *grid = qobject_cast<QQuickItem *>(component.createWithInitialProperties(inputs));
    if (!grid) qFatal("%s", qPrintable(component.errorString()));
    grid->setParent(&window);
    grid->setParentItem(window.contentItem());
    grid->setSize(window.size());
    window.show();
    window.requestActivate();
    if (!QTest::qWaitForWindowActive(&window)) qFatal("Experiment matrix not active");
    QSignalSpy selected(grid, SIGNAL(selectRun(QString)));
    QSignalSpy inspected(grid, SIGNAL(inspect(QString,QString)));
    // Compiled QML text keeps its characters whatever the system code page.
    bool arrow = false;
    auto read = [&](auto &visit, QQuickItem *item) -> void {
        arrow |= item->property("text").toString().contains(QChar(0x2192));
        for (auto *child : item->childItems()) visit(visit, child);
    };
    read(read, grid);
    if (!arrow) qFatal("The rank heading lost its arrow");
    QList<QQuickItem *> ticks, dots, tiles;
    auto collect = [&](auto &visit, QQuickItem *item) -> void {
        if (!item->isVisible()) return;
        if (item->property("pick").isValid()) tiles << item;
        if (item->property("sample").value<QJSValue>().hasProperty("run_id")) ticks << item;
        // Qt can expose a delegate's modelData as a map rather than a JS value.
        if (item->property("place").toInt() > 0) dots << item;
        for (auto *child : item->childItems()) visit(visit, child);
    };
    collect(collect, grid);
    if (tiles.size() != 1 || ticks.size() != 3 || dots.size() != 2)
        qFatal("Expected one working cell, three attempts and two plans, got %d/%d/%d",
               int(tiles.size()), int(ticks.size()), int(dots.size()));
    auto click = [&](QQuickItem *item) {
        QTest::mouseClick(&window, Qt::LeftButton, {}, item->mapToScene(item->boundingRect().center()).toPoint());
    };
    auto expect = [&](const QString &run) {
        if (selected.size() != 1 || selected.takeFirst().first().toString() != run || !inspected.isEmpty())
            qFatal("Wrong experiment selection for %s", qPrintable(run));
    };
    click(ticks.first());
    expect("first");
    click(ticks.last());
    expect("failed");
    tiles.first()->forceActiveFocus();
    QTest::keyClick(&window, Qt::Key_Return);
    expect("second");
    if (dots.first()->x() >= dots.last()->x()) qFatal("Better plan must rank to the right");
    click(dots.first());
    if (!selected.isEmpty() || inspected.size() != 1 || inspected.first() != QVariantList{"roster", "first"})
        qFatal("Score point did not open the corresponding plan");
    qInfo() << "Experiment cells ok";
    QCoreApplication::quit();
}

void exerciseCheckView(QQuickWindow *window) {
    QQuickItem *scene = nullptr;
    if (!QTest::qWaitFor([&] {
        scene = volume(window->contentItem());
        return scene && scene->property("bins").value<QJSValue>().property("length").toInt() == 3;
    }, 10000)) qFatal("Expected three racks in Check");
    auto *view = scene;
    while (view && view->objectName() != "checkView") view = view->parentItem();
    if (!view) qFatal("Missing Check view");
    auto active = [&] { return view->property("record").value<QJSValue>().property("active").toString(); };
    const auto digest = active();
    if (digest.size() != 64) qFatal("Invalid active digest: %s", qPrintable(digest));
    QQuickItem *issue = nullptr;
    if (!QTest::qWaitFor([&] {
        issue = visibleNamed(view, "violation-0");
        return issue && issue->width() > 0 && issue->height() > 0;
    })) qFatal("Missing overlap row");
    // The delegate acquires a size before the layout positions it on screen.
    if (!QTest::qWaitForWindowExposed(window) || !QTest::qWaitForWindowActive(window))
        qFatal("Check window not ready for input");
    TestFrame rendered(window);
    window->update();
    if (!rendered.wait(2000)) qFatal("No frame for the overlap row");
    issue = visibleNamed(view, "violation-0");
    if (!issue) qFatal("Overlap row disappeared during layout");
    QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, issue->mapToScene(issue->boundingRect().center()).toPoint());
    const auto ids = scene->property("contributors").value<QJSValue>();
    if (ids.property("length").toInt() != 2 || ids.property(0).toString() != "A" || ids.property(1).toString() != "B")
        qFatal("Overlap did not select both cartons");
    QQuickItem *link = nullptr;
    if (!QTest::qWaitFor([&] {
        auto *equation = visibleNamed(view, "equation-packB");
        auto *source = visibleNamed(view, "line-packB");
        link = visibleNamed(view, "source-B");
        return equation && source && link && link->width() > 0 &&
               equation->property("expression").toString() == "bx + by + bz = 1" &&
               source->property("text").toString().contains("packing.lp:5 ·  packB: bx + by + bz = 1");
    })) qFatal("Missing linked equation and source for Carton B");
    auto *scroll = view->property("scroller").value<QQuickItem *>();
    if (!scroll) qFatal("No Check viewport");
    scroll->setProperty("contentY", scroll->property("contentHeight").toReal() - scroll->height());
    QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, link->mapToScene(link->boundingRect().center()).toPoint());
    if (scene->property("selection").toString() != "B") qFatal("Source did not select Carton B");
    QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
    if (scene->property("selection").toString() != "A" || view->property("violation").toInt() != 0)
        qFatal("Back did not restore the overlap");
    QTest::keyClick(window, Qt::Key_Return);
    if (!QTest::qWaitFor([&] { return view->property("canApply").toBool(); }, 5000)) qFatal("No checked preview");
    const auto destination = scene->property("previewMove").value<QJSValue>().property("destination").toString();
    if (destination != "Rack Z") qFatal("Expected Rack Z, got %s", qPrintable(destination));
    if (active() != digest) qFatal("Preview changed the active digest");
    QTest::keyClick(window, Qt::Key_Escape);
    if (!QTest::qWaitFor([&] { return view->property("canMove").toBool(); }, 5000) || active() != digest)
        qFatal("Discard did not preserve the original plan");
    qInfo() << "Check view ok";
    QCoreApplication::quit();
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

// The visible page that can show the wallpaper when it has nothing to list.
QQuickItem *page(QQuickItem *item) {
    if (!item || !item->isVisible()) return nullptr;
    if (item->property("vacant").isValid() && (item->property("place").isValid() || item->property("artifacts").isValid()))
        return item;
    for (auto *child : item->childItems()) {
        if (auto *found = page(child)) return found;
    }
    return nullptr;
}

// Where a table's last column ends past its right edge, in pixels.
qreal overflow(QQuickItem *table) {
    const auto at = table->property("at").value<QJSValue>();
    qreal end = 0;
    for (QJSValueIterator it(at); it.hasNext();) {
        it.next();
        end = qMax(end, it.value().property("x").toNumber() + it.value().property("w").toNumber());
    }
    if (end <= 0) qFatal("%s placed no columns", qPrintable(table->property("name").toString()));
    return end - table->width();
}

// Every column a table shows must fit, from the smallest window up.
void exerciseWidths(QQuickWindow *window) {
    auto *list = visibleNamed(window->contentItem(), "recordTable");
    if (!list) qFatal("No table to measure");
    auto *table = list->parentItem();
    const auto size = window->size();
    for (int width = window->minimumWidth(); width <= 1920; width += 48) {
        window->resize(width, size.height());
        if (!QTest::qWaitFor([&] { return window->contentItem()->width() == width; }, 2000)) qFatal("The window stayed at %d", window->width());
        QTest::qWait(20);
        if (overflow(table) > 0.5)
            qFatal("%s loses %.0f px at %d", qPrintable(table->property("name").toString()), overflow(table), width);
    }
    window->resize(size);
    QTest::qWait(20);
}

// A page may become empty, but it must never claim to be empty and then show
// content without the user moving: that hides its surface for the length of a
// service reply and the wallpaper flashes through.
void exercisePages(QQuickWindow *window) {
    // Opening a stock model records its demo datasets, as it does for a user.
    QMetaObject::invokeMethod(window, "navigate", Q_ARG(QString, QStringLiteral("models")));
    auto *models = catalog(window->contentItem());
    if (!models || !QTest::qWaitFor([&] { return models->property("shownModels").value<QJSValue>().property("length").toInt() == 4; }, 15000))
        qFatal("Stock models did not load");
    const auto first = models->property("shownModels").value<QJSValue>().property(0).property("id").toString();
    QMetaObject::invokeMethod(models, "openModel", Q_ARG(QString, first));
    if (!QTest::qWaitFor([&] { return models->property("card").value<QJSValue>().property("datasets").property("length").toInt() > 0; }, 15000))
        qFatal("%s has no datasets", qPrintable(first));
    const QStringList places{"datasets", "profiles", "runs", "experiments", "artifacts", "models", "datasets"};
    int listed = 0, measured = 0;
    for (const auto &place : places) {
        if (!QMetaObject::invokeMethod(window, "navigate", Q_ARG(QString, place)))
            qFatal("Studio has no navigate(place)");
        auto *view = page(window->contentItem());
        if (!view) qFatal("No page for %s", qPrintable(place));
        bool vacant = view->property("vacant").toBool();
        QStringList flips;
        // Sample what each rendered frame shows, as the user sees it.
        auto watch = QObject::connect(window, &QQuickWindow::afterAnimating, view, [&] {
            const bool now = view->property("vacant").toBool();
            if (vacant && !now) flips << place;
            vacant = now;
        });
        const bool loaded = QTest::qWaitFor([&] {
            return view->property("indexed").isValid() ? view->property("indexed").toBool()
                                                       : view->property("pending").toString().isEmpty();
        }, 15000);
        QTest::qWait(250);
        const bool now = view->property("vacant").toBool();
        if (vacant && !now) flips << place;
        QObject::disconnect(watch);
        if (!loaded) qFatal("%s never loaded", qPrintable(place));
        if (!flips.isEmpty()) qFatal("%s showed its empty state before its content", qPrintable(place));
        if (place == "datasets" && !view->property("shownRecords").value<QJSValue>().property("length").toInt())
            qFatal("Datasets listed nothing, so the check proved nothing");
        if (visibleNamed(window->contentItem(), "recordTable")) {
            exerciseWidths(window);
            measured++;
        }
        listed++;
    }
    if (measured < 4) qFatal("Only %d pages showed a table", measured);
    // Find a dataset, choose it and open it without the pointer.
    auto *view = page(window->contentItem());
    auto shown = [&] { return view->property("shownRecords").value<QJSValue>().property("length").toInt(); };
    const int all = shown();
    QTest::keyClick(window, Qt::Key_Slash);
    for (const auto key : {Qt::Key_M, Qt::Key_O, Qt::Key_N, Qt::Key_T, Qt::Key_H}) QTest::keyClick(window, key);
    if (!QTest::qWaitFor([&] { return shown() > 0 && shown() < all; }, 5000)) qFatal("Typing did not narrow the datasets: %d of %d", shown(), all);
    QTest::keyClick(window, Qt::Key_Down);
    QTest::keyClick(window, Qt::Key_Return);
    if (!QTest::qWaitFor([&] { return !view->property("datasetId").toString().isEmpty(); }, 10000)) qFatal("Return did not open the dataset");
    QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
    if (!QTest::qWaitFor([&] { return shown() > 0 && shown() < all && visibleNamed(window->contentItem(), "recordTable"); }, 10000)) qFatal("Back lost the search");
    qInfo().noquote() << "Pages steady across" << listed << "visits," << measured << "tables fit";
    QCoreApplication::quit();
}

QQuickItem *sizeSetting(QQuickItem *item, const QString &name) {
    if (!item || !item->isVisible()) return nullptr;
    if (item->property("live").isValid() && item->property("name").toString() == name) return item;
    for (auto *child : item->childItems()) {
        if (auto *found = sizeSetting(child, name)) return found;
    }
    return nullptr;
}

QQuickItem *fader(QQuickItem *setting) {
    for (auto *child : setting->childItems())
        if (child->inherits("QQuickSlider")) return child;
    return nullptr;
}

QQuickItem *button(QQuickItem *item, const QString &text) {
    if (!item || !item->isVisible()) return nullptr;
    if (item->inherits("QQuickAbstractButton") && item->property("text").toString() == text) return item;
    for (auto *child : item->childItems()) {
        if (auto *found = button(child, text)) return found;
    }
    return nullptr;
}

// The size sliders on the real Settings page, driven by the keyboard. Text
// size changes every font at once; interface size waits for a relaunch, and
// a relaunched desktop (STUDIO_TEST_SCALE) must start at the stored scale.
void exerciseSizes(QQuickWindow *window) {
    const auto expected = qEnvironmentVariableIntValue("STUDIO_TEST_SCALE");
    if (expected) {
        const qreal ratio = window->effectiveDevicePixelRatio();
        if (!qFuzzyCompare(ratio, expected / 100.0)) qFatal("Started at %.2f, expected %.2f", ratio, expected / 100.0);
        qInfo().noquote() << "Relaunched at" << expected << "percent";
        return QCoreApplication::quit();
    }
    QMetaObject::invokeMethod(window, "openSettings", Q_ARG(QString, QStringLiteral("appearance")));
    QQuickItem *text = nullptr, *ui = nullptr;
    if (!QTest::qWaitFor([&] {
            text = sizeSetting(window->contentItem(), "Text size");
            ui = sizeSetting(window->contentItem(), "Interface size");
            return text && ui;
        }, 10000))
        qFatal("Settings has no size sliders");
    auto *readout = text->childItems().last();
    const int before = readout->property("font").value<QFont>().pixelSize();
    fader(text)->forceActiveFocus();
    for (int i = 0; i < 6; ++i) QTest::keyClick(window, Qt::Key_Right);
    if (!QTest::qWaitFor([&] { return text->property("value").toInt() == 130; }, 3000))
        qFatal("Text size did not store 130%%, holds %d", text->property("value").toInt());
    const int after = readout->property("font").value<QFont>().pixelSize();
    if (after != qRound(before * 1.3)) qFatal("Fonts did not follow the text size: %d -> %d", before, after);
    fader(ui)->forceActiveFocus();
    for (int i = 0; i < 10; ++i) QTest::keyClick(window, Qt::Key_Right);
    if (!QTest::qWaitFor([&] { return ui->property("value").toInt() == 150; }, 3000))
        qFatal("Interface size did not store 150%%, holds %d", ui->property("value").toInt());
    if (!qFuzzyCompare(window->effectiveDevicePixelRatio(), 1.0)) qFatal("Interface size changed before a restart");
    qInfo().noquote() << "Text" << before << "->" << after << "px; interface 150% waits for a restart";
    QTest::qWait(300);
    if (const auto shot = qEnvironmentVariable("STUDIO_TEST_SHOT"); !shot.isEmpty()) window->grabWindow().save(shot);
    // The relaunched desktop inherits this environment and checks its own scale.
    auto *restart = button(window->contentItem(), "Restart to apply");
    if (!restart) qFatal("No restart button for a pending interface size");
    qputenv("STUDIO_TEST_SCALE", "150");
    QObject::connect(qApp, &QCoreApplication::aboutToQuit, [] { qInfo().noquote() << "Restart quit the old desktop"; });
    QMetaObject::invokeMethod(restart, "click");
}

void chooseInput(QQuickItem *view) {
    auto datasets = [view]() { return view->property("card").value<QJSValue>().property("datasets"); };
    if (!QTest::qWaitFor([&] { return datasets().property("length").toInt() > 0; }, 15000))
        qFatal("Expected a model with available inputs");
    if (!view->property("datasetId").toString().isEmpty())
        qFatal("Opening a model selected a dataset");
    const auto id = datasets().property(0).property("id").toString();
    QMetaObject::invokeMethod(view, "showDataset", Q_ARG(QString, id));
    if (id.isEmpty() || view->property("datasetId").toString() != id) qFatal("Explicit input did not open");
}

// Run the open dataset through the service and open the result.
void runInput(QQuickItem *view, const QString &op, QJsonObject args) {
    auto *app = view->property("app").value<QObject *>();
    QSignalSpy replies(app, SIGNAL(workbenchReply(QString,QString)));
    args["dataset"] = view->property("datasetId").toString();
    QMetaObject::invokeMethod(app, "workbench", Q_ARG(QString, QStringLiteral("test:run")), Q_ARG(QString, op),
                              Q_ARG(QString, QString::fromUtf8(QJsonDocument(args).toJson())));
    QString id;
    if (!QTest::qWaitFor([&] {
            while (!replies.isEmpty()) {
                const auto reply = replies.takeFirst();
                if (reply.first().toString() != "test:run") continue;
                id = QJsonDocument::fromJson(reply.at(1).toString().toUtf8())["run"]["id"].toString();
                if (id.isEmpty()) qFatal("Not started: %s", qPrintable(reply.at(1).toString()));
            }
            return !id.isEmpty();
        }, 15000)) qFatal("The run was not accepted");
    QMetaObject::invokeMethod(view, "openRun", Q_ARG(QString, id));
}

// T reaches the run's recorded inputs, Return opens one, and Alt+Left returns
// to the same run; from another section it returns to the page left behind.
void exerciseBack(QQuickWindow *window) {
    QMetaObject::invokeMethod(window, "navigate", Q_ARG(QString, QStringLiteral("models")));
    QQuickItem *view = nullptr;
    if (!QTest::qWaitFor([&] {
            view = catalog(window->contentItem());
            return view && view->property("shownModels").value<QJSValue>().property("length").toInt() == 4;
        }, 15000)) qFatal("Stock models did not load");
    const auto first = view->property("shownModels").value<QJSValue>().property(0).property("id").toString();
    QMetaObject::invokeMethod(view, "openModel", Q_ARG(QString, first));
    chooseInput(view);
    runInput(view, "workbench.evaluate", {});
    auto run = [&] { return view->property("runId").toString(); };
    if (!QTest::qWaitFor([&] { return !run().isEmpty() && view->property("run").value<QJSValue>().isObject(); }, 20000))
        qFatal("The evaluation did not open");
    const auto id = run();
    QTest::qWait(300);
    window->contentItem()->forceActiveFocus();
    QTest::keyClick(window, Qt::Key_T);
    auto *input = window->activeFocusItem();
    if (!input || input->property("opens").toBool() != true) qFatal("T did not reach the run's trace");
    QTest::keyClick(window, Qt::Key_Return);
    if (!run().isEmpty()) qFatal("Return did not open the traced dataset");
    // Leaving an open list of uses and coming back keeps it open.
    QQuickItem *uses = nullptr;
    if (!QTest::qWaitFor([&] { return (uses = button(window->contentItem(), "History and uses")) != nullptr; }, 10000)) qFatal("The dataset offers no history");
    QMetaObject::invokeMethod(uses, "click");
    auto listed = [&] { return button(window->contentItem(), "Hide history") != nullptr; };
    if (!QTest::qWaitFor(listed, 10000)) qFatal("The history did not open");
    QMetaObject::invokeMethod(window, "navigate", Q_ARG(QString, QStringLiteral("problems")));
    QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
    if (!QTest::qWaitFor(listed, 10000)) qFatal("Back closed the dataset's history");
    QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
    if (!QTest::qWaitFor([&] { return run() == id; }, 5000)) qFatal("Back did not return to the run");
    QMetaObject::invokeMethod(window, "navigate", Q_ARG(QString, QStringLiteral("problems")));
    if (window->property("section").toString() != "problems") qFatal("Problems did not open");
    QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
    if (window->property("section").toString() != "models" || run() != id) qFatal("Back did not restore the page");
    qInfo() << "Trace and Back ok";
    QCoreApplication::quit();
}

// Repeat a run on another input by keyboard alone: Ctrl+D, Return, type,
// Return, Ctrl+Return. Selecting other rows never changes the run being put
// together, and the original keeps its record.
void exerciseRuns(QQuickWindow *window) {
    QMetaObject::invokeMethod(window, "navigate", Q_ARG(QString, QStringLiteral("models")));
    QQuickItem *view = nullptr;
    if (!QTest::qWaitFor([&] {
            view = catalog(window->contentItem());
            return view && view->property("shownModels").value<QJSValue>().property("length").toInt() == 4;
        }, 15000)) qFatal("Stock models did not load");
    QMetaObject::invokeMethod(view, "openModel", Q_ARG(QString, QStringLiteral("employee-scheduling")));
    chooseInput(view);
    auto *app = view->property("app").value<QObject *>();
    const auto input = view->property("datasetId").toString();
    QSignalSpy replies(app, SIGNAL(workbenchReply(QString,QString)));
    const auto copy = QJsonDocument(QJsonObject{{"dataset", input}, {"operations", QJsonArray{}}, {"name", "Zebra ward"}}).toJson();
    QMetaObject::invokeMethod(app, "workbench", Q_ARG(QString, QStringLiteral("test:copy")),
                              Q_ARG(QString, QStringLiteral("workbench.dataset_patch")), Q_ARG(QString, QString::fromUtf8(copy)));
    if (!QTest::qWaitFor([&] {
            while (!replies.isEmpty()) if (replies.takeFirst().first().toString() == "test:copy") return true;
            return false;
        }, 15000)) qFatal("No second input");
    runInput(view, "workbench.evaluate", {});
    auto done = [&] { return view->property("run").value<QJSValue>().property("status").toString() == "completed"; };
    if (!QTest::qWaitFor(done, 30000)) qFatal("The first run did not finish");
    const auto original = view->property("runId").toString();

    QMetaObject::invokeMethod(window, "navigate", Q_ARG(QString, QStringLiteral("runs")));
    auto *table = visibleNamed(window->contentItem(), "runTable");
    if (!table) qFatal("Runs has no table");
    QQuickItem *pane = table;
    while (pane && !pane->property("draftRows").isValid()) pane = pane->parentItem();
    if (!pane) qFatal("The table has no runs pane");
    // The whole table and its toolbar fit, down to the smallest window.
    auto *finder = visibleNamed(pane, "runSearch");
    const auto size = window->size();
    for (int width = window->minimumWidth(); width <= 1920; width += 48) {
        window->resize(width, size.height());
        if (!QTest::qWaitFor([&] { return window->contentItem()->width() == width; }, 2000)) qFatal("The window stayed at %d", window->width());
        QTest::qWait(20);
        const auto last = pane->property("columns").value<QJSValue>().property("started");
        const auto end = pane->mapToScene(QPointF(last.property("x").toNumber() + last.property("w").toNumber(), 0)).x();
        const auto tools = finder ? finder->mapToScene(QPointF(finder->width(), 0)).x() : 1e9;
        if (qMax(end, tools) > width + 0.5) qFatal("Runs loses %.0f px at %d", qMax(end, tools) - width, width);
    }
    window->resize(size);
    QTest::qWait(20);
    auto length = [&](const char *name) { return pane->property(name).value<QJSValue>().property("length").toInt(); };
    if (!QTest::qWaitFor([&] { return pane->property("selected").toString() == original; }, 15000)) qFatal("The newest run is not selected");
    table->forceActiveFocus();
    QTest::keyClick(window, Qt::Key_D, Qt::ControlModifier);
    if (!QTest::qWaitFor([&] { return length("drafts") == 1 && !pane->property("saving").toBool(); }, 15000)) qFatal("Ctrl+D did not repeat the run");
    const auto draft = pane->property("selected").toString();
    if (draft == original) qFatal("The new row is not selected");
    auto field = [&] { return window->activeFocusItem() && window->activeFocusItem()->objectName() == "cellQuery" ? window->activeFocusItem() : nullptr; };
    // Escape leaves the cell as it was and the table keeps the keyboard.
    QTest::keyClick(window, Qt::Key_Return);
    if (!QTest::qWaitFor([&] { return field() != nullptr; }, 5000)) qFatal("Return did not edit the input");
    QTest::keyClick(window, Qt::Key_Escape);
    if (!QTest::qWaitFor([&] { return table->hasActiveFocus(); }, 5000)) qFatal("Escape did not return to the table");
    // Typing goes to the cell, ahead of the page's single-key shortcuts.
    QTest::keyClick(window, Qt::Key_Z);
    if (!QTest::qWaitFor([&] { return field() && field()->property("text").toString() == "z"; }, 5000)) qFatal("Typing did not start the edit");
    for (auto k : {Qt::Key_E, Qt::Key_B}) QTest::keyClick(window, k);
    QTest::qWait(1500);
    QTest::keyClick(window, Qt::Key_Return);
    auto record = [&] { return pane->property("drafts").value<QJSValue>().property(0); };
    if (!QTest::qWaitFor([&] { return record().property("input").property("name").toString() == "Zebra ward"; }, 15000)) qFatal("Return did not choose the typed input");
    if (record().property("changes").property("length").toInt() != 1) qFatal("More than the input changed");
    // A setting for this run alone, typed beside the plan.
    auto *idle = visibleNamed(window->contentItem(), "idleLimit");
    if (idle) qFatal("An evaluation has no search limit");
    QMetaObject::invokeMethod(pane, "change", Q_ARG(QVariant, QVariant(QVariantMap{{"evaluate", false}, {"overrides", QVariantMap{{"solve", QVariantMap{{"seconds", 6}}}}}})));
    if (!QTest::qWaitFor([&] { idle = visibleNamed(window->contentItem(), "idleLimit"); return idle && idle->isEnabled(); }, 15000)) qFatal("A solve has no idle limit");
    idle->forceActiveFocus();
    QTest::keyClick(window, Qt::Key_4);
    QTest::keyClick(window, Qt::Key_Return);
    auto held = [&] { return record().property("overrides").property("solve").property("unimproved_seconds").toInt(); };
    if (!QTest::qWaitFor([&] { return held() == 4 && !pane->property("saving").toBool(); }, 15000)) qFatal("The idle limit was not kept");
    table->forceActiveFocus();
    const auto edit = record().property("edit_token").toString();
    QTest::keyClick(window, Qt::Key_Down);
    if (pane->property("selected").toString() != original) qFatal("Down did not reach the original");
    if (!QTest::qWaitFor([&] { return pane->property("shown").value<QJSValue>().property("id").toString() == original; }, 15000)) qFatal("The original was not shown");
    if (record().property("edit_token").toString() != edit) qFatal("Looking at a run changed the one being put together");
    QTest::keyClick(window, Qt::Key_Up);
    QTest::keyClick(window, Qt::Key_Return, Qt::ControlModifier);
    if (!QTest::qWaitFor([&] {
            const auto row = pane->property("row").value<QJSValue>();
            return length("drafts") == 0 && row.property("input").toString() == "Zebra ward" && row.property("status").toString() == "completed";
        }, 40000)) qFatal("Ctrl+Return did not run it: %s", qPrintable(pane->property("notice").toString()));
    if (length("runs") < 2) qFatal("The original run is gone");
    if (const auto shot = qEnvironmentVariable("STUDIO_TEST_SHOT"); !shot.isEmpty()) window->grabWindow().save(shot);
    // Data that is not listed is added from the cell; Back keeps the run waiting.
    table->forceActiveFocus();
    QMetaObject::invokeMethod(pane, "begin", Q_ARG(QVariant, QVariant(QVariantMap{})));
    if (!QTest::qWaitFor([&] { return length("drafts") == 1 && !pane->property("saving").toBool(); }, 15000)) qFatal("No run to add data to");
    const auto waiting = pane->property("selected").toString();
    table->forceActiveFocus();
    QTest::keyClick(window, Qt::Key_Return);
    if (!QTest::qWaitFor([&] { return field() != nullptr; }, 5000)) qFatal("The new run's input did not open");
    for (int n = 0; n < 3; ++n) QTest::keyClick(window, Qt::Key_Q);
    QTest::qWait(500);
    QTest::keyClick(window, Qt::Key_Return);
    if (!QTest::qWaitFor([&] { return button(window->contentItem(), "Check file") != nullptr; }, 5000)) qFatal("The input cell offers no way to add data");
    QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
    if (!QTest::qWaitFor([&] { return pane->property("active").toBool(); }, 5000) || pane->property("selected").toString() != waiting)
        qFatal("Leaving the import lost the run");
    table->forceActiveFocus();
    QTest::keyClick(window, Qt::Key_Delete);
    if (!QTest::qWaitFor([&] { return length("drafts") == 0; }, 15000)) qFatal("The waiting run was not discarded");
    // Discarding goes on to the next row, and the selected row stays in view.
    auto inView = [&] {
        const auto *row = table->property("currentItem").value<QQuickItem *>();
        const qreal top = table->property("contentY").toReal();
        return row && row->y() >= top - 0.5 && row->y() + row->height() <= top + table->height() + 0.5;
    };
    const auto kept = pane->property("selected").toString();
    for (int n = 1; n <= 12; ++n) {
        QMetaObject::invokeMethod(pane, "begin", Q_ARG(QVariant, QVariant(QVariantMap{})));
        if (!QTest::qWaitFor([&] { return length("drafts") == n && !pane->property("saving").toBool() && inView(); }, 15000)) qFatal("New row %d is not in view", n);
    }
    table->forceActiveFocus();
    for (int n = 1; n <= 11; ++n) QTest::keyClick(window, Qt::Key_Down);
    for (int n = 11; n >= 0; --n) {
        QTest::keyClick(window, Qt::Key_Delete);
        if (!QTest::qWaitFor([&] { return length("drafts") == n; }, 15000)) qFatal("Delete did not discard the row");
        if (!inView()) qFatal("The row after a discarded one is out of view");
        if (n && pane->property("selected").toString() != kept) qFatal("Discarding the last new row did not go on to the next run");
        if (n) QTest::keyClick(window, Qt::Key_Up);
    }
    // Space marks a run and Down goes on to the next; then both side by side,
    // and the solve among the model's others.
    const auto solved = pane->property("selected").toString();
    table->forceActiveFocus();
    if (!QTest::qWaitFor([&] { return pane->property("shown").value<QJSValue>().property("id").toString() == solved; }, 15000)) qFatal("The solve was not shown");
    QTest::keyClick(window, Qt::Key_Space);
    QTest::keyClick(window, Qt::Key_Down);
    // The next run never stands above the evidence of the one before.
    QMetaObject::invokeMethod(pane, "load");
    if (const auto left = pane->property("shown").value<QJSValue>().property("id"); left.isString() && left.toString() == solved)
        qFatal("The run before is still shown");
    if (pane->property("drawing").value<QJSValue>().isObject()) qFatal("The plan before is still drawn");
    QTest::keyClick(window, Qt::Key_Space);
    if (length("comparable") != 2) qFatal("Space and Down did not mark two runs");
    // Ctrl and a click unmark a row and mark it again.
    auto ctrlClick = [&] {
        auto *row = table->property("currentItem").value<QQuickItem *>();
        QTest::mouseClick(window, Qt::LeftButton, Qt::ControlModifier, row->mapToScene(QPointF(16, row->height() / 2)).toPoint());
    };
    ctrlClick();
    if (!QTest::qWaitFor([&] { return length("comparable") == 1; }, 2000)) qFatal("Ctrl and a click did not unmark the run");
    QTest::qWait(QGuiApplication::styleHints()->mouseDoubleClickInterval() + 50);
    ctrlClick();
    if (!QTest::qWaitFor([&] { return length("comparable") == 2; }, 2000)) qFatal("Ctrl and a click did not mark the run");
    // They also start an experiment, with no model to choose first. Back
    // returns to the same marks.
    auto *trial = button(window->contentItem(), "Experiment with 2 runs");
    if (!trial || !trial->isEnabled()) qFatal("The marked runs cannot start an experiment");
    QMetaObject::invokeMethod(trial, "click");
    QQuickItem *cells = nullptr;
    auto planned = [&](const char *name) { return cells->property(name).value<QJSValue>().property("length").toInt(); };
    if (!QTest::qWaitFor([&] {
            cells = visibleNamed(window->contentItem(), "experimentGrid");
            return cells && planned("datasets") == 2 && planned("versions") == 1 && cells->property("seconds").toInt() == 6;
        }, 15000)) qFatal("The experiment did not start from the marked runs");
    QMetaObject::invokeMethod(button(window->contentItem(), "Add version"), "click");
    if (!QTest::qWaitFor([&] { return field() != nullptr; }, 5000)) qFatal("Add version opened no list");
    QTest::keyClick(window, Qt::Key_Escape);
    QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
    if (!QTest::qWaitFor([&] { return length("comparable") == 2; }, 15000)) qFatal("Back lost the marked runs");
    auto *compare = button(window->contentItem(), "Compare 2 runs");
    if (!compare || !compare->isEnabled()) qFatal("The marked runs cannot be compared");
    QMetaObject::invokeMethod(compare, "click");
    if (!QTest::qWaitFor([&] {
            auto *rows = visibleNamed(window->contentItem(), "comparisonRows");
            return rows && rows->property("count").toInt() > 0;
        }, 15000)) qFatal("The comparison lists no differences");
    // The model's own details can arrive after the comparison.
    QQuickItem *trends = nullptr;
    if (!QTest::qWaitFor([&] { return (trends = button(window->contentItem(), "Trends")) != nullptr; }, 15000))
        qFatal("No Trends beside the comparison");
    QMetaObject::invokeMethod(trends, "click");
    if (!QTest::qWaitFor([&] {
            auto *solves = visibleNamed(window->contentItem(), "recordTable");
            return solves && solves->parentItem()->property("selected").toString() == solved;
        }, 15000)) qFatal("Trends did not select the newest solve");
    exerciseWidths(window);
    QTest::qWait(300);
    // A replan with a cutoff opens the run that solves it, already frozen.
    QMetaObject::invokeMethod(view, "openModel", Q_ARG(QString, QStringLiteral("employee-scheduling")));
    QObject *inspector = nullptr;
    for (auto *child : view->findChildren<QObject *>())
        if (child->property("disruptionDay").isValid()) inspector = child;
    if (!inspector) qFatal("No plan inspector");
    QMetaObject::invokeMethod(inspector, "created", Q_ARG(QString, input), Q_ARG(QString, QStringLiteral("2027-03-03 06:00")));
    if (!QTest::qWaitFor([&] {
            return length("drafts") == 1 && record().property("dataset").toString() == input
                && record().property("overrides").property("solve").property("freeze_before").toString() == "2027-03-03T06:00";
        }, 15000)) qFatal("The replan lost its cutoff");
    // A Problem starts a run that is already filed in it.
    QMetaObject::invokeMethod(window, "navigate", Q_ARG(QString, QStringLiteral("problems")));
    QQuickItem *start = nullptr;
    auto offered = [&](const char *text) { return (start = button(window->contentItem(), text)) && start->isEnabled(); };
    if (!QTest::qWaitFor([&] { return offered("New Problem"); }, 15000)) qFatal("Problems offers no new one");
    QMetaObject::invokeMethod(start, "click");
    for (const auto key : {Qt::Key_D, Qt::Key_E, Qt::Key_P, Qt::Key_O, Qt::Key_T}) QTest::keyClick(window, key);
    QTest::keyClick(window, Qt::Key_Return);
    if (!QTest::qWaitFor([&] { return offered("New run"); }, 15000)) qFatal("The new Problem offers no run");
    QMetaObject::invokeMethod(start, "click");
    if (!QTest::qWaitFor([&] { return length("drafts") == 2 && !record().property("problem").toString().isEmpty() && record().property("problem").isString(); }, 15000))
        qFatal("The run is not filed in its Problem");
    // Back in the Problem, its runs and then the list of Problems.
    QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
    if (!QTest::qWaitFor([&] { return offered("New run"); }, 15000)) qFatal("Back lost the Problem");
    if (visibleNamed(window->contentItem(), "recordTable")) exerciseWidths(window);
    // Choosing the open section again lists its records; Back returns.
    QMetaObject::invokeMethod(window, "navigate", Q_ARG(QString, QStringLiteral("problems")));
    if (!QTest::qWaitFor([&] { return offered("New Problem"); }, 15000)) qFatal("Problems did not return to its list");
    QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
    if (!QTest::qWaitFor([&] { return offered("New run"); }, 15000)) qFatal("Back lost the Problem after its list");
    QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
    if (!QTest::qWaitFor([&] { return offered("New Problem") && visibleNamed(window->contentItem(), "recordTable"); }, 15000))
        qFatal("The Problem is not listed");
    exerciseWidths(window);
    // It opens again from the list by keyboard.
    for (const auto key : {Qt::Key_Slash, Qt::Key_D, Qt::Key_E, Qt::Key_P, Qt::Key_Down, Qt::Key_Return}) QTest::keyClick(window, key);
    if (!QTest::qWaitFor([&] { return offered("New run"); }, 15000)) qFatal("Return did not open the Problem");
    qInfo() << "Repeated on another input by keyboard";
    QCoreApplication::quit();
}

// Use the actual desktop bridge, the saved run and the visible drawing. A CLI
// view alone misses errors while QML constructs the run selector.
void exerciseFinishedPlan(QQuickWindow *window) {
    QMetaObject::invokeMethod(window, "navigate", Q_ARG(QString, QStringLiteral("models")));
    QQuickItem *view = nullptr;
    if (!QTest::qWaitFor([&] {
            view = catalog(window->contentItem());
            return view && view->property("shownModels").value<QJSValue>().property("length").toInt() == 4;
        }, 15000)) qFatal("Stock models did not load");
    const auto model = QStringLiteral("employee-scheduling");
    QMetaObject::invokeMethod(view, "openModel", Q_ARG(QString, model));
    chooseInput(view);
    runInput(view, "workbench.solve", {{"overrides", QJsonObject{{"solve", QJsonObject{{"seconds", 3}}}}}});
    auto run = [&] { return view->property("run").value<QJSValue>(); };
    if (!QTest::qWaitFor([&] { return run().property("status").toString() == "completed"; }, 45000))
        qFatal("No finished roster: %s %s", qPrintable(run().property("status").toString()),
               qPrintable(view->property("notice").toString()));
    const auto id = run().property("id").toString();
    // The run's own page draws the plan it left.
    if (!QTest::qWaitFor([&] {
            for (auto *child : view->findChildren<QObject *>())
                if (child->property("replayed").isValid() && child->property("subject").toString() == id) return true;
            return false;
        }, 20000)) qFatal("The run page did not draw its plan");
    // The smallest window shows the roster or its details, each in full.
    const auto size = window->size();
    window->resize(window->minimumSize());
    QQuickItem *details = nullptr;
    if (!QTest::qWaitFor([&] {
            const auto *grid = visibleNamed(window->contentItem(), "scheduleGrid");
            details = button(window->contentItem(), "Show model inspector");
            return grid && grid->height() >= 120 && details
                && details->mapToScene(QPointF(details->width(), 0)).x() <= window->width();
        }, 5000)) qFatal("The smallest window leaves no room for the roster");
    QMetaObject::invokeMethod(details, "click");
    if (!QTest::qWaitFor([&] { return !visibleNamed(window->contentItem(), "scheduleGrid") && button(window->contentItem(), "Hide model inspector"); }, 5000))
        qFatal("The details did not take the page");
    QMetaObject::invokeMethod(button(window->contentItem(), "Hide model inspector"), "click");
    window->resize(size);
    if (!QTest::qWaitFor([&] { return visibleNamed(window->contentItem(), "scheduleGrid") != nullptr; }, 5000)) qFatal("The roster did not come back");
    auto *inspect = button(window->contentItem(), "Inspect plan");
    if (id.isEmpty() || !inspect || !inspect->isEnabled()) qFatal("No Inspect plan action");
    auto *app = view->property("app").value<QObject *>();
    QSignalSpy replies(app, SIGNAL(workbenchReply(QString,QString)));
    if (!replies.isValid()) qFatal("Cannot observe the desktop replies");
    inspect->forceActiveFocus();
    QTest::keyClick(window, Qt::Key_Space);
    auto drawn = [&](auto &visit, QQuickItem *item) -> bool {
        if (!item->isVisible()) return false;
        if (item->width() > 0 && item->height() > 0 && item->property("planData").isValid()
            && item->property("visibleLanes").value<QJSValue>().property("length").toInt() > 0) return true;
        for (auto *child : item->childItems()) if (visit(visit, child)) return true;
        return false;
    };
    if (!QTest::qWaitFor([&] {
            while (!replies.isEmpty()) {
                auto reply = replies.takeFirst();
                if (!reply.first().toString().startsWith("plan:")) continue;
                const auto body = QJsonDocument::fromJson(reply.last().toString().toUtf8()).object();
                if (!body["ok"].toBool()) qFatal("Inspect plan: %s: %s", qPrintable(body["code"].toString()), qPrintable(body["error"].toString()));
            }
            return drawn(drawn, window->contentItem());
        }, 20000)) qFatal("Finished roster has no visible lanes");
    qInfo() << "Finished roster drawn" << id;
    QCoreApplication::quit();
}

// The rows of the menu that is open, top to bottom.
void offered(QQuickItem *item, QList<QQuickItem *> &rows) {
    if (!item->isVisible()) return;
    if (item->property("act").isValid() && item->property("parted").isValid()) rows << item;
    for (auto *child : item->childItems()) offered(child, rows);
}

// What the page says about the last change.
QString catalogNotice(QQuickItem *item) {
    while (item && !item->property("notice").isValid()) {
        QQuickItem *next = nullptr;
        for (auto *child : item->childItems()) if (child->isVisible() && !catalogNotice(child).isEmpty()) next = child;
        item = next;
    }
    return item ? item->property("notice").toString() : QString();
}

// Every table answers a right-click and the Menu key with the same actions,
// for the row it is about. A right-click selects and starts nothing.
void exerciseMenus(QQuickWindow *window) {
    auto rows = [&] { QList<QQuickItem *> found; offered(window->contentItem(), found); return found; };
    auto names = [&] { QStringList found; for (auto *row : rows()) found << row->property("text").toString(); return found; };
    auto opened = [&](const char *what) {
        if (!QTest::qWaitFor([&] { return !rows().isEmpty(); }, 3000)) qFatal("%s opened no menu", what);
        QTest::qWait(250);
        for (auto *row : rows()) if (row->height() < 20 || row->property("text").toString().isEmpty()) qFatal("%s opened a menu with an empty stop", what);
    };
    auto closed = [&](const char *what) {
        if (!QTest::qWaitFor([&] { return rows().isEmpty(); }, 3000)) qFatal("%s left the menu open", what);
        QTest::qWait(50);
    };
    auto choose = [&](const QString &name) {
        const auto shown = rows();
        const auto at = names().indexOf(name);
        if (at < 0) qFatal("The menu does not offer %s: %s", qPrintable(name), qPrintable(names().join(", ")));
        // Opened by the pointer, nothing is current until the first press.
        const bool resting = std::none_of(shown.begin(), shown.end(), [](auto *row) { return row->property("highlighted").toBool(); });
        for (int i = resting ? -1 : 0; i < at; ++i) QTest::keyClick(window, Qt::Key_Down);
        if (!rows().at(at)->property("highlighted").toBool()) qFatal("%d presses of Down did not reach %s", int(at), qPrintable(name));
        QTest::keyClick(window, Qt::Key_Return);
        closed("Return");
    };
    QQuickItem *table = nullptr;
    auto visit = [&](const char *section) {
        QMetaObject::invokeMethod(window, "navigate", Q_ARG(QString, QString::fromLatin1(section)));
        if (!QTest::qWaitFor([&] {
                table = visibleNamed(window->contentItem(), "recordTable");
                return table && table->property("count").toInt() > 1;
            }, 15000)) qFatal("%s lists nothing", section);
        QTest::qWait(300);
        table->forceActiveFocus();
        QTest::keyClick(window, Qt::Key_Home);
    };
    auto pane = [&] { return table->parentItem(); };
    auto selected = [&] { return pane()->property("selected").toString(); };
    auto count = [&] { return table->property("count").toInt(); };
    for (const auto *section : {"models", "datasets", "profiles"}) {
        visit(section);
        const auto first = selected();
        // From the keyboard it opens at the row, wherever the pointer rests.
        QTest::mouseMove(window, QPoint(window->width() - 40, window->height() - 60));
        QStringList spoken;
        for (const auto &keys : {std::pair{Qt::Key_Menu, Qt::NoModifier}, std::pair{Qt::Key_F10, Qt::ShiftModifier}}) {
            QTest::keyClick(window, keys.first, keys.second);
            opened("The keyboard");
            auto *current = qvariant_cast<QQuickItem *>(table->property("currentItem"));
            const auto under = current->mapToScene(QPointF(0, current->height()));
            const auto top = rows().first()->mapToScene(QPointF(0, 0));
            if (qAbs(top.x() - under.x()) > 40 || qAbs(top.y() - under.y()) > 40) qFatal("The menu of %s opened away from its row", section);
            if (!rows().first()->property("highlighted").toBool()) qFatal("The first action of %s is not current", section);
            spoken = names();
            QTest::keyClick(window, Qt::Key_Escape);
            closed("Escape");
            if (!table->hasActiveFocus()) qFatal("Escape did not return to the %s", section);
        }
        // The pointer: the second row is selected, offered and not opened.
        QTest::keyClick(window, Qt::Key_Down);
        const auto second = selected();
        QTest::keyClick(window, Qt::Key_Home);
        if (second == first || selected() != first) qFatal("Arrows did not move in %s", section);
        auto *row = qvariant_cast<QQuickItem *>(table->property("currentItem"));
        const auto at = row->mapToScene(QPointF(200, row->height() * 1.5)).toPoint();
        QTest::mouseClick(window, Qt::RightButton, {}, at);
        opened("A right-click");
        if (selected() != second) qFatal("A right-click did not select its row in %s", section);
        if (window->property("section").toString() != section) qFatal("A right-click opened a record of %s", section);
        if (names().first() != spoken.first()) qFatal("Mouse and keyboard offer different actions in %s", section);
        QTest::keyClick(window, Qt::Key_Escape);
        closed("Escape");
        QTest::keyClick(window, Qt::Key_C, Qt::ControlModifier);
        if (QGuiApplication::clipboard()->text() != second) qFatal("Ctrl+C did not copy the ID in %s", section);
    }
    // Rename, copy and hold out where the record is listed.
    visit("datasets");
    const auto source = selected();
    const int before = count();
    QTest::keyClick(window, Qt::Key_Menu);
    opened("Menu");
    choose("Duplicate");
    if (!QTest::qWaitFor([&] { return count() == before + 1 && selected() != source; }, 20000)) qFatal("Duplicate made no copy");
    const auto copy = selected();
    auto field = [&](const char *name) { return pane()->property("row").value<QJSValue>().property(name); };
    if (!QTest::qWaitFor([&] { return field("id").toString() == copy; }, 5000)) qFatal("The copy is not listed");
    QTest::keyClick(window, Qt::Key_F2);
    if (!QTest::qWaitFor([&] { auto *f = window->activeFocusItem(); return f && f->objectName() == "nameEditor"; }, 3000)) qFatal("F2 did not edit the name");
    for (auto k : {Qt::Key_Q, Qt::Key_X}) QTest::keyClick(window, k);
    QTest::keyClick(window, Qt::Key_Return);
    if (!QTest::qWaitFor([&] { return field("name").toString() == "qx" && field("id").toString() == copy; }, 10000)) qFatal("The name was not saved");
    if (!QTest::qWaitFor([&] { return table->hasActiveFocus(); }, 3000)) qFatal("Renaming did not return to the table");
    QTest::keyClick(window, Qt::Key_Menu);
    opened("Menu");
    choose("Hold out for final runs");
    if (!QTest::qWaitFor([&] { return field("held_out").toBool(); }, 10000)) qFatal("The input was not held out");
    // Delete only asks; keeping it changes nothing, confirming removes it.
    auto confirm = [&] { return button(window->contentItem(), "Delete"); };
    QTest::keyClick(window, Qt::Key_Delete);
    if (!QTest::qWaitFor([&] { return confirm() && confirm()->isEnabled(); }, 10000)) qFatal("Delete did not ask");
    QTest::keyClick(window, Qt::Key_Escape);
    if (!QTest::qWaitFor([&] { return !confirm() && table->hasActiveFocus(); }, 3000) || count() != before + 1) qFatal("Escape did not keep the dataset");
    QTest::keyClick(window, Qt::Key_Menu);
    opened("Menu");
    choose(QStringLiteral("Delete\u2026"));
    if (!QTest::qWaitFor([&] { return confirm() && confirm()->isEnabled(); }, 10000)) qFatal("The menu's Delete did not ask");
    QMetaObject::invokeMethod(confirm(), "click");
    if (!QTest::qWaitFor([&] { return count() == before; }, 10000)) qFatal("The dataset was not deleted: %s", qPrintable(catalogNotice(window->contentItem())));
    // A run being put together offers what applies to it, and Escape is not text.
    visit("datasets");
    QTest::keyClick(window, Qt::Key_End);
    const auto wanted = selected();
    QTest::keyClick(window, Qt::Key_Menu);
    opened("Menu");
    choose("New run");
    QQuickItem *runs = nullptr, *board = nullptr;
    if (!QTest::qWaitFor([&] {
            runs = visibleNamed(window->contentItem(), "runTable");
            if (!runs) return false;
            for (board = runs; board && !board->property("draftRows").isValid();) board = board->parentItem();
            return board && !board->property("saving").toBool()
                && board->property("row").value<QJSValue>().property("draft").property("dataset").toString() == wanted;
        }, 30000)) qFatal("New run put nothing together");
    QTest::qWait(300);
    runs->forceActiveFocus();
    QTest::keyClick(window, Qt::Key_Escape);
    QTest::qWait(200);
    if (auto *f = window->activeFocusItem(); f && f->objectName() == "cellQuery") qFatal("Escape opened an editor");
    QTest::keyClick(window, Qt::Key_Menu);
    opened("Menu on a run");
    if (!names().contains("Discard") || names().contains("Repeat") || names().contains("Rename")) qFatal("A draft offers %s", qPrintable(names().join(", ")));
    // Another run may be waiting to be started; only this one goes.
    auto waiting = [&] { return board->property("drafts").value<QJSValue>().property("length").toInt(); };
    const int drafts = waiting();
    choose("Discard");
    if (!QTest::qWaitFor([&] { return waiting() == drafts - 1; }, 10000)) qFatal("The draft was not discarded");
    // A finished run is renamed where it is listed.
    QTest::qWait(300);
    runs->forceActiveFocus();
    QTest::keyClick(window, Qt::Key_End);
    const auto chosen = board->property("selected").toString();
    QTest::keyClick(window, Qt::Key_F10, Qt::ShiftModifier);
    opened("Shift+F10 on a run");
    if (names().contains("Discard") || names().contains("Stop")) qFatal("A finished run offers %s", qPrintable(names().join(", ")));
    choose("Rename");
    if (!QTest::qWaitFor([&] { auto *f = window->activeFocusItem(); return f && f->objectName() == "nameEditor"; }, 3000)) qFatal("The menu did not edit the run's name");
    for (auto k : {Qt::Key_Z, Qt::Key_Q}) QTest::keyClick(window, k);
    QTest::keyClick(window, Qt::Key_Return);
    if (!QTest::qWaitFor([&] {
            const auto row = board->property("row").value<QJSValue>();
            return row.property("id").toString() == chosen && row.property("label").toString() == "zq";
        }, 10000)) qFatal("The run was not renamed: %s", qPrintable(board->property("notice").toString()));
    // Records that are not in a table have the same menu.
    QMetaObject::invokeMethod(window, "navigate", Q_ARG(QString, QStringLiteral("artifacts")));
    QQuickItem *listed = nullptr;
    if (!QTest::qWaitFor([&] {
            listed = nullptr;
            QList<QQuickItem *> open{window->contentItem()};
            while (!open.isEmpty() && !listed) {
                auto *item = open.takeFirst();
                if (!item->isVisible()) continue;
                if (item->inherits("QQuickAbstractButton") && item->property("modelData").value<QJSValue>().hasProperty("sha256")) listed = item;
                else if (item->property("modelData").toMap().contains("sha256")) listed = item;
                open << item->childItems();
            }
            return listed != nullptr;
        }, 15000)) qFatal("No artifact is listed");
    QTest::mouseClick(window, Qt::RightButton, {}, listed->mapToScene(QPointF(200, listed->height() / 2)).toPoint());
    opened("A right-click on an artifact");
    choose("Copy SHA-256");
    if (QGuiApplication::clipboard()->text().size() != 64) qFatal("The digest was not copied");
    // Text answers the keyboard too, at its cursor.
    visit("datasets");
    std::function<QQuickItem *(QQuickItem *)> editor = [&](QQuickItem *item) -> QQuickItem * {
        if (!item->isVisible()) return nullptr;
        if (item->inherits("QQuickTextField") && item->isEnabled()) return item;
        for (auto *child : item->childItems()) if (auto *found = editor(child)) return found;
        return nullptr;
    };
    auto *field2 = editor(pane()->parentItem());
    for (auto *up = pane()->parentItem(); !field2 && up; up = up->parentItem()) field2 = editor(up);
    if (!field2) qFatal("No search field over the datasets");
    field2->forceActiveFocus();
    QTest::keyClick(window, Qt::Key_A);
    QTest::keyClick(window, Qt::Key_F10, Qt::ShiftModifier);
    std::function<QQuickItem *(QQuickItem *, const QString &)> entry = [&](QQuickItem *item, const QString &text) -> QQuickItem * {
        if (!item->isVisible()) return nullptr;
        if (item->inherits("QQuickMenuItem") && item->property("text").toString() == text) return item;
        for (auto *child : item->childItems()) if (auto *found = entry(child, text)) return found;
        return nullptr;
    };
    if (!QTest::qWaitFor([&] { return entry(window->contentItem(), "Select all") != nullptr; }, 3000)) qFatal("Shift+F10 opened no menu in a text field");
    QTest::qWait(250);
    QTest::keyClick(window, Qt::Key_Escape);
    if (!QTest::qWaitFor([&] { return !entry(window->contentItem(), "Select all") && field2->hasActiveFocus(); }, 3000)) qFatal("Escape did not return to the text field");
    qInfo() << "Menus ok";
    QCoreApplication::quit();
}

void exercise() {
    auto *window = qobject_cast<QQuickWindow *>(QGuiApplication::focusWindow());
    if (!window) qFatal("Desktop has no active window");
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Sizes") return exerciseSizes(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "FinishedPlan") return exerciseFinishedPlan(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Back") return exerciseBack(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Runs") return exerciseRuns(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Menus") return exerciseMenus(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Pages") return exercisePages(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Experiments") return exerciseExperimentCells(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Schedule") return exerciseSchedule(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Volume") return exerciseVolume(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Routes") return exerciseRouteGaps(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Map") return exerciseMapStyles(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Check") return exerciseCheckView(window);
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Load") return exerciseLoad(window);
    auto key = [window](Qt::Key k) { QTest::keyClick(window, k); };
    // Search can open from a page where nothing holds the keyboard.
    if (qEnvironmentVariable("STUDIO_TEST_KEY") == "Space") {
        QMetaObject::invokeMethod(window, "navigate", Q_ARG(QString, "experiments"));
        QTest::qWait(500);
        for (auto *item = window->activeFocusItem(); item && item != window->contentItem(); item = window->activeFocusItem()) item->setFocus(false);
    }
    QTest::keyClick(window, Qt::Key_P, Qt::ControlModifier);
    for (auto k : {Qt::Key_M, Qt::Key_O, Qt::Key_D, Qt::Key_E, Qt::Key_L, Qt::Key_S}) key(k);
    key(Qt::Key_Return);
    if (!QTest::qWaitFor([&] { return catalog(window->contentItem()) != nullptr; }, 3000))
        qFatal("Palette did not open Models");
    auto *view = catalog(window->contentItem());
    auto shown = [view]() { return view->property("shownModels").value<QJSValue>().property("length").toInt(); };
    if (!QTest::qWaitFor([&] { return shown() == 4; }, 15000)) qFatal("Stock models did not load");
    // The models can load before the palette has given up the keyboard, and
    // a slash typed into its field is text.
    if (!QTest::qWaitFor([&] {
            auto *focus = window->activeFocusItem();
            return !focus || !focus->inherits("QQuickTextInput");
        }, 3000)) {
        auto *focus = window->activeFocusItem();
        qFatal("After the palette the keyboard is in %s \"%s\", visible %d", focus->metaObject()->className(),
               qPrintable(focus->property("placeholderText").toString()), focus->isVisible());
    }
    key(Qt::Key_Slash);
    key(Qt::Key_Z);
    key(Qt::Key_Z);
    if (view->property("modelQuery").toString() != "zz" || shown() != 0) qFatal("Search did not filter the models");
    key(Qt::Key_Escape);
    if (!view->property("modelQuery").toString().isEmpty() || shown() != 4) qFatal("Escape did not restore the catalog");
    key(Qt::Key_Tab);
    // Focus rests on the current row; the table around it has the keyboard.
    auto *table = visibleNamed(window->contentItem(), "recordTable");
    auto *focused = window->activeFocusItem();
    if (!table || !table->hasActiveFocus()) qFatal("Tab did not focus the models: %s", focused ? focused->metaObject()->className() : "no focus");
    // Arrows move the selection and the opening key takes the selected row.
    auto selected = [&] { return table->parentItem()->property("selected").toString(); };
    const auto first = view->property("shownModels").value<QJSValue>().property(0).property("id").toString();
    key(Qt::Key_Home);
    if (first.isEmpty() || selected() != first) qFatal("The first model is not selected");
    key(Qt::Key_Down);
    const auto id = selected();
    if (id.isEmpty() || id == first) qFatal("Down did not select the next model");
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
#ifdef STUDIO_KEYS_PLUGIN
// Installed Windows binaries can load this test-only plugin through Qt's
// generic plugin path. Never put it in the application distribution.
#include <QGenericPlugin>
class CatalogKeys final : public QGenericPlugin {
    Q_OBJECT
    Q_PLUGIN_METADATA(IID QGenericPluginFactoryInterface_iid FILE "catalog_keys.json")
public:
    QObject *create(const QString &, const QString &) override {
        start();
        return new QObject;
    }
};
#include "catalog_keys_test.moc"
#else
Q_COREAPP_STARTUP_FUNCTION(start)
#endif
