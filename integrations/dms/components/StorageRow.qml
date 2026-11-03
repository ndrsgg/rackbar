import QtQuick
import qs.Common
import qs.DCommon.Widgets

// Storage reached over the network, a Hetzner Storage Box: how full it is is
// the one thing a server cannot tell you about itself. A click copies
// user@host for sftp, rsync or borg.
Item {
    id: root

    required property var item
    readonly property real fill: RackbarService.storageFill(item)
    readonly property string target: item.username && item.host ? item.username + "@" + item.host : ""

    width: parent?.width ?? 0
    height: 52

    Rectangle {
        anchors.fill: parent
        radius: Theme.cornerRadius
        color: area.containsMouse ? Theme.surfaceHover : "transparent"
    }

    DIcon {
        id: icon
        anchors.left: parent.left
        anchors.leftMargin: Theme.spacingM - 3
        anchors.verticalCenter: parent.verticalCenter
        name: "database"
        size: Theme.iconSizeSmall
        color: RackbarService.toneColor(root.item.tone)
    }

    Column {
        anchors.left: icon.right
        anchors.leftMargin: Theme.spacingM - 3
        anchors.right: copyIcon.left
        anchors.rightMargin: Theme.spacingM
        anchors.verticalCenter: parent.verticalCenter
        spacing: 3

        Row {
            width: parent.width
            spacing: Theme.spacingS

            StyledText {
                width: parent.width - percent.width - parent.spacing
                elide: Text.ElideRight
                text: root.item.name
                font.pixelSize: Theme.fontSizeMedium
                font.weight: Font.Medium
                color: Theme.surfaceText
            }

            StyledText {
                id: percent
                text: Math.round(root.fill * 100) + " %"
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.surfaceVariantText
            }
        }

        Rectangle {
            width: parent.width
            height: 4
            radius: 2
            color: Theme.withAlpha(Theme.surfaceText, 0.12)

            Rectangle {
                width: parent.width * root.fill
                height: parent.height
                radius: parent.radius
                color: RackbarService.toneColor(root.item.tone)
            }
        }

        StyledText {
            width: parent.width
            elide: Text.ElideMiddle
            text: [root.target, RackbarService.bytes(root.item.usedBytes) + " / " + RackbarService.bytes(root.item.quotaBytes)].filter(s => s).join("  ·  ")
            font.pixelSize: Theme.fontSizeSmall
            color: Theme.surfaceVariantText
        }
    }

    DIcon {
        id: copyIcon
        anchors.right: parent.right
        anchors.rightMargin: Theme.spacingM
        anchors.verticalCenter: parent.verticalCenter
        visible: root.target.length > 0
        name: "content_copy"
        size: Theme.iconSizeSmall
        color: area.containsMouse ? Theme.primary : Theme.surfaceVariantText
    }

    MouseArea {
        id: area
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: root.target ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: RackbarService.copy(root.target)
    }
}
