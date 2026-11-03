import QtQuick
import qs.Common

// A state, the way Rackbar shows it everywhere: filled when running, hollow
// when off, breathing while it changes, red when something is wrong.
Rectangle {
    id: root

    property string tone: "off"
    property real size: 10
    readonly property color toneColor: RackbarService.toneColor(tone)

    width: size
    height: size
    radius: size / 2
    color: tone === "off" ? "transparent" : toneColor
    border.width: tone === "off" ? Math.max(1.5, size / 6) : 0
    border.color: toneColor

    SequentialAnimation on opacity {
        running: root.tone === "busy" && root.visible
        loops: Animation.Infinite
        alwaysRunToEnd: true
        NumberAnimation {
            to: 0.35
            duration: 700
            easing.type: Easing.InOutSine
        }
        NumberAnimation {
            to: 1
            duration: 700
            easing.type: Easing.InOutSine
        }
    }
}
