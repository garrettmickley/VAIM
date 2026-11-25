#!/bin/sh
set -eu
root=target/debian-vaim
mkdir -p "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/applications" dist
install -m755 target/release/vaim "$root/usr/bin/vaim"
cat > "$root/DEBIAN/control" <<CONTROL
Package: vaim
Version: 0.1.0
Architecture: $(dpkg --print-architecture)
Maintainer: VAIM developers
Depends: libasound2t64, libdbus-1-3, libudev1, libgl1, libxkbcommon0
Description: Veilid Analog Instant Messenger desktop alpha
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
