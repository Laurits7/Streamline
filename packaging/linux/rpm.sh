#!/bin/sh
# Build the .rpm (Fedora and relatives, D-121) from a staged tree (stage.sh). rpmbuild works
# out the shared libraries the binary links (WebKitGTK, GTK); the tray library is loaded at
# run time, so it's listed by hand.
#   packaging/linux/rpm.sh STAGED_DIR VERSION OUT_DIR
set -eu
staged=$(cd "$1" && pwd) version=$2 out=$3
mkdir -p "$out"
out=$(cd "$out" && pwd)
top=$(mktemp -d)
mkdir -p "$top/SPECS"
cat > "$top/SPECS/streamline-desktop.spec" <<SPEC
Name:           streamline-desktop
Version:        $(echo "$version" | tr '-' '~')
Release:        1
Summary:        Streamline household todo and day planner (desktop app)
License:        GPL-3.0-or-later
URL:            https://github.com/Laurits7/Streamline
ExclusiveArch:  x86_64
Requires:       libayatana-appindicator-gtk3
Recommends:     pulseaudio-utils

%description
Streamline in its own window: connects to your Streamline server and works
offline, or runs on this computer only. Tray icon, start at login, focus
timer on every screen.

%install
cp -a "$staged/." %{buildroot}/

%files
%license /usr/share/licenses/streamline-desktop/LICENSE
/usr/bin/streamline-desktop
/usr/share/applications/streamline-desktop.desktop
/usr/share/icons/hicolor/*/apps/streamline-desktop.png
SPEC
# The binary is already a release build: no debuginfo package, no stripping.
rpmbuild -bb --target x86_64 \
  --define "_topdir $top" \
  --define "debug_package %{nil}" \
  --define "__strip /bin/true" \
  --define "_build_id_links none" \
  "$top/SPECS/streamline-desktop.spec"
cp "$top"/RPMS/x86_64/streamline-desktop-*.rpm "$out/"
rm -rf "$top"
