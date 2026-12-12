# Rackbar

Every server in every Hetzner Cloud project, one click away in your bar — the
Dux Shell bar on Linux, the menu bar on macOS — with the addresses you keep
pasting into a terminal, the state of each machine, and an ssh config that
writes itself, so `ssh acme/web-1` and `ssh acme/<Tab>` just work. Read-only
by design: it lists, it copies, it never powers anything on or off.

It grew out of [omarchy-hcloud](https://github.com/ndrsgg/omarchy-hcloud), the
same idea for the Omarchy bar. More providers than Hetzner, and more desktops,
are planned: [docs/concept.md](docs/concept.md).

> **Status: early.** On Linux, version 0.1.0: the `rackbar` command, its daemon
> and the Dux Shell widget, packaged for Arch. The macOS app is a first cut on
> its own Swift core and moves onto the Rust engine next. Not affiliated with
> Hetzner Online GmbH.

## What it does

- **All projects, one list.** One read-only token per Hetzner project,
  grouped under labels you choose. Several projects under one label share one
  heading and one ssh namespace.
- **Copy, don't retype.** Click a row for its IPv4; the menu has the name,
  IPv6, private IP and the ssh alias. Storage Boxes too, with how full they are.
- **ssh that just works.** Every server with a public IPv4 becomes
  `Host <label>/<server>` — in ssh, scp, rsync, mosh and your shell's tab
  completion.
- **State at a glance.** Filled dot running, hollow off, pulsing while it
  changes, red when something is wrong.

## Install

### Arch Linux

From Rackbar's signed pacman repository. The key is
`Rackbar packages <support@wirecurl.com>`, fingerprint
`4F48 FB28 3E3E 352B 5995  ECF8 4F33 1833 783A 2197`:

```bash
curl -fsSLo /tmp/rackbar.asc https://raw.githubusercontent.com/wirecurl/rackbar/main/packaging/arch/rackbar.asc
sudo pacman-key --add /tmp/rackbar.asc
sudo pacman-key --lsign-key 4F48FB283E3E352B5995ECF84F331833783A2197
printf '\n[rackbar]\nServer = https://github.com/wirecurl/rackbar/releases/download/repo\n' | sudo tee -a /etc/pacman.conf
sudo pacman -Syu rackbar
```

Updates then come with `pacman -Syu`. Tokens are kept in a Secret Service,
so one has to run: gnome-keyring or KeePassXC with its Secret Service on.

```bash
systemctl --user enable --now rackbar            # the daemon: polls, keeps the state, syncs ssh
rackbar account add --label acme                 # asks for the token, no echo
rackbar ssh install                              # sync on, and the Include at the end of ~/.ssh/config
rackbar status
rackbar list                                     # list web, list --json, list --demo
```

<img src="docs/dms-widget.png" alt="The Rackbar widget in Dux Shell, with an invented fleet" width="360">

In Dux Shell, enable **Rackbar** under Settings → Plugins and add it to a bar;
the package puts the widget into `/etc/xdg/quickshell/dms-plugins/rackbar`.
The widget can do the steps above too: start the daemon, add a token, set up
ssh.

### macOS

No build to download yet; see [Development](#development) to build the app.

## The ssh config

Rackbar writes one file of its own and never touches your keys. You include
it at the **end** of your own `~/.ssh/config`, because ssh takes the first
value it finds: anything you set above wins over the generated entries.

```
Host acme/*
    User deploy
    IdentityFile ~/.ssh/work_ed25519

Host acme/db-1
    ProxyJump acme/bastion

Match all
Include rackbar/config
```

`Match all` closes whatever `Host` block came last; without it the `Include`
would only apply inside that block.

**On Linux** the file is `~/.ssh/rackbar/config`, and `rackbar ssh install`
adds the lines for you, once and at the end, with a comment above them. A
symlinked config (stow, chezmoi) is written where it points, and the first
change leaves `config.before-rackbar` beside it. `rackbar ssh uninstall` takes
out exactly those lines and turns the sync off; `rackbar ssh include` prints
them, to add them by hand instead.

**On macOS** the app runs in the App Sandbox and does not get `~/.ssh`. It
gets one folder you create and pick once, say `~/.ssh/hcloud`, and writes the
one file in there; the settings window has the two lines and a command to
paste them, with `Include hcloud/config`.

```
~/.ssh/
├── id_ed25519        ← Rackbar cannot see this
├── config            ← nor this
└── hcloud/           ← the only folder you granted
    └── config        ← written by Rackbar
```

What the sync will not do:

- **Write from an incomplete picture.** If any project failed to load — an
  expired token, a dropped network — nothing is written. Writing would delete
  that project's hosts over a passing error.
- **Write anything ssh might misread.** Names outside `[A-Za-z0-9._/-]`, an
  address that is not an IP, a user or key path with whitespace: the whole job
  is refused and Rackbar says which one. The file is read by ssh, and a stray
  newline in a server name would smuggle in a `ProxyCommand`.
- **Churn.** The file is written atomically with mode 600, and not at all when
  nothing changed.

zsh, fish and bash-completion all follow `Include`. zsh completes hosts only
with its completion system on, which the stock macOS `~/.zshrc` does not do:

```zsh
autoload -Uz compinit && compinit   # before zsh-syntax-highlighting and friends
```

## Tokens

Create one per project in the Hetzner Cloud Console under **Security → API
tokens → Generate** with **Read** permission. Rackbar tries the token before
it keeps it, and keeps it only in the platform's keyring: never in a config
file, on a command line or in what the bar reads.

- **Linux:** the Secret Service, under `application=rackbar`.
  `~/.config/rackbar/config.json` holds only the labels and the keyring keys.
  The daemon is the only process that talks to the providers, every five
  minutes by default (`rackbar config set refresh-interval`). It writes
  `$XDG_RUNTIME_DIR/rackbar/state.json` for the bar to read.
- **macOS:** the data protection Keychain, readable after first unlock and
  never synced. Opening the menu does not refetch unless the list is older
  than the refresh interval or failed.

A refresh costs three requests per token — servers, volumes, storage boxes —
made side by side. A project that fails a round keeps the list it showed last
round, marked as such.

## Development

### Linux

Requires a stable Rust toolchain (`pacman -S rustup && rustup default stable`)
and a running Secret Service.

```bash
cargo build --release
packaging/package.sh      # HEAD as the release tarball and the Arch package, in packaging/dist/
sudo pacman -U packaging/dist/rackbar-*.pkg.tar.zst
```

**Profiles.** `RACKBAR_PROFILE=dev` (or `--profile dev`) gives a build its
own config, keyring entries, state, socket and ssh folder (`rackbar-dev`), so
a development build runs beside the installed one:

```bash
RACKBAR_PROFILE=dev cargo run -- daemon --demo   # an invented fleet, no token needed
```

The Dux Shell widget for development is described in
[integrations/dms](integrations/dms/README.md).

### macOS

Requires Xcode for macOS 27 and [XcodeGen](https://github.com/yonaskolb/XcodeGen).

```bash
brew install xcodegen
cd macos
cp Config/Local.xcconfig.example Config/Local.xcconfig   # put in your team ID
xcodegen
open Rackbar.xcodeproj
```

A development team is needed even for local runs: the data protection
Keychain refuses unsigned builds.

### Tests

| What | How |
| --- | --- |
| The Rust code | `cargo test`; `RACKBAR_LIVE=1 cargo test` adds one request against the real API, no token needed |
| The Swift core | `cd macos/RackbarCore && swift test` |
| A build, without touching your data | `RACKBAR=./target/debug/rackbar packaging/smoke-test.sh` |
| The package on this machine | install it as above, then `packaging/smoke-test.sh`; `rackbar --version` names the commit |
| The package on a clean Arch | `packaging/test-in-container.sh` builds HEAD in a fresh container, signs it into a pacman repository, installs it from there, runs the smoke test |
| The published repository | `packaging/test-in-container.sh https://github.com/wirecurl/rackbar/releases/download/repo` |

CI runs the container steps on every change, signed with a key made for the
run, and keeps that repository as an artifact.

### Releases

Raise the version in `Cargo.toml`, merge, and tag the merge commit
`v<version>`. The tag builds the same way, signs with the release key (a
secret of the `release` environment, which only `v*` tags may use), installs,
runs the smoke test, and publishes the release and the repository.

## Layout

| Path | What |
| --- | --- |
| `crates/rackbar-core/` | The Rust core: the provider trait and Hetzner behind it, merging credentials into labels, the ssh config renderer and writer, the state the frontends read. |
| `crates/rackbar/` | The `rackbar` command and daemon: keyring, config, profiles, the state file and socket. |
| `integrations/dms/` | The Dux Shell (DMS) bar widget, reading the daemon's state. |
| `packaging/` | The systemd user unit, the Arch PKGBUILD, the build script, the smoke test and the container test; `ci/` signs the pacman repository and publishes releases. |
| `docs/concept.md` | Where Rackbar is going: providers, frontends, platforms. |
| `macos/RackbarCore/` | The Swift core the macOS app still uses. |
| `macos/App/` | The SwiftUI app: menu bar panel, settings window, Keychain, the sandboxed folder grant. |
| `macos/App/Rackbar.entitlements` | Everything the sandbox lets Rackbar do. |
| `macos/project.yml` | The Xcode project, generated by XcodeGen. |

## Not yet

- A page per server with live CPU, disk and network
- Keyboard navigation in the panel (`j`/`k`, `/`, `c`, `s`, …)
- A first-run window instead of the empty state
- A desktop widget (WidgetKit) and Shortcuts actions
- Homebrew cask, notarized builds

Things it deliberately does not do, and will not take patches for: power
actions on servers, and anything that puts a token anywhere but the keyring.

## License

MIT
