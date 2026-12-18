#!/bin/sh
set -eu
mkdir -p dist
version=$(python3 -B -c 'import maintenance;print(maintenance.VERSION)')
out="dist/linux-maintenance_${version}-1_all.deb"
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"
umask 022
mkdir -p "$root/DEBIAN" "$root/usr/share/applications" "$root/usr/share/doc/linux-maintenance"
cat >"$root/DEBIAN/control" <<CONTROL
Package: linux-maintenance
Version: $version-1
Architecture: all
Maintainer: Linux Maintenance contributors <dgarland261-byte@users.noreply.github.com>
Section: utils
Priority: optional
Depends: python3 (>= 3.10), python3-tk, python3-pil.imagetk (>= 9.1), fonts-dejavu-core
Description: Read-only desktop checks and diagnostic reports
 Inspect disk space, memory, battery, updates and large files.
CONTROL
app="$root/usr/share/linux-maintenance"
mkdir -p "$app/assets" "$root/usr/bin"
install -m644 app.py maintenance.py linux_ui.py "$app/"
install -m644 assets/*.png "$app/assets/"
printf '%s\n' '#!/bin/sh' 'exec /usr/bin/python3 -B /usr/share/linux-maintenance/app.py "$@"' > "$root/usr/bin/linux-maintenance"
chmod 755 "$root/usr/bin/linux-maintenance"
install -Dm644 assets/maintenance.png "$root/usr/share/icons/hicolor/256x256/apps/maintenance.png"
install -m644 README.md LICENSE LICENSE.release "$root/usr/share/doc/linux-maintenance"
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
