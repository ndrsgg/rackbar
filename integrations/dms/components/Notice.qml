import QtQuick
import qs.Common
import qs.DCommon.Widgets

// A line of something to know, with at most one thing to do about it.
StyledRect {
    id: root

    property string iconName: "info"
    property string text: ""
    property string detail: ""
    property bool isError: false
    property string actionText: ""
    signal action

    width: parent?.width ?? 0
    height: content.implicitHeight + Theme.spacingM * 2
    radius: Theme.cornerRadius
    color: root.isError ? Theme.withAlpha(Theme.error, 0.12) : Theme.chipSurface

    Row {
        id: content
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: Theme.spacingM
        anchors.rightMargin: Theme.spacingM
        spacing: Theme.spacingM

        DIcon {
            id: icon
            name: root.iconName
            size: Theme.iconSizeSmall + 2
            color: root.isError ? Theme.error : Theme.surfaceVariantText
            anchors.verticalCenter: parent.verticalCenter
        }

        Column {
            width: parent.width - icon.width - (button.visible ? button.width + Theme.spacingM : 0) - Theme.spacingM
            anchors.verticalCenter: parent.verticalCenter
            spacing: 2

            StyledText {
                width: parent.width
                text: root.text
                wrapMode: Text.WordWrap
                font.pixelSize: Theme.fontSizeSmall
                font.weight: Font.Medium
                color: root.isError ? Theme.error : Theme.surfaceText
            }

            StyledText {
                width: parent.width
                visible: root.detail.length > 0
                text: root.detail
                wrapMode: Text.WrapAnywhere
                isMonospace: true
                font.pixelSize: Theme.fontSizeSmall - 1
                color: Theme.surfaceVariantText
            }
        }

        DButton {
            id: button
            visible: root.actionText.length > 0
            text: root.actionText
            buttonHeight: 30
            anchors.verticalCenter: parent.verticalCenter
            onClicked: root.action()
        }
    }
}
