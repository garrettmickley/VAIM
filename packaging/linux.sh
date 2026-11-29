#!/bin/sh
set -eu
package_id=$(cargo pkgid --locked --offline --package vaim)
version=${package_id##*[#@]}
# Debian sorts a tilde before the matching stable version.
debian_version=$(printf '%s\n' "$version" | sed -E 's/^([0-9.]+)-/\1~/')
root=target/debian-vaim
mkdir -p "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/applications" dist
install -m755 target/release/vaim "$root/usr/bin/vaim"
cat > "$root/DEBIAN/control" <<CONTROL
Package: vaim
Version: $debian_version
Architecture: $(dpkg --print-architecture)
Maintainer: VAIM developers
Depends: libasound2t64, libdbus-1-3, libudev1, libgl1, libxkbcommon0
Description: Veilid Analog Instant Messenger desktop beta
CONTROL
cat > "$root/usr/share/applications/org.vaim.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=VAIM
Comment=Veilid Analog Instant Messenger
Exec=vaim
Terminal=false
Categories=Network;InstantMessaging;
DESKTOP
dpkg-deb --root-owner-group --build "$root" dist/VAIM-linux.deb
