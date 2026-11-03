import QtQuick
import qs.Common
import qs.DCommon.Widgets

// A value worth pasting somewhere: click anywhere on it to copy.
Item {
    id: root

    property string label: ""
    property string value: ""
    property string copyValue: value

    width: parent?.width ?? 0
    height: visible ? 40 : 0
    visible: value.length > 0

    Rectangle {
        anchors.fill: parent
        radius: Theme.cornerRadius
        color: area.containsMouse ? Theme.surfaceHover : "transparent"
    }

    StyledText {
        id: labelText
        anchors.left: parent.left
        anchors.leftMargin: Theme.spacingS
        anchors.verticalCenter: parent.verticalCenter
        width: 92
        elide: Text.ElideRight
        text: root.label
        font.pixelSize: Theme.fontSizeSmall
        color: Theme.surfaceVariantText
    }

    StyledText {
        anchors.left: labelText.right
        anchors.leftMargin: Theme.spacingS
        anchors.right: copyIcon.left
        anchors.rightMargin: Theme.spacingS
        anchors.verticalCenter: parent.verticalCenter
        elide: Text.ElideMiddle
        text: root.value
        isMonospace: true
        font.pixelSize: Theme.fontSizeSmall
        color: Theme.surfaceText
    }

    DIcon {
        id: copyIcon
        anchors.right: parent.right
        anchors.rightMargin: Theme.spacingS
        anchors.verticalCenter: parent.verticalCenter
        name: "content_copy"
        size: Theme.iconSizeSmall
        color: area.containsMouse ? Theme.primary : Theme.surfaceVariantText
    }

    MouseArea {
        id: area
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: RackbarService.copy(root.copyValue)
    }
}
