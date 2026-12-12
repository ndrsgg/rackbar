pragma Singleton
pragma ComponentBehavior: Bound

import QtQuick
import Quickshell
import Quickshell.Io
import qs.Common
import qs.Services

// Everything the bar knows about the fleet comes from the Rackbar daemon:
// it writes $XDG_RUNTIME_DIR/rackbar/state.json after every round, and this
// service watches that one file. The plugin never talks to a provider and
// never sees a token after handing it to `rackbar account add` on stdin.
// One instance however many bars and monitors show the widget.
Singleton {
    id: root

    // From the plugin's settings, bound by the widget.
    property string command: "rackbar"
    property string profile: ""

    readonly property string engineName: profile ? "rackbar-" + profile : "rackbar"
    readonly property var profileArgs: profile ? ["--profile", profile] : []
    readonly property string runtimeDir: Quickshell.env("XDG_RUNTIME_DIR") || ""
    readonly property string statePath: runtimeDir ? runtimeDir + "/" + engineName + "/state.json" : ""

    // The daemon's last state; null while no daemon runs for this profile.
    property var state: null
    // Set when the file is there but not something this plugin reads.
    property string stateError: ""

    readonly property bool running: state !== null
    readonly property var projects: state?.projects ?? []
    readonly property bool refreshing: state?.refreshing ?? false
    readonly property bool problem: !running || (state?.problem ?? false)
    readonly property bool demo: state?.demo ?? false
    // Set when the daemon could not reach a Secret Service; no token can be added then.
    readonly property string keyringError: state?.keyringError ?? ""
    readonly property var ssh: state?.ssh ?? null
    readonly property string sshState: ssh?.status?.state ?? "off"
    // Only a daemon that says so: one older than the plugin does not report
    // `included` at all, and that is not the same as "missing".
    readonly property bool sshNeedsInclude: running && sshState !== "off" && ssh?.included === false

    // The installed `rackbar`, to notice a daemon still running an older
    // build after an update.
    property string installedEngine: ""
    readonly property bool daemonOutdated: running && installedEngine.length > 0 && (state?.engine ?? "") !== installedEngine
    readonly property int serverCount: projects.reduce((n, p) => n + p.servers.length, 0)
    readonly property int failedCount: projects.filter(p => p.error).length
    readonly property bool hasAccounts: projects.length > 0 || (config?.accounts?.length ?? 0) > 0

    // `rackbar config show --json`, loaded when the settings page asks.
    property var config: null
    property bool busy: false

    // Ticks once a minute so "3 min ago" stays true without a timer per row.
    property real now: Date.now() / 1000
    Timer {
        interval: 60000
        running: root.running
        repeat: true
        onTriggered: root.now = Date.now() / 1000
    }

    FileView {
        id: stateFile
        path: root.statePath
        watchChanges: true
        printErrors: false
        // Atomic renames and a daemon that stops (and removes the file) both
        // arrive here; a missing file means "not running".
        onFileChanged: reload()
        onLoaded: root.parse(text())
        onLoadFailed: {
            root.state = null;
            root.stateError = "";
        }
    }

    function parse(text) {
        let parsed;
        try {
            parsed = JSON.parse(text);
        } catch (e) {
            // The daemon renames a complete file into place, so a parse
            // error is not a half-written one; keep what was shown.
            return;
        }
        if (parsed?.version !== 1) {
            stateError = I18n.trFor("rackbar", "The Rackbar engine is newer or older than this plugin. Update both.");
            state = null;
            return;
        }
        stateError = "";
        state = parsed;
        now = Date.now() / 1000;
    }

    // MARK: IPC

    property var _widgets: []

    function registerWidget(widget) {
        if (!_widgets.includes(widget))
            _widgets = _widgets.concat([widget]);
    }

    function unregisterWidget(widget) {
        _widgets = _widgets.filter(w => w !== widget);
    }

    IpcHandler {
        target: "rackbar"

        function popout(): string {
            const widget = root._widgets[0];
            if (!widget)
                return "NO_WIDGET: add Rackbar to a bar first";
            widget.triggerPopout();
            return "toggled";
        }

        function refresh(): string {
            root.refresh();
            return "requested";
        }

        function status(): string {
            return root.summary();
        }
    }

    // MARK: Commands

    // stderr is folded into stdout so an error reaches the toast in the
    // engine's own words; the arguments stay separate, never one string.
    function run(id, args, callback) {
        const argv = ["sh", "-c", "exec \"$@\" 2>&1", "rackbar", root.command].concat(root.profileArgs, args);
        Proc.runCommand(id, argv, (output, exitCode) => {
            if (callback)
                callback(output.trim(), exitCode);
        }, 0, 30000, root);
    }

    function lastLine(text) {
        const lines = (text || "").split("\n").filter(l => l.trim().length > 0);
        return (lines.length ? lines[lines.length - 1] : "").replace(/^rackbar: /, "");
    }

    function refresh() {
        if (!running) {
            startDaemon();
            return;
        }
        run("rackbar.refresh", ["refresh"], (output, code) => {
            if (code !== 0)
                ToastService.showError(I18n.trFor("rackbar", "Could not refresh"), lastLine(output));
        });
    }

    function checkEngine() {
        Proc.runCommand("rackbar.version", [root.command, "--version"], (output, code) => {
            root.installedEngine = code === 0 ? output.trim().replace(/^rackbar /, "") : "";
        }, 0, 5000, root);
    }

    function restartDaemon() {
        Proc.runCommand("rackbar.restart", ["systemctl", "--user", "restart", "rackbar.service"], (output, code) => {
            if (code !== 0)
                ToastService.showError(I18n.trFor("rackbar", "Could not restart the Rackbar daemon"), "systemctl --user restart rackbar");
        }, 0, 15000, root);
    }

    onCommandChanged: checkEngine()
    onRunningChanged: if (running) checkEngine()
    Component.onCompleted: checkEngine()

    function startDaemon() {
        if (profile) {
            ToastService.showInfo(I18n.trFor("rackbar", "Start the %1 daemon from a terminal").arg(profile), "RACKBAR_PROFILE=" + profile + " rackbar daemon");
            return;
        }
        Proc.runCommand("rackbar.start", ["systemctl", "--user", "enable", "--now", "rackbar.service"], (output, code) => {
            if (code !== 0)
                ToastService.showError(I18n.trFor("rackbar", "Could not start the Rackbar daemon"), "systemctl --user enable --now rackbar");
        }, 0, 15000, root);
    }

    function copy(text) {
        if (!text)
            return;
        Quickshell.execDetached(["dms", "cl", "copy", text]);
        ToastService.showInfo(I18n.trFor("rackbar", "Copied %1").arg(text));
    }

    function loadConfig() {
        run("rackbar.config", ["config", "show", "--json"], (output, code) => {
            if (code !== 0)
                return;
            try {
                root.config = JSON.parse(output);
            } catch (e) {}
        });
    }

    function setConfig(key, value, done) {
        run(null, ["config", "set", key, String(value)], (output, code) => {
            if (code !== 0)
                ToastService.showError(I18n.trFor("rackbar", "Setting not saved"), lastLine(output));
            root.loadConfig();
            if (done)
                done(code === 0);
        });
    }

    function sshInstall() {
        run(null, ["ssh", "install"], (output, code) => {
            if (code === 0)
                ToastService.showInfo(I18n.trFor("rackbar", "ssh now reads Rackbar's hosts"), I18n.trFor("rackbar", "Added to the end of ~/.ssh/config. Undo in the plugin settings."));
            else
                ToastService.showError(I18n.trFor("rackbar", "Could not edit ~/.ssh/config"), lastLine(output));
            root.loadConfig();
        });
    }

    function sshUninstall() {
        run(null, ["ssh", "uninstall"], (output, code) => {
            if (code === 0)
                ToastService.showInfo(I18n.trFor("rackbar", "Rackbar's lines are out of ~/.ssh/config"));
            else
                ToastService.showError(I18n.trFor("rackbar", "Could not edit ~/.ssh/config"), lastLine(output));
            root.loadConfig();
        });
    }

    function removeAccount(label) {
        run(null, ["account", "remove", label], (output, code) => {
            if (code === 0)
                ToastService.showInfo(I18n.trFor("rackbar", "Removed %1").arg(label));
            else
                ToastService.showError(I18n.trFor("rackbar", "Could not remove %1").arg(label), lastLine(output));
            root.loadConfig();
        });
    }

    // The token goes to the engine on stdin, never as an argument: it does
    // not show up in `ps`, in a log, or in this plugin's settings.
    property string _pendingToken: ""
    property var _addDone: null

    function addAccount(label, provider, token, done) {
        if (addProcess.running)
            return;
        _pendingToken = token;
        _addDone = done;
        addProcess.command = [root.command].concat(root.profileArgs, ["account", "add", "--label", label, "--provider", provider]);
        addProcess.running = true;
        busy = true;
    }

    Process {
        id: addProcess
        stdinEnabled: true
        stdout: StdioCollector {
            id: addOut
            waitForEnd: true
        }
        stderr: StdioCollector {
            id: addErr
            waitForEnd: true
        }
        onStarted: {
            write(root._pendingToken + "\n");
            root._pendingToken = "";
            // Closing stdin is the end of the token for the engine.
            stdinEnabled = false;
        }
        onExited: exitCode => {
            stdinEnabled = true;
            root.busy = false;
            const ok = exitCode === 0;
            const message = ok ? addOut.text.trim() : root.lastLine(addErr.text);
            if (root._addDone)
                root._addDone(ok, message);
            root._addDone = null;
            root.loadConfig();
        }
    }

    // MARK: Presentation helpers

    function toneColor(tone) {
        switch (tone) {
        case "live":
            return Theme.success;
        case "busy":
            return Theme.warning;
        case "bad":
            return Theme.error;
        default:
            return Theme.surfaceVariantText;
        }
    }

    function ago(seconds) {
        if (!seconds)
            return "";
        const delta = Math.max(0, now - seconds);
        if (delta < 60)
            return I18n.trFor("rackbar", "just now");
        if (delta < 3600)
            return I18n.trFor("rackbar", "%1 min ago").arg(Math.floor(delta / 60));
        return I18n.trFor("rackbar", "%1 h ago").arg(Math.floor(delta / 3600));
    }

    function bytes(n) {
        if (n === undefined || n === null)
            return "";
        const units = ["B", "KB", "MB", "GB", "TB", "PB"];
        let value = n;
        let unit = 0;
        while (value >= 1024 && unit < units.length - 1) {
            value /= 1024;
            unit++;
        }
        return (value >= 10 || unit === 0 ? Math.round(value) : value.toFixed(1)) + " " + units[unit];
    }

    function alias(project, server) {
        return project.namespace ? project.namespace + "/" + server.name : server.name;
    }

    // As `Server::matches` in the engine: name, state, addresses, plan,
    // place, image and labels as key=value.
    function serverMatches(server, query) {
        const needle = (query || "").trim().toLowerCase();
        if (!needle)
            return true;
        const labels = Object.keys(server.labels || {}).map(k => k + "=" + server.labels[k]);
        const haystack = [server.name, server.status, server.ipv4 || "", server.ipv6 || "", (server.privateIps || []).join(" "), server.plan, server.location, server.image].concat(labels).join(" ").toLowerCase();
        return haystack.includes(needle);
    }

    function storageMatches(item, query) {
        const needle = (query || "").trim().toLowerCase();
        if (!needle)
            return true;
        return [item.name, item.host, item.username, item.product, item.location].join(" ").toLowerCase().includes(needle);
    }

    function storageFill(item) {
        return item.quotaBytes > 0 ? Math.min(1, item.usedBytes / item.quotaBytes) : 0;
    }

    function summary() {
        if (stateError)
            return stateError;
        if (!running)
            return I18n.trFor("rackbar", "The Rackbar daemon is not running");
        if (!projects.length)
            return I18n.trFor("rackbar", "No projects yet");
        const servers = serverCount === 1 ? I18n.trFor("rackbar", "1 server") : I18n.trFor("rackbar", "%1 servers").arg(serverCount);
        const projectsText = projects.length === 1 ? I18n.trFor("rackbar", "1 project") : I18n.trFor("rackbar", "%1 projects").arg(projects.length);
        let text = I18n.trFor("rackbar", "%1 in %2", "servers in projects").arg(servers).arg(projectsText);
        if (failedCount > 0)
            text += " · " + I18n.trFor("rackbar", "%1 failed").arg(failedCount);
        if (refreshing)
            text += " · " + I18n.trFor("rackbar", "refreshing");
        else if (state.updatedAt)
            text += " · " + ago(state.updatedAt);
        if (demo)
            text += " · " + I18n.trFor("rackbar", "demo");
        return text;
    }
}
