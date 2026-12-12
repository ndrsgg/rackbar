# Rackbar

Every server in every Hetzner Cloud project, one click away in the macOS menu
bar — with the addresses you keep pasting into a terminal, the state of each
machine, and an ssh config that writes itself, so `ssh acme/web-1` and
`ssh acme/<Tab>` just work. Read-only by design: it lists, it copies, it never
powers anything on or off.

The macOS sibling of [omarchy-hcloud](https://github.com/ndrsgg/omarchy-hcloud),
the same idea for the Omarchy bar.

> **Status: early.** The core (API, merging, ssh config) is tested; the app
> is a first cut. Not affiliated with Hetzner Online GmbH.

> **Linux, in progress.** The engine is being rewritten in Rust
> (`crates/`) as one core for every platform and, later, more providers than
> Hetzner; [docs/concept.md](docs/concept.md) has the plan. On Linux,
> `rackbar`, its daemon and the [Dux Shell widget](integrations/dms/) work
> today. The macOS app under `macos/` still uses the Swift core.

### Linux

On Arch Linux, from Rackbar's signed pacman repository. The key is
`Rackbar packages <support@wirecurl.com>`, fingerprint
`4F48 FB28 3E3E 352B 5995  ECF8 4F33 1833 783A 2197`:

```bash
curl -fsSLo /tmp/rackbar.asc https://raw.githubusercontent.com/wirecurl/rackbar/main/packaging/arch/rackbar.asc
sudo pacman-key --add /tmp/rackbar.asc
sudo pacman-key --lsign-key 4F48FB283E3E352B5995ECF84F331833783A2197
printf '\n[rackbar]\nServer = https://github.com/wirecurl/rackbar/releases/download/repo\n' | sudo tee -a /etc/pacman.conf
sudo pacman -Syu rackbar
```

Updates then come with `pacman -Syu`. To build the checkout instead:
`packaging/package.sh`, then `sudo pacman -U packaging/dist/rackbar-*.pkg.tar.zst`.

```bash
rackbar account add --label acme                 # asks for the token, no echo
rackbar list                                     # list web, list --json, list --demo
systemctl --user enable --now rackbar            # the daemon: polls, keeps the state, syncs ssh
rackbar ssh install                              # sync on, and the Include at the end of ~/.ssh/config
rackbar status
```

Tokens go into the Secret Service (gnome-keyring, KeePassXC) under
`application=rackbar`; `~/.config/rackbar/config.json` holds only the labels
and the keyring keys. The daemon is the only process that talks to the
providers. It writes `$XDG_RUNTIME_DIR/rackbar/state.json` for the bar to
read, and syncs `~/.ssh/rackbar/config`.

The package puts the Dux Shell (DMS) widget into
`/etc/xdg/quickshell/dms-plugins/rackbar`; enable **Rackbar** under Settings →
Plugins and add it to a bar.

Your own `~/.ssh/config` is touched once, by `rackbar ssh install`, and only
at the end: a comment, `Match all` and `Include rackbar/config`, so whatever
you set above keeps winning. A symlinked config (stow, chezmoi) is written
where it points, and the first change leaves `config.before-rackbar` beside
it. `rackbar ssh uninstall` takes out exactly those lines and turns the sync
off; `rackbar ssh include` prints them, to add them by hand instead.

**Profiles.** `RACKBAR_PROFILE=dev` (or `--profile dev`) gives a build its
own config, keyring entries, state, socket and ssh folder (`rackbar-dev`), so
a development build runs beside the installed one:

```bash
RACKBAR_PROFILE=dev cargo run -- daemon --demo   # an invented fleet, no token needed
```

**Testing a delivery.**

| What | How |
| --- | --- |
| The code | `cargo test`, `RACKBAR_LIVE=1 cargo test` |
| A build, without touching your data | `RACKBAR=./target/debug/rackbar packaging/smoke-test.sh` |
| The package on this machine | `packaging/package.sh`, `sudo pacman -U packaging/dist/rackbar-*.pkg.tar.zst`, then `packaging/smoke-test.sh`; `rackbar --version` names the commit |
| The package on a clean Arch | `packaging/test-in-container.sh` builds HEAD in a fresh container, signs it into a pacman repository, installs it from there, runs the smoke test |
| The published repository | `packaging/test-in-container.sh https://github.com/wirecurl/rackbar/releases/download/repo` |

CI runs the container steps on every change, signed with a key made for the
run, and keeps that repository as an artifact. A tag `v<version>` on a commit
with that Cargo version builds the same way, signed with the release key,
and publishes the release and the repository.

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

## The ssh config, and why Rackbar never sees your keys

Rackbar runs in the App Sandbox. It does not get `~/.ssh`. It gets one folder
of its own that you create and pick once, say `~/.ssh/hcloud`, and it owns the
one file in there:

```
~/.ssh/
├── id_ed25519        ← Rackbar cannot see this
├── config            ← nor this
└── hcloud/           ← the only folder you granted
    └── config        ← written by Rackbar
```

You add two lines at the **end** of your own `~/.ssh/config`, once — the
settings window has them, and a command to paste:

```
Match all
Include hcloud/config
```

At the end, because ssh takes the first value it finds: anything you set above
wins over the generated entries.

```
Host acme/*
    User deploy
    IdentityFile ~/.ssh/work_ed25519

Host acme/db-1
    ProxyJump acme/bastion

Match all
Include hcloud/config
```

`Match all` closes whatever `Host` block came last; without it the `Include`
would only apply inside that block.

What the sync will not do:

- **Write from an incomplete picture.** If any project failed to load — an
  expired token, a dropped network — nothing is written. Writing would delete
  that project's hosts over a passing error.
- **Write anything ssh might misread.** Names outside `[A-Za-z0-9._/-]`, an
  address that is not an IP, a user or key path with whitespace: the whole job
  is refused and the settings say which one. The file is read by ssh, and a
  stray newline in a server name would smuggle in a `ProxyCommand`.
- **Churn.** The file is written atomically with mode 600, and not at all when
  nothing changed.

### Tab completion

zsh, fish and bash-completion all follow `Include`. zsh completes hosts only
with its completion system on, which the stock macOS `~/.zshrc` does not do:

```zsh
autoload -Uz compinit && compinit   # before zsh-syntax-highlighting and friends
```

## Tokens

Create one per project in the Hetzner Cloud Console under **Security → API
tokens → Generate** with **Read** permission. Rackbar tries the token before
it keeps it, then stores it in the data protection Keychain, readable after
first unlock and never synced. It is not written to UserDefaults, not passed on
a command line, and only `HetznerClient` builds an `Authorization` header from it.

A refresh costs three requests per token — servers, volumes, storage boxes —
made side by side. Opening the menu does not refetch unless the list is older
than the refresh interval or failed. A project that fails a round keeps the
list it showed last round, marked as such.

## Building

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

### Linux

Requires a stable Rust toolchain (`pacman -S rustup && rustup default stable`)
and a running Secret Service.

```bash
cargo build --release
packaging/package.sh      # the release tarball and, with makepkg, the Arch package
```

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

## Tests

```bash
cargo test                     # offline
RACKBAR_LIVE=1 cargo test      # plus one request against the real API, no token needed

cd macos/RackbarCore
swift test                     # the Swift core
```

## Not yet

- A page per server with live CPU, disk and network
- Keyboard navigation in the panel (`j`/`k`, `/`, `c`, `s`, …)
- A first-run window instead of the empty state
- A desktop widget (WidgetKit) and Shortcuts actions
- Homebrew cask, notarized builds

Things it deliberately does not do, and will not take patches for: power
actions on servers, and anything that puts a token anywhere but the Keychain.

## License

MIT
