import QtQuick
import qs.Common
import qs.DCommon.Widgets

// Everything the provider knows about one server, on one page. The common
// part is laid out by hand; what only one provider knows comes as `details`
// and is shown as it arrives, so a new provider needs nothing here.
Column {
    id: root

    required property var server
    required property var project
    signal back

    readonly property string sshAlias: RackbarService.alias(project, server)
    readonly property var groups: {
        const order = [];
        const byGroup = {};
        for (const detail of server.details || []) {
            if (!byGroup[detail.group]) {
                byGroup[detail.group] = [];
                order.push(detail.group);
            }
            byGroup[detail.group].push(detail);
        }
        return order.map(name => ({
                    name: name,
                    items: byGroup[name]
                }));
    }

    width: parent?.width ?? 0
    spacing: Theme.spacingS

    // MARK: Title

    Item {
        width: parent.width
        height: 44

        DActionButton {
            id: backButton
            anchors.left: parent.left
            anchors.verticalCenter: parent.verticalCenter
            iconName: "arrow_back"
            buttonSize: 32
            tooltipText: I18n.trFor("rackbar", "Back")
            onClicked: root.back()
        }

        ToneDot {
            id: dot
            anchors.left: backButton.right
            anchors.leftMargin: Theme.spacingS
            anchors.verticalCenter: parent.verticalCenter
            tone: root.server.tone
        }

        Column {
            anchors.left: dot.right
            anchors.leftMargin: Theme.spacingS
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter

            StyledText {
                width: parent.width
                elide: Text.ElideRight
                text: root.server.name
                font.pixelSize: Theme.fontSizeLarge
                font.weight: Font.Medium
                color: Theme.surfaceText
            }

            StyledText {
                width: parent.width
                elide: Text.ElideRight
                text: [root.project.label, root.server.status].join("  ·  ")
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.surfaceVariantText
            }
        }
    }

    // MARK: Connect

    StyledRect {
        width: parent.width
        height: connect.implicitHeight + Theme.spacingS * 2
        radius: Theme.cornerRadius
        color: Theme.cardSurface

        Column {
            id: connect
            x: Theme.spacingXS
            y: Theme.spacingS
            width: parent.width - Theme.spacingXS * 2

            CopyRow {
                label: "ssh"
                value: root.server.ipv4 ? root.sshAlias : ""
                copyValue: "ssh " + root.sshAlias
            }
            CopyRow {
                label: "IPv4"
                value: root.server.ipv4 || ""
            }
            CopyRow {
                label: "IPv6"
                value: root.server.ipv6 || ""
            }
            Repeater {
                model: root.server.privateIps || []
                CopyRow {
                    required property string modelData
                    label: I18n.trFor("rackbar", "Private")
                    value: modelData
                }
            }
            CopyRow {
                label: I18n.trFor("rackbar", "Reverse DNS")
                value: root.server.reverseDns || ""
            }
        }
    }

    // MARK: Machine

    StyledRect {
        width: parent.width
        height: machine.implicitHeight + Theme.spacingM * 2
        radius: Theme.cornerRadius
        color: Theme.cardSurface

        Column {
            id: machine
            x: Theme.spacingM
            y: Theme.spacingM
            width: parent.width - Theme.spacingM * 2
            spacing: Theme.spacingXS

            Repeater {
                model: [
                    [I18n.trFor("rackbar", "Plan"), [root.server.plan, root.server.cores ? root.server.cores + " vCPU" : "", root.server.memoryGb ? root.server.memoryGb + " GB RAM" : "", root.server.diskGb ? root.server.diskGb + " GB disk" : ""].filter(s => s).join(" · ")],
                    [I18n.trFor("rackbar", "Image"), root.server.image],
                    [I18n.trFor("rackbar", "Location"), root.server.location],
                    [I18n.trFor("rackbar", "Created"), (root.server.created || "").slice(0, 10)]
                ].filter(row => row[1])
                Row {
                    required property var modelData
                    width: machine.width
                    spacing: Theme.spacingS
                    StyledText {
                        width: 92
                        text: parent.modelData[0]
                        font.pixelSize: Theme.fontSizeSmall
                        color: Theme.surfaceVariantText
                    }
                    StyledText {
                        width: parent.width - 92 - parent.spacing
                        wrapMode: Text.WordWrap
                        text: parent.modelData[1]
                        font.pixelSize: Theme.fontSizeSmall
                        color: Theme.surfaceText
                    }
                }
            }

            Repeater {
                model: root.server.volumes || []
                Row {
                    required property var modelData
                    width: machine.width
                    spacing: Theme.spacingS
                    StyledText {
                        width: 92
                        text: I18n.trFor("rackbar", "Volume")
                        font.pixelSize: Theme.fontSizeSmall
                        color: Theme.surfaceVariantText
                    }
                    StyledText {
                        width: parent.width - 92 - parent.spacing
                        elide: Text.ElideRight
                        text: [parent.modelData.name, parent.modelData.sizeGb + " GB", parent.modelData.device].filter(s => s).join(" · ")
                        font.pixelSize: Theme.fontSizeSmall
                        color: Theme.surfaceText
                    }
                }
            }

            Flow {
                visible: Object.keys(root.server.labels || {}).length > 0
                width: machine.width
                spacing: Theme.spacingXS
                topPadding: Theme.spacingXS
                Repeater {
                    model: Object.keys(root.server.labels || {})
                    DBadge {
                        required property string modelData
                        text: modelData + "=" + root.server.labels[modelData]
                    }
                }
            }
        }
    }

    // MARK: What only this provider knows

    Repeater {
        model: root.groups

        StyledRect {
            id: group
            required property var modelData
            width: root.width
            height: groupColumn.implicitHeight + Theme.spacingM * 2
            radius: Theme.cornerRadius
            color: Theme.cardSurface

            Column {
                id: groupColumn
                x: Theme.spacingM
                y: Theme.spacingM
                width: parent.width - Theme.spacingM * 2
                spacing: Theme.spacingXS

                StyledText {
                    text: group.modelData.name
                    font.pixelSize: Theme.fontSizeSmall
                    font.weight: Font.Medium
                    color: Theme.surfaceVariantText
                }

                Repeater {
                    model: group.modelData.items
                    Item {
                        id: detail
                        required property var modelData
                        readonly property var value: modelData.value
                        width: groupColumn.width
                        height: value.kind === "meter" ? 34 : 20

                        StyledText {
                            id: detailLabel
                            width: 140
                            text: detail.modelData.label
                            font.pixelSize: Theme.fontSizeSmall
                            color: Theme.surfaceText
                        }

                        StyledText {
                            anchors.right: parent.right
                            visible: detail.value.kind !== "flag"
                            text: {
                                switch (detail.value.kind) {
                                case "text":
                                    return detail.value.text;
                                case "bytes":
                                    return RackbarService.bytes(detail.value.bytes);
                                case "meter":
                                    return RackbarService.bytes(detail.value.used) + " / " + RackbarService.bytes(detail.value.total);
                                }
                                return "";
                            }
                            font.pixelSize: Theme.fontSizeSmall
                            color: Theme.surfaceVariantText
                        }

                        DIcon {
                            anchors.right: parent.right
                            visible: detail.value.kind === "flag"
                            name: detail.value.on ? "check_circle" : "remove"
                            size: Theme.iconSizeSmall
                            color: detail.value.on ? Theme.primary : Theme.surfaceVariantText
                        }

                        Rectangle {
                            visible: detail.value.kind === "meter"
                            anchors.bottom: parent.bottom
                            anchors.bottomMargin: 4
                            width: parent.width
                            height: 4
                            radius: 2
                            color: Theme.withAlpha(Theme.surfaceText, 0.12)
                            Rectangle {
                                readonly property real share: detail.value.total > 0 ? Math.min(1, detail.value.used / detail.value.total) : 0
                                width: parent.width * share
                                height: parent.height
                                radius: parent.radius
                                color: share >= 0.9 ? Theme.error : share >= 0.75 ? Theme.warning : Theme.primary
                            }
                        }
                    }
                }
            }
        }
    }
}
