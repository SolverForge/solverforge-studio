pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ai.solverforge.studio

// A run's result: how it ended, how the search got there and the plan it
// left. A point on the search history draws the plan saved at that moment.
ColumnLayout {
    id: result
    required property AppController app
    property var run: null
    property bool active: false
    property var searchKeys: []
    /// Another run writes its reply here only if it is still the one shown.
    property int serial: 0
    property string pending: ""
    property string drawn: ""
    property string subject: ""
    property var drawing: null
    property var roads: null
    property int replayed: -1
    signal networkSettings()
    signal manageMaps()

    spacing: Theme.space(2)

    readonly property string plan: active && run?.plan_digest ? run.id + ":" + run.plan_digest : ""
    onPlanChanged: {
        // A new best plan never pulls the view away from a moment being read.
        if (!plan) { drawn = ""; drawing = null; roads = null; replayed = -1; pending = ""; return }
        if (replayed >= 0 && subject === run.id) return
        replayed = -1
        draw({})
    }
    function draw(extra: var) {
        roads = null
        ask("view", Object.assign({run: run.id, local_only: true}, extra))
    }
    function latest() { replayed = -1; if (run?.plan_digest) draw({}) }
    function replay(point: var) {
        const saved = (run?.points ?? []).filter(p => p.saved)
        if (point.elapsed_ms === saved[saved.length - 1]?.elapsed_ms) { latest(); return }
        replayed = point.elapsed_ms
        draw({snapshot_ms: point.elapsed_ms})
    }
    /// Select the first of these assignments that the drawing holds.
    function locate(ids: var) { ids.some(id => sheet.revealAssignment(id)) }
    function ask(kind: string, args: var) {
        pending = "result:" + kind + ":" + (++serial)
        app.workbench(pending, "workbench." + kind, JSON.stringify(args))
    }
    Connections {
        target: result.app
        function onWorkbenchReply(tag: string, text: string) {
            if (!result.pending || tag !== result.pending) return
            result.pending = ""
            const reply = JSON.parse(text)
            if (reply.ok !== true) {
                result.drawing = null
                if (reply.code === "roads_required") result.ask("roads", {dataset: result.run.dataset})
                return
            }
            if (reply.roads) { result.roads = reply.roads; return }
            result.roads = null
            // An identical plan keeps its day, zoom and selection.
            if (reply.revision === result.drawing?.revision && result.subject === result.run?.id) return
            result.subject = result.run?.id ?? ""
            result.drawing = reply
        }
    }

    RoadNotice {
        Layout.fillWidth: true
        Layout.maximumWidth: 640
        roads: result.roads
        drawable: true
        onDraw: result.ask("view", Object.assign({run: result.run.id}, result.replayed >= 0 ? {snapshot_ms: result.replayed} : {}))
        onNetworkSettings: result.networkSettings()
    }
    SearchTrace {
        Layout.fillWidth: true
        visible: points.length > 0
        points: result.run?.points ?? []
        monoFamily: result.app.monoFamily
        firstFeasibleMs: result.run?.telemetry?.first_feasible_ms ?? -1
        elapsedMs: result.run?.telemetry?.elapsed_ms ?? 0
        selectedMs: result.replayed
        interactive: !!result.run?.plan_digest
        onInspect: point => result.replay(point)
    }
    PlanDrawing {
        id: sheet
        Layout.fillWidth: true
        Layout.fillHeight: true
        visible: !!result.drawing?.view
        subject: result.subject
        planData: result.drawing?.view ?? ({})
        searchKeys: result.searchKeys
        app: result.app
        canRank: false
        onManageMaps: result.manageMaps()
    }
    Item { Layout.fillHeight: true; visible: !result.drawing?.view }
}
