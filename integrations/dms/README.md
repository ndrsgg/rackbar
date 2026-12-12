# Rackbar for Dux Shell (DMS 2.0)

The bar widget for the Rackbar engine: every server in every project, its
state, the addresses to copy, a page with everything the provider knows, and
the ssh sync — read-only by design.

The plugin shows what the `rackbar` daemon writes to
`$XDG_RUNTIME_DIR/rackbar/state.json` and asks no provider itself. Tokens are
handed to `rackbar account add` on stdin and live in the keyring; the plugin
neither stores nor sees them afterwards.

## Install

The `rackbar` package installs the widget into
`/etc/xdg/quickshell/dms-plugins/rackbar`; the main README says how to get
it. Start the daemon, then enable **Rackbar** under Settings → Plugins:

```bash
systemctl --user enable --now rackbar
```

For development, link this folder; a plugin in `~/.config/dms/plugins` wins
over the installed one. Reload after a change:

```bash
ln -sfn "$PWD" ~/.config/dms/plugins/rackbar
dms ipc call plugin-scan scan
dms ipc call plugins enable rackbar
dms ipc call plugins reload rackbar
```

`plugins reload` reloads the widget and its components, not the
`RackbarService` singleton: after a change to `services/`, run `dms restart`.

Then add **Rackbar** to a bar in Settings → Bar.

## Use

- A click on a server copies its IPv4 (or its ssh alias, see the settings);
  the chevron or a right click opens its page.
- Type to filter by name, address, plan, place or `label=value`; Enter copies
  the first match.
- `dms ipc call rackbar popout`, `… refresh`, `… status`.

Projects, tokens, the ssh sync and the interval are the engine's settings and
are changed through `rackbar`; the widget's own options are kept by DMS.
