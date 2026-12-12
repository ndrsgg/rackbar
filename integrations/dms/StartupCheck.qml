import QtQuick
import qs.Common
import qs.Services

// The plugin is the face of the `rackbar` engine; without it there is
// nothing to show. Checked before the plugin loads.
QtObject {
    function check(done) {
        const command = (PluginService.loadPluginData("rackbar", "command", "") || "").trim() || "rackbar";
        Proc.runCommand("rackbar.startupCheck", ["sh", "-c", "command -v \"$1\" >/dev/null && \"$1\" --version", "sh", command], (stdout, exitCode) => {
            if (exitCode === 0) {
                done(null);
                return;
            }
            done({
                "title": I18n.trFor("rackbar", "Rackbar needs the rackbar command"),
                "details": I18n.trFor("rackbar", "The plugin shows what the Rackbar daemon sees, and %1 is not installed or not on PATH.\n\nInstall it from https://github.com/wirecurl/rackbar (packaging/arch: makepkg -si), then enable the plugin again.").arg(command)
            });
        }, 0, 5000);
    }
}
