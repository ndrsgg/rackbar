#!/usr/bin/env bash
# Runs as root inside a fresh Arch Linux, in a container or in CI:
# builds the package from the git checkout at $RACKBAR_SOURCE (default /src)
# as an unprivileged user, installs it with pacman, and runs the smoke test
# in a D-Bus session with its own keyring.
#
# RACKBAR_PACKAGE=/path/to/rackbar-*.pkg.tar.zst installs that file instead
# of building one — for testing a build from CI or a release.
# RACKBAR_OUT (default /out) receives the built package, when writable.
set -euo pipefail

src=${RACKBAR_SOURCE:-/src}
out=${RACKBAR_OUT:-/out}

echo "== installing build and test dependencies"
pacman -Syu --noconfirm --needed base-devel git rust jq gnome-keyring libsecret dbus >/dev/null
id builder >/dev/null 2>&1 || useradd -m builder
# The checkout belongs to another uid; git would refuse to clone it.
git config --system --add safe.directory '*'

if [[ -n ${RACKBAR_PACKAGE:-} ]]; then
  package=$RACKBAR_PACKAGE
  echo "== testing the given package $(basename "$package")"
else
  echo "== building the package from $(git -C "$src" rev-parse --short=7 HEAD)"
  rm -rf /home/builder/arch
  cp -r "$src/packaging/arch" /home/builder/arch
  chown -R builder: /home/builder/arch
  sudo -u builder env RACKBAR_SOURCE="$src" bash -c 'cd ~/arch && makepkg --noconfirm --cleanbuild'
  package=$(find /home/builder/arch -maxdepth 1 -name 'rackbar-git-*.pkg.tar.zst' ! -name '*-debug-*' | head -1)
  if mkdir -p "$out" 2>/dev/null && [[ -w $out ]]; then
    cp "$package" "$out/"
    [[ -n ${HOST_UID:-} ]] && chown "$HOST_UID:${HOST_GID:-$HOST_UID}" "$out/$(basename "$package")"
    echo "== package copied to $out/$(basename "$package")"
  fi
fi

echo "== installing"
pacman -U --noconfirm "$package" >/dev/null
files=$(pacman -Qlq "$(pacman -Qpq "$package")")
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
