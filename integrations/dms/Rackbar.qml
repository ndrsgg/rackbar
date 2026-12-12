import QtQuick
import Quickshell
import Quickshell.Io
import qs.Common
import qs.Services
import qs.DCommon.Widgets
import qs.Modules.Plugins
import "./components"

// Every server at every provider, one click away in the bar. Read-only by
// design: it lists, it copies, it never powers anything on or off. The data
// comes from the Rackbar daemon through RackbarService.
PluginComponent {
    id: root

    layerNamespacePlugin: "rackbar"

    readonly property string clickCopies: pluginData.clickCopies || "ipv4"
    readonly property bool showCount: pluginData.showCount === true
    readonly property bool showStorage: pluginData.showStorage !== false

    Binding {
        target: RackbarService
        property: "command"
        value: (root.pluginData.command || "").trim() || "rackbar"
    }

    Binding {
        target: RackbarService
        property: "profile"
        value: (root.pluginData.profile || "").trim()
    }

    // One IPC target for however many bars show the widget; the service
    // owns it and opens the popout of the first instance.
    Component.onCompleted: RackbarService.registerWidget(root)
    Component.onDestruction: RackbarService.unregisterWidget(root)

    // MARK: Bar

    horizontalBarPill: Component {
        Row {
            spacing: Theme.spacingXS

            RackGlyph {
                anchors.verticalCenter: parent.verticalCenter
                size: root.iconSize
                problem: RackbarService.problem
            }

            StyledText {
                anchors.verticalCenter: parent.verticalCenter
                visible: root.showCount && RackbarService.running
                text: RackbarService.serverCount
                font.pixelSize: root.textSize
                color: Theme.widgetTextColor
            }
        }
    }

    verticalBarPill: Component {
        Column {
            spacing: Theme.spacingXS

            RackGlyph {
                anchors.horizontalCenter: parent.horizontalCenter
                size: root.iconSize
                problem: RackbarService.problem
            }

            StyledText {
                anchors.horizontalCenter: parent.horizontalCenter
                visible: root.showCount && RackbarService.running
                text: RackbarService.serverCount
                font.pixelSize: root.textSize
                color: Theme.widgetTextColor
            }
        }
    }

    // MARK: Popout

    popoutWidth: 440

    popoutContent: Component {
        PopoutComponent {
            id: popout

            // The server whose page is open, with its project; null for the list.
            property var selected: null
            property string query: ""

            readonly property real maxListHeight: Math.min(560, (root.parentScreen?.height ?? 1000) * 0.6)
            readonly property var visibleProjects: RackbarService.projects.map(project => ({
                        project: project,
                        servers: project.servers.filter(s => RackbarService.serverMatches(s, popout.query)),
                        storage: root.showStorage ? project.storage.filter(s => RackbarService.storageMatches(s, popout.query)) : []
                    })).filter(group => !popout.query || group.servers.length > 0 || group.storage.length > 0)

            headerText: popout.selected ? "" : "Rackbar"
            detailsText: popout.selected ? "" : RackbarService.summary()

            // A refresh replaces the projects; keep the open page on the same
            // server if it is still there.
            Connections {
                target: RackbarService
                function onStateChanged() {
                    if (!popout.selected)
                        return;
                    const project = RackbarService.projects.find(p => p.label === popout.selected.project.label);
                    const server = project?.servers.find(s => s.id === popout.selected.server.id && s.provider === popout.selected.server.provider);
                    popout.selected = server ? {
                        server: server,
                        project: project
                    } : null;
                }
            }

            headerActions: Component {
                Row {
                    spacing: Theme.spacingXS

                    DRefreshButton {
                        busy: RackbarService.refreshing
                        buttonSize: 28
                        tooltipText: I18n.trFor("rackbar", "Refresh now")
                        onClicked: RackbarService.refresh()
                    }

                    DActionButton {
                        iconName: "settings"
                        buttonSize: 28
                        tooltipText: I18n.trFor("rackbar", "Settings")
                        onClicked: {
                            root.closePopout();
                            PopoutService.openSettingsWithTab("plugins");
                        }
                    }
                }
            }

            Column {
                width: parent.width
                spacing: Theme.spacingS

                // MARK: What needs attention

                Notice {
                    visible: !popout.selected && RackbarService.stateError.length > 0
                    isError: true
                    iconName: "sync_problem"
                    text: RackbarService.stateError
                }

                Notice {
                    visible: !popout.selected && !RackbarService.running && !RackbarService.stateError
                    iconName: "power_settings_new"
                    text: I18n.trFor("rackbar", "The Rackbar daemon keeps this list. It is not running.")
                    detail: RackbarService.profile ? "RACKBAR_PROFILE=" + RackbarService.profile + " rackbar daemon" : "systemctl --user enable --now rackbar"
                    actionText: RackbarService.profile ? "" : I18n.trFor("rackbar", "Start")
                    onAction: RackbarService.startDaemon()
                }

                Notice {
                    visible: !popout.selected && RackbarService.daemonOutdated && !RackbarService.profile
                    iconName: "update"
                    text: I18n.trFor("rackbar", "The daemon still runs the build from before the update.")
                    detail: (RackbarService.state?.engine ?? "") + " → " + RackbarService.installedEngine
                    actionText: I18n.trFor("rackbar", "Restart")
                    onAction: RackbarService.restartDaemon()
                }

                Notice {
                    visible: !popout.selected && RackbarService.keyringError.length > 0
                    isError: true
                    iconName: "key_off"
                    text: I18n.trFor("rackbar", "There is no keyring to keep the tokens in. Install gnome-keyring or KeePassXC with its Secret Service turned on, then log in again.")
                    detail: RackbarService.keyringError
                }

                Notice {
                    visible: !popout.selected && RackbarService.sshState === "failed"
                    isError: true
                    iconName: "terminal"
                    text: I18n.trFor("rackbar", "The ssh config could not be written")
                    detail: RackbarService.ssh?.status?.message ?? ""
                }

                Notice {
                    visible: !popout.selected && RackbarService.sshNeedsInclude
                    iconName: "terminal"
                    text: I18n.trFor("rackbar", "Rackbar writes your hosts, but ssh does not read them yet.")
                    detail: "ssh " + (RackbarService.projects[0]?.namespace ?? "label") + "/<Tab>"
                    actionText: I18n.trFor("rackbar", "Set up")
                    onAction: RackbarService.sshInstall()
                }

                Notice {
                    visible: !popout.selected && RackbarService.running && RackbarService.projects.length === 0 && !RackbarService.keyringError
                    iconName: "add_circle"
                    text: I18n.trFor("rackbar", "Add a read-only API token for each project in the plugin settings.")
                    actionText: I18n.trFor("rackbar", "Settings")
                    onAction: {
                        root.closePopout();
                        PopoutService.openSettingsWithTab("plugins");
                    }
                }

                // MARK: The list

                DTextField {
                    id: search
                    visible: !popout.selected && RackbarService.serverCount > 0
                    width: parent.width
                    leftIconName: "search"
                    showClearButton: true
                    placeholderText: I18n.trFor("rackbar", "Search servers, addresses, labels")
                    onTextEdited: popout.query = text
                    onTextChanged: popout.query = text
                    // Enter copies the first match: type "db", press Enter, paste.
                    onAccepted: {
                        const first = popout.visibleProjects.find(g => g.servers.length > 0);
                        const server = first?.servers[0];
                        if (server) {
                            RackbarService.copy(root.clickCopies === "alias" && server.ipv4 ? RackbarService.alias(first.project, server) : (server.ipv4 || server.privateIps?.[0] || ""));
                            root.closePopout();
                        }
                    }
                    Component.onCompleted: Qt.callLater(() => search.forceActiveFocus())
                }

                DFlickable {
                    id: list
                    visible: !popout.selected && popout.visibleProjects.length > 0
                    width: parent.width
                    height: Math.min(listColumn.implicitHeight, popout.maxListHeight)
                    contentHeight: listColumn.implicitHeight
                    clip: true

                    Column {
                        id: listColumn
                        width: list.width
                        spacing: Theme.spacingS

                        Repeater {
                            model: popout.visibleProjects

                            Column {
                                id: group
                                required property var modelData
                                readonly property var project: modelData.project
                                width: listColumn.width
                                spacing: 0

                                Item {
                                    width: parent.width
                                    height: 28

                                    StyledText {
                                        anchors.left: parent.left
                                        anchors.leftMargin: Theme.spacingM
                                        anchors.verticalCenter: parent.verticalCenter
                                        text: group.project.label
                                        font.pixelSize: Theme.fontSizeSmall
                                        font.weight: Font.Medium
                                        color: Theme.surfaceVariantText
                                    }

                                    StyledText {
                                        anchors.right: parent.right
                                        anchors.rightMargin: Theme.spacingM
                                        anchors.verticalCenter: parent.verticalCenter
                                        text: group.project.servers.length
                                        font.pixelSize: Theme.fontSizeSmall
                                        color: Theme.surfaceVariantText
                                    }
                                }

                                StyledText {
                                    visible: !!group.project.error
                                    width: parent.width - Theme.spacingM * 2
                                    x: Theme.spacingM
                                    bottomPadding: Theme.spacingXS
                                    wrapMode: Text.WordWrap
                                    text: (group.project.error || "") + (group.project.isStale ? " — " + I18n.trFor("rackbar", "showing the last list") : "")
                                    font.pixelSize: Theme.fontSizeSmall
                                    color: Theme.error
                                }

                                Repeater {
                                    model: group.modelData.servers
                                    ServerRow {
                                        required property var modelData
                                        server: modelData
                                        project: group.project
                                        clickCopies: root.clickCopies
                                        onOpenDetail: popout.selected = {
                                            server: modelData,
                                            project: group.project
                                        }
                                    }
                                }

                                Repeater {
                                    model: group.modelData.storage
                                    StorageRow {
                                        required property var modelData
                                        item: modelData
                                    }
                                }

                                StyledText {
                                    visible: root.showStorage && !!group.project.storageError
                                    width: parent.width - Theme.spacingM * 2
                                    x: Theme.spacingM
                                    wrapMode: Text.WordWrap
                                    text: I18n.trFor("rackbar", "Storage: %1").arg(group.project.storageError || "")
                                    font.pixelSize: Theme.fontSizeSmall
                                    color: Theme.surfaceVariantText
                                }
                            }
                        }
                    }
                }

                StyledText {
                    visible: !popout.selected && popout.query.length > 0 && popout.visibleProjects.length === 0
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    topPadding: Theme.spacingL
                    bottomPadding: Theme.spacingL
                    text: I18n.trFor("rackbar", "Nothing matches “%1”").arg(popout.query)
                    font.pixelSize: Theme.fontSizeSmall
                    color: Theme.surfaceVariantText
                }

                // MARK: One server

                DFlickable {
                    id: detailFlick
                    visible: !!popout.selected
                    width: parent.width
                    height: Math.min(detailLoader.implicitHeight, popout.maxListHeight + 120)
                    contentHeight: detailLoader.implicitHeight
                    clip: true

                    Loader {
                        id: detailLoader
                        width: detailFlick.width
                        active: !!popout.selected
                        sourceComponent: ServerDetail {
                            width: detailLoader.width
                            server: popout.selected.server
                            project: popout.selected.project
                            onBack: popout.selected = null
                        }
                    }
                }
            }
        }
    }
}
