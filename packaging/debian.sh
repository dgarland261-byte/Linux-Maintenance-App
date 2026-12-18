#!/bin/sh
# Run from the repository root on an amd64 Debian-family build host.
set -eu
test "$(dpkg --print-architecture)" = amd64
cargo build --locked --release
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
out="target/linux-maintenance_${version}-1_amd64.deb"
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"
umask 022
mkdir -p "$root/DEBIAN" "$root/usr/share/applications" "$root/usr/share/doc/linux-maintenance"
cat >"$root/DEBIAN/control" <<CONTROL
Package: linux-maintenance
Version: $version-1
Architecture: amd64
Maintainer: Linux Maintenance contributors <dgarland261-byte@users.noreply.github.com>
Section: utils
Priority: optional
Depends: libc6 (>= 2.39), libgcc-s1, libgl1, libegl1, libx11-6, libxcursor1, libxi6, libxrandr2, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0
Description: Read-only desktop checks and diagnostic reports
 Inspect disk space, memory, battery, updates and large files.
CONTROL
install -Dm755 target/release/maintenance "$root/usr/bin/linux-maintenance"
install -Dm644 assets/maintenance.png "$root/usr/share/icons/hicolor/256x256/apps/maintenance.png"
install -m644 README.md LICENSE LICENSE.release assets/OpenSans-*LICENSE assets/OpenSans-NOTICE "$root/usr/share/doc/linux-maintenance"
cat >"$root/usr/share/applications/io.linuxmaintenance.Maintenance.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Maintenance
Comment=Read-only system checks and diagnostics
Exec=linux-maintenance
Icon=maintenance
Terminal=false
Categories=System;Utility;
DESKTOP
dpkg-deb --root-owner-group --build "$root" "$out"
