#!/bin/sh
set -eu
package_id=$(cargo pkgid --locked --offline --package vaim)
version=${package_id##*[#@]}
# Debian sorts a tilde before the matching stable version.
debian_version=$(printf '%s\n' "$version" | sed -E 's/^([0-9.]+)-/\1~/')
arch=$(dpkg --print-architecture)
root=target/debian-vaim
mkdir -p "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/applications" dist
install -m755 target/release/vaim "$root/usr/bin/vaim"
cat > "$root/DEBIAN/control" <<CONTROL
Package: vaim
Version: $debian_version-1
Architecture: $arch
Maintainer: VAIM developers
Depends: curl, pkexec, libasound2t64, libdbus-1-3, libudev1, libgl1, libegl1,
 libwayland-client0, libwayland-egl1, libx11-6, libx11-xcb1, libxcb1,
 libxcursor1, libxi6, libxrender1, libxkbcommon0, libxkbcommon-x11-0
Description: Veilid Analog Instant Messenger desktop beta
CONTROL
install -m644 packaging/org.vaim.desktop "$root/usr/share/applications/"
install -Dm644 src/assets/app-icon/vaim.svg "$root/usr/share/icons/hicolor/scalable/apps/org.vaim.svg"
dpkg-deb --root-owner-group --build "$root" "dist/VAIM-linux-${arch}.deb"
