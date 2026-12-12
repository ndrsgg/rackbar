#!/usr/bin/env bash
# Runs as root inside a fresh Arch Linux, in a container or in CI: builds
# the checkout at $RACKBAR_SOURCE (default /src) as an unprivileged user,
# signs it into a pacman repository, installs it from there the way a user
# does, and runs the smoke test in a D-Bus session with its own keyring.
#
# The repository is signed with RACKBAR_SIGNING_KEY, or else with a key made
# for this run (see repo.sh). RACKBAR_OUT (default /out) receives it, when
# writable.
#
# RACKBAR_REPO=<url> builds nothing and installs from a published repository
# instead, trusting the key in packaging/arch/rackbar.asc.
set -euo pipefail

src=${RACKBAR_SOURCE:-/src}
out=${RACKBAR_OUT:-/out}

echo "== installing build and test dependencies"
pacman -Syu --noconfirm --needed base-devel git rust jq gnome-keyring libsecret dbus >/dev/null
id builder >/dev/null 2>&1 || useradd -m builder
# The checkout belongs to another uid; git would refuse to read it.
git config --system --add safe.directory '*'

if [[ -n ${RACKBAR_REPO:-} ]]; then
  server=$RACKBAR_REPO
  key_file=$src/packaging/arch/rackbar.asc
  echo "== testing the published repository $server"
else
  repo=/home/builder/repo
  rm -rf "$repo"
  sudo -u builder env RACKBAR_OUT="$repo" CARGO_TARGET_DIR=/home/builder/target bash "$src/packaging/package.sh"
  [[ -n ${RACKBAR_SIGNING_KEY:-} ]] || export RACKBAR_EPHEMERAL_KEY=1
  sudo -u builder --preserve-env=RACKBAR_SIGNING_KEY,RACKBAR_EPHEMERAL_KEY bash "$src/packaging/ci/repo.sh" "$repo"
  # Flat copies, as the release holds them, where pacman's download user
  # (alpm) may read them.
  served=/srv/rackbar
  rm -rf "$served" && install -d -m755 "$served"
  cp -L "$repo"/* "$served/"
  chmod 644 "$served"/*
  server=file://$served
  key_file=$served/rackbar.asc
  if mkdir -p "$out" 2>/dev/null && [[ -w $out ]]; then
    cp "$served"/* "$out/"
    [[ -n ${HOST_UID:-} ]] && chown -R "$HOST_UID:${HOST_GID:-$HOST_UID}" "$out"
    echo "== repository copied to $out"
  fi
fi

echo "== installing from the repository, signatures required"
fingerprint=$(gpg --batch --with-colons --show-keys "$key_file" | awk -F: '$1 == "fpr" { print $10; exit }')
# The image ships no local master key, and signing a key needs one.
pacman-key --init >/dev/null 2>&1
pacman-key --add "$key_file" >/dev/null
pacman-key --lsign-key "$fingerprint" >/dev/null
printf '\n[rackbar]\nSigLevel = Required\nServer = %s\n' "$server" >>/etc/pacman.conf
pacman -Sy --noconfirm rackbar >/dev/null
files=$(pacman -Qlq rackbar)
for file in /usr/bin/rackbar /usr/lib/systemd/user/rackbar.service /etc/xdg/quickshell/dms-plugins/rackbar/plugin.json; do
  grep -qx "$file" <<<"$files" || { echo "FAIL: the package lacks $file" >&2; exit 1; }
  echo "$file"
done

echo "== smoke test as an unprivileged user with a fresh keyring"
cp "$src/packaging/smoke-test.sh" /home/builder/smoke-test.sh
# A "login" keyring as the default collection, as a desktop login leaves
# it. gnome-keyring only creates one for a non-empty password; without it,
# the Secret Service asks a graphical prompt, and there is no display here.
sudo -u builder env RACKBAR_SMOKE_NETWORK="${RACKBAR_SMOKE_NETWORK:-1}" dbus-run-session -- bash -c '
  printf smoke | gnome-keyring-daemon --unlock --daemonize --components=secrets >/dev/null
  bash ~/smoke-test.sh'
