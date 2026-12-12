import QtQuick
import qs.Common
import qs.DCommon.Widgets

// One server: its state, name and the address you came for. A click copies
// what the settings say (the IPv4 by default); the chevron or a right click
// opens everything the provider knows about it.
Item {
    id: root

    required property var server
    required property var project
    property string clickCopies: "ipv4"

    signal openDetail

    readonly property string address: server.ipv4 || (server.privateIps?.[0] ?? "")
    readonly property string sshAlias: RackbarService.alias(project, server)
    readonly property string primaryCopy: clickCopies === "alias" && server.ipv4 ? sshAlias : address

    width: parent?.width ?? 0
    height: 48

    Rectangle {
        anchors.fill: parent
        radius: Theme.cornerRadius
        color: area.containsMouse || detailButton.hovered ? Theme.surfaceHover : "transparent"
    }

    ToneDot {
        id: dot
        anchors.left: parent.left
        anchors.leftMargin: Theme.spacingM
        anchors.verticalCenter: parent.verticalCenter
        tone: root.server.tone
    }

    Column {
        anchors.left: dot.right
        anchors.leftMargin: Theme.spacingM
        anchors.right: copyIcon.left
        anchors.rightMargin: Theme.spacingS
        anchors.verticalCenter: parent.verticalCenter
        spacing: 1

        StyledText {
            width: parent.width
            elide: Text.ElideRight
            text: root.server.name
            font.pixelSize: Theme.fontSizeMedium
            font.weight: Font.Medium
            color: Theme.surfaceText
        }

        StyledText {
            width: parent.width
            elide: Text.ElideRight
            text: [root.address || I18n.trFor("rackbar", "no address"), root.server.plan, root.server.location].filter(s => s).join("  ·  ")
            font.pixelSize: Theme.fontSizeSmall
            color: Theme.surfaceVariantText
        }
    }

    DIcon {
        id: copyIcon
        anchors.right: detailButton.left
        anchors.rightMargin: Theme.spacingXS
        anchors.verticalCenter: parent.verticalCenter
        visible: root.primaryCopy.length > 0
        name: "content_copy"
        size: Theme.iconSizeSmall
        color: area.containsMouse ? Theme.primary : Theme.surfaceVariantText
    }

    MouseArea {
        id: area
        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        cursorShape: Qt.PointingHandCursor
        onClicked: mouse => {
            if (mouse.button === Qt.RightButton || !root.primaryCopy)
                root.openDetail();
            else
                RackbarService.copy(root.primaryCopy);
        }
    }

    // Above the row's MouseArea, so its click opens the page and does not
    // also copy.
    DActionButton {
        id: detailButton
        anchors.right: parent.right
        anchors.rightMargin: Theme.spacingXS
        anchors.verticalCenter: parent.verticalCenter
        iconName: "chevron_right"
        buttonSize: 32
        tooltipText: I18n.trFor("rackbar", "Details")
        onClicked: root.openDetail()
    }
}
