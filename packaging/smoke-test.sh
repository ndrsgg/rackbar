#!/usr/bin/env bash
# Checks an installed rackbar the way a user would meet it, without touching
# their data: its own HOME, config, runtime folder and keyring profile.
#
#   packaging/smoke-test.sh                  # the rackbar on PATH
#   RACKBAR=./target/debug/rackbar packaging/smoke-test.sh
#   RACKBAR_SMOKE_NETWORK=1 …                # plus one request to Hetzner
#
# Needs bash and jq; a Secret Service for the keyring step.
set -euo pipefail

rackbar=${RACKBAR:-rackbar}
work=$(mktemp -d)
daemon=
cleanup() {
  [[ -n $daemon ]] && kill "$daemon" 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT

export HOME=$work/home XDG_CONFIG_HOME=$work/config XDG_RUNTIME_DIR=$work/run RACKBAR_PROFILE=smoke NO_COLOR=1
mkdir -p "$HOME" "$XDG_CONFIG_HOME" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
state=$XDG_RUNTIME_DIR/rackbar-smoke/state.json

step() { printf '\n== %s\n' "$*"; }
fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }
wait_for() { # path, seconds
  for _ in $(seq 1 $(($2 * 10))); do [[ -e $1 ]] && return 0; sleep 0.1; done
  return 1
}

step "version"
version=$("$rackbar" --version)
echo "$version"
[[ $version =~ ^rackbar\ [0-9]+\.[0-9]+\.[0-9]+ ]] || fail "unexpected version: $version"

step "demo listing"
out=$("$rackbar" list --demo)
[[ $out == *production/web-1* ]] || fail "demo list lacks production/web-1"
"$rackbar" list --demo --json | jq -e '.version == 1 and (.projects | length) == 2 and .demo' >/dev/null \
  || fail "demo json is not state version 1 with two projects"

step "daemon in demo mode"
"$rackbar" daemon --demo 2>"$work/daemon.log" &
daemon=$!
wait_for "$state" 5 || { cat "$work/daemon.log"; fail "no state file"; }
sleep 0.3
out=$("$rackbar" status) && echo "$out"
[[ $out == *"(demo)"* ]] || fail "status does not say demo"
"$rackbar" refresh || fail "refresh was not accepted"
if "$rackbar" daemon --demo 2>/dev/null; then fail "a second daemon started"; fi
[[ $(stat -c %a "$state") == 600 ]] || fail "state file is not mode 600"
kill "$daemon"; wait "$daemon" 2>/dev/null || true; daemon=
[[ ! -e $state ]] || fail "the state file outlived the daemon"

step "settings are checked before they are kept"
"$rackbar" config set refresh-interval 120
if "$rackbar" config set refresh-interval 5 2>/dev/null; then fail "accepted a 5 s interval"; fi
if "$rackbar" config set ssh.user 'root ProxyCommand=x' 2>/dev/null; then fail "accepted a user with a space"; fi
"$rackbar" config show --json | jq -e '.refreshInterval == 120' >/dev/null || fail "interval not saved"

step "ssh sync with no labels writes an empty, private file"
"$rackbar" config set ssh.enabled true
"$rackbar" daemon 2>"$work/daemon.log" &
daemon=$!
wait_for "$HOME/.ssh/rackbar-smoke/config" 5 || { cat "$work/daemon.log"; fail "no ssh config written"; }
[[ $(stat -c %a "$HOME/.ssh/rackbar-smoke/config") == 600 ]] || fail "ssh config is not mode 600"
[[ $(stat -c %a "$HOME/.ssh/rackbar-smoke") == 700 ]] || fail "ssh folder is not mode 700"
if grep -q '^Host ' "$HOME/.ssh/rackbar-smoke/config"; then fail "hosts in an empty fleet"; fi
out=$("$rackbar" ssh include)
[[ $out == *"Include rackbar-smoke/config"* ]] || fail "include line is wrong"
kill "$daemon"; wait "$daemon" 2>/dev/null || true; daemon=

step "ssh install adds the include once, uninstall takes out only that"
printf 'Host mine\n    User me\n' >"$HOME/.ssh/config"
"$rackbar" ssh install >/dev/null
grep -qx 'Include rackbar-smoke/config' "$HOME/.ssh/config" || fail "no Include after install"
out=$("$rackbar" ssh install)
[[ $out == *"already includes"* ]] || fail "a second install did not notice the first"
[[ $(grep -c '^Include' "$HOME/.ssh/config") == 1 ]] || fail "the Include was added twice"
"$rackbar" config show --json | jq -e '.ssh.enabled' >/dev/null || fail "install did not turn the sync on"
"$rackbar" ssh uninstall >/dev/null
[[ $(cat "$HOME/.ssh/config") == $'Host mine\n    User me' ]] || fail "uninstall changed the user's own lines"
[[ ! -e $HOME/.ssh/rackbar-smoke/config ]] || fail "uninstall left the generated file"
# Like any Unix tool: a closed pipe ends it quietly, no panic on stderr.
err=$({ "$rackbar" list --demo | head -1 >/dev/null; } 2>&1 || true)
[[ -z $err ]] || fail "a closed pipe printed: $err"

step "keyring: one out of reach is reported before the first label"
out=$(DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent "$rackbar" list --direct --json)
jq -e '.problem and (.keyringError | test("Secret Service"))' <<<"$out" >/dev/null \
  || fail "a missing keyring was not reported: $(jq -c '{problem, keyringError}' <<<"$out")"

if [[ -n ${DBUS_SESSION_BUS_ADDRESS:-} ]]; then
  step "keyring: a label without a token fails on its own"
  cat >"$XDG_CONFIG_HOME/rackbar-smoke/config.json" <<'JSON'
{"accounts":[{"label":"acme","credentials":[{"key":"rackbar-smoke-missing"}]}]}
JSON
  out=$("$rackbar" list --direct) && echo "$out"
  [[ $out == *"No token in the keyring"* ]] || fail "missing token not reported"
  "$rackbar" account remove acme
else
  step "keyring: skipped, no D-Bus session"
fi

if [[ ${RACKBAR_SMOKE_NETWORK:-0} == 1 ]]; then
  step "network: Hetzner refuses an invalid token in its own words"
  if out=$(echo rackbar-invalid-token | "$rackbar" account add --label smoke 2>&1); then fail "an invalid token was kept"; fi
  echo "$out"
  [[ $out == *"refused the token"* ]] || fail "unexpected answer: $out"
fi

printf '\nAll smoke tests passed for %s\n' "$version"
