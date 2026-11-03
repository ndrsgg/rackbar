import QtQuick
import Quickshell
import qs.Common
import qs.Services
import qs.DCommon.Widgets
import qs.Modules.Plugins
import qs.Modules.Settings.Widgets
import "./components"

// Two kinds of setting live here. Projects, tokens, the ssh sync and the
// interval belong to the Rackbar engine and are changed through the
// `rackbar` command, so the terminal and the bar always agree. How the
// widget looks and what a click copies are the plugin's own, kept by DMS.
PluginSettings {
    id: settings

    pluginId: "rackbar"

    // The widget binds these from the same settings; the page may be open
    // without the widget on any bar.
    Component.onCompleted: {
        RackbarService.command = (loadValue("command", "") || "").trim() || "rackbar";
        RackbarService.profile = (loadValue("profile", "") || "").trim();
        RackbarService.loadConfig();
    }

    readonly property var accounts: RackbarService.config?.accounts ?? []
    readonly property var engineSsh: RackbarService.config?.ssh ?? null

    function projectFor(label) {
        return RackbarService.projects.find(p => p.label === label) ?? null;
    }

    // MARK: Projects

    SettingsCard {
        title: I18n.trFor("rackbar", "Projects")
        iconName: "dns"

        StyledText {
            width: parent.width
            wrapMode: Text.WordWrap
            text: I18n.trFor("rackbar", "One read-only API token per Hetzner Cloud project. Tokens under the same label share one heading and one ssh namespace. They are kept in your keyring, never in these settings.")
            font.pixelSize: Theme.fontSizeSmall
            color: Theme.surfaceVariantText
        }

        Repeater {
            model: settings.accounts

            StyledRect {
                id: accountRow
                required property var modelData
                readonly property var project: settings.projectFor(modelData.label)
                property bool confirming: false

                width: parent.width
                height: 56
                radius: Theme.cornerRadius
                color: Theme.chipSurface

                ToneDot {
                    id: accountDot
                    anchors.left: parent.left
                    anchors.leftMargin: Theme.spacingM
                    anchors.verticalCenter: parent.verticalCenter
                    tone: !accountRow.project ? "off" : accountRow.project.error ? "bad" : "live"
                }

                Column {
                    anchors.left: accountDot.right
                    anchors.leftMargin: Theme.spacingM
                    anchors.right: removeButton.left
                    anchors.rightMargin: Theme.spacingM
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 1

                    StyledText {
                        width: parent.width
                        elide: Text.ElideRight
                        text: accountRow.modelData.label
                        font.weight: Font.Medium
                        color: Theme.surfaceText
                    }

                    StyledText {
                        width: parent.width
                        elide: Text.ElideRight
                        text: {
                            const tokens = accountRow.modelData.credentials.length;
                            const parts = [tokens === 1 ? I18n.trFor("rackbar", "1 token") : I18n.trFor("rackbar", "%1 tokens").arg(tokens)];
                            const project = accountRow.project;
                            if (project?.error)
                                parts.push(project.error);
                            else if (project)
                                parts.push(I18n.trFor("rackbar", "%1 servers").arg(project.servers.length), "ssh " + project.namespace + "/…");
                            return parts.join("  ·  ");
                        }
                        font.pixelSize: Theme.fontSizeSmall
                        color: accountRow.project?.error ? Theme.error : Theme.surfaceVariantText
                    }
                }

                // Two clicks: removing a label deletes its tokens from the
                // keyring and its hosts from the ssh config.
                DButton {
                    id: removeButton
                    anchors.right: parent.right
                    anchors.rightMargin: Theme.spacingM
                    anchors.verticalCenter: parent.verticalCenter
                    buttonHeight: 30
                    text: accountRow.confirming ? I18n.trFor("rackbar", "Remove?") : I18n.trFor("rackbar", "Remove")
                    backgroundColor: accountRow.confirming ? Theme.error : Theme.buttonBg
                    onClicked: {
                        if (!accountRow.confirming) {
                            accountRow.confirming = true;
                            confirmTimer.restart();
                            return;
                        }
                        RackbarService.removeAccount(accountRow.modelData.label);
                    }
                }

                Timer {
                    id: confirmTimer
                    interval: 4000
                    onTriggered: accountRow.confirming = false
                }
            }
        }

        // Add a token
        Column {
            width: parent.width
            spacing: Theme.spacingS
            topPadding: Theme.spacingS

            Row {
                width: parent.width
                spacing: Theme.spacingS

                DTextField {
                    id: labelField
                    width: 150
                    placeholderText: I18n.trFor("rackbar", "Label, e.g. acme")
                    onAccepted: tokenField.forceActiveFocus()
                }

                DTextField {
                    id: tokenField
                    width: parent.width - labelField.width - addButton.width - parent.spacing * 2
                    placeholderText: I18n.trFor("rackbar", "API token (read-only)")
                    echoMode: TextInput.Password
                    showPasswordToggle: true
                    onAccepted: addButton.clicked()
                }

                DButton {
                    id: addButton
                    text: I18n.trFor("rackbar", "Add")
                    busy: RackbarService.busy
                    enabled: !RackbarService.busy && labelField.text.trim().length > 0 && tokenField.text.trim().length > 0
                    onClicked: {
                        if (!enabled)
                            return;
                        addError.text = "";
                        const label = labelField.text.trim();
                        RackbarService.addAccount(label, "hetzner", tokenField.text.trim(), (ok, message) => {
                            if (ok) {
                                tokenField.text = "";
                                labelField.text = "";
                                ToastService.showInfo(I18n.trFor("rackbar", "Added %1").arg(label), message);
                            } else {
                                addError.text = message;
                            }
                        });
                    }
                }
            }

            StyledText {
                id: addError
                visible: text.length > 0
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.error
            }

            StyledText {
                width: parent.width
                wrapMode: Text.WordWrap
                text: I18n.trFor("rackbar", "Create the token in the Hetzner Cloud Console under Security → API tokens → Generate, with Read permission. Rackbar checks it before keeping it.")
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.surfaceVariantText
            }

            DButton {
                text: I18n.trFor("rackbar", "Open the Hetzner Cloud Console")
                iconName: "open_in_new"
                buttonHeight: 30
                onClicked: Qt.openUrlExternally("https://console.hetzner.cloud/projects")
            }
        }
    }

    // MARK: ssh

    SettingsCard {
        title: "ssh"
        iconName: "terminal"

        StyledText {
            width: parent.width
            wrapMode: Text.WordWrap
            text: I18n.trFor("rackbar", "Every server with a public IPv4 becomes `Host <label>/<server>`, in ssh, scp, rsync and tab completion. Rackbar writes its own file and nothing is written while a project fails to load.")
            font.pixelSize: Theme.fontSizeSmall
            color: Theme.surfaceVariantText
        }

        Notice {
            text: {
                const status = RackbarService.ssh?.status;
                switch (status?.state) {
                case "synced":
                    return I18n.trFor("rackbar", "%1 hosts in %2").arg(status.hosts).arg(RackbarService.ssh.folder + "/config");
                case "incomplete":
                    return I18n.trFor("rackbar", "Not written: %1 failed to load").arg(status.labels.join(", "));
                case "failed":
                    return status.message;
                case "waiting":
                    return I18n.trFor("rackbar", "Waiting for the first refresh");
                case "demo":
                    return I18n.trFor("rackbar", "Paused while the daemon shows the demo fleet");
                }
                return I18n.trFor("rackbar", "The ssh sync is off");
            }
            isError: RackbarService.sshState === "failed"
            iconName: RackbarService.sshState === "synced" ? "check_circle" : "info"
        }

        Row {
            width: parent.width
            spacing: Theme.spacingS

            DButton {
                visible: !(RackbarService.ssh?.included ?? false) || !(settings.engineSsh?.enabled ?? false)
                text: I18n.trFor("rackbar", "Turn on and add to ~/.ssh/config")
                iconName: "add_link"
                onClicked: RackbarService.sshInstall()
            }

            DButton {
                visible: (RackbarService.ssh?.included ?? false) && (settings.engineSsh?.enabled ?? false)
                text: I18n.trFor("rackbar", "Turn off and remove from ~/.ssh/config")
                iconName: "link_off"
                backgroundColor: Theme.surfaceVariant
                textColor: Theme.surfaceText
                onClicked: RackbarService.sshUninstall()
            }
        }

        StyledText {
            width: parent.width
            wrapMode: Text.WordWrap
            text: I18n.trFor("rackbar", "Adds three lines at the end of ~/.ssh/config, so everything you set above them keeps winning. A backup is kept beside it the first time.")
            font.pixelSize: Theme.fontSizeSmall
            color: Theme.surfaceVariantText
        }

        Row {
            width: parent.width
            spacing: Theme.spacingS

            DTextField {
                id: userField
                width: (parent.width - parent.spacing) * 0.35
                labelText: I18n.trFor("rackbar", "User")
                placeholderText: "root"
                text: settings.engineSsh?.user ?? "root"
                onEditingFinished: {
                    if (text !== (settings.engineSsh?.user ?? ""))
                        RackbarService.setConfig("ssh.user", text.trim());
                }
            }

            DTextField {
                id: keyField
                width: (parent.width - parent.spacing) * 0.65
                labelText: I18n.trFor("rackbar", "Identity file")
                placeholderText: "~/.ssh/id_ed25519"
                text: settings.engineSsh?.identityFile ?? ""
                onEditingFinished: {
                    if (text !== (settings.engineSsh?.identityFile ?? ""))
                        RackbarService.setConfig("ssh.identity-file", text.trim());
                }
            }
        }
    }

    // MARK: Refresh

    SettingsCard {
        title: I18n.trFor("rackbar", "Refresh")
        iconName: "schedule"

        DDropdown {
            readonly property var choices: [
                [60, I18n.trFor("rackbar", "Every minute")],
                [120, I18n.trFor("rackbar", "Every 2 minutes")],
                [300, I18n.trFor("rackbar", "Every 5 minutes")],
                [900, I18n.trFor("rackbar", "Every 15 minutes")],
                [3600, I18n.trFor("rackbar", "Every hour")]
            ]
            readonly property int current: RackbarService.config?.refreshInterval ?? 300
            width: parent.width
            text: I18n.trFor("rackbar", "How often the daemon asks the providers")
            description: I18n.trFor("rackbar", "Three requests per token each time. Opening the panel does not ask again.")
            options: choices.map(c => c[1])
            currentValue: (choices.find(c => c[0] === current) ?? [current, I18n.trFor("rackbar", "Every %1 s").arg(current)])[1]
            onValueChanged: label => {
                const choice = choices.find(c => c[1] === label);
                if (choice && choice[0] !== current)
                    RackbarService.setConfig("refresh-interval", choice[0]);
            }
        }
    }

    // MARK: The widget

    SettingsCard {
        title: I18n.trFor("rackbar", "Widget")
        iconName: "tune"

        SelectionSetting {
            settingKey: "clickCopies"
            label: I18n.trFor("rackbar", "A click on a server copies")
            options: [
                {
                    label: I18n.trFor("rackbar", "Its IPv4 address"),
                    value: "ipv4"
                },
                {
                    label: I18n.trFor("rackbar", "Its ssh alias"),
                    value: "alias"
                }
            ]
            defaultValue: "ipv4"
        }

        ToggleSetting {
            settingKey: "showStorage"
            label: I18n.trFor("rackbar", "Show Storage Boxes")
            defaultValue: true
        }

        ToggleSetting {
            settingKey: "showCount"
            label: I18n.trFor("rackbar", "Show the number of servers in the bar")
            defaultValue: false
        }

        StringSetting {
            settingKey: "profile"
            label: I18n.trFor("rackbar", "Profile")
            description: I18n.trFor("rackbar", "Leave empty. A development build runs under its own profile, e.g. dev.")
            placeholder: ""
            defaultValue: ""
        }

        StringSetting {
            settingKey: "command"
            label: I18n.trFor("rackbar", "rackbar command")
            description: I18n.trFor("rackbar", "The rackbar binary, if it is not on PATH.")
            placeholder: "rackbar"
            defaultValue: ""
        }
    }
}
