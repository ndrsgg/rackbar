# Concept

Rackbar shows every server you rent, from every provider, in the bar of the
desktop you use, with the addresses to copy and an ssh config that writes
itself. One engine, many providers, many frontends.

```
 providers            engine (Rust)                     frontends
 Hetzner      ─┐                                     ┌─ DMS widget
 DigitalOcean ─┤  Provider → Server/Storage model    ├─ tray (StatusNotifierItem)
 Proxmox      ─┤  → labels → ssh config              ├─ Waybar module, picker
 …            ─┘                                     ├─ KDE Plasma, GNOME Shell
                  Linux: daemon → state.json, socket └─ macOS menu bar (in-process)
```

## Principles

- **Rackbar lists, it does not act.** No power, rebuild, resize, delete or any
  other write action. A token with write permission is accepted; where a
  provider can scope a token to reading, adding an account asks for that.
- **Tokens live in the platform keyring only.** Never in a config file, on a
  command line or in the state the frontends read.
- **The user's ssh config wins.** Rackbar's hosts are included at the end, and
  nothing is written from an incomplete or unsafe picture.
- **Frontends are thin.** They read state and send commands; they never call a
  provider.

## Providers

Scope for now: providers with one token or a few fields. The big clouds (AWS,
GCP, Azure) are out until this base is solid.

| Kind | Providers | Credential |
| --- | --- | --- |
| One token | Hetzner, DigitalOcean, Vultr, Linode, UpCloud, Civo | bearer token |
| A few fields | Scaleway, IONOS Cloud, Exoscale, OVHcloud, Contabo, Proxmox VE | several secrets, signed requests or OAuth; Proxmox also an endpoint and a TLS fingerprint |

Before the second provider, `Provider::project(token: &str)` becomes a typed
credential per provider: the secret part goes into the keyring as one
structured entry, the rest (endpoint, zones, fingerprint) into the config.

What only one provider knows goes into `details`, so no frontend needs a case
per provider. A label may mix providers; `ssh acme/web-1` does not care where
the machine runs.

## Frontends

The daemon's `state.json` and socket are the public interface on Linux. They
are versioned and documented, and every Linux frontend builds on them.

| Frontend | Reach |
| --- | --- |
| DMS widget (QML) | Dux Shell / DankMaterialShell |
| Tray icon (StatusNotifierItem) | KDE, XFCE, Cinnamon, Waybar's tray, GNOME with AppIndicator |
| Waybar module and `rackbar pick` | Hyprland, Sway, Omarchy; rofi, walker, fuzzel |
| Plasma widget (QML) | KDE Plasma 6 |
| GNOME Shell extension (GJS) | GNOME |

On macOS the app embeds the engine through UniFFI instead of running a
daemon: a background process writing `~/.ssh` does not fit the App Sandbox
and its granted folder. The Swift core is removed once the app runs on it.

## Packaging

Installing must not need a Rust toolchain or a clone. A tag builds a
tarball (binary, unit, widget) and from it the `rackbar` package, signed into
Rackbar's own pacman repository on the GitHub releases, so updates come with
`pacman -Syu`. When the AUR takes new accounts again, `rackbar-bin` and
`rackbar-git` follow. The widget is listed in the DMS plugin registry, and it
says so when no Secret Service is running instead of failing on the first
token. Then Debian/Ubuntu, Fedora and Homebrew. Windows is not planned.

## Order

1. Finish the Rust core branch: README, the DMS widget in the package, merge.
2. Distribution: tagged releases, a signed pacman repository, the DMS
   registry, a keyring check in the widget; the AUR once it takes accounts.
3. Typed credentials, then DigitalOcean as the second provider.
4. Tray icon, Waybar module and `rackbar pick`.
5. macOS app on the Rust engine; remove the Swift core.
6. Proxmox VE, then further providers from the table.
