#!/bin/sh
# Create one independent installer and one untethered portable download.
set -eu
cd "$(dirname "$0")/../.."
[ "$(uname -m)" = x86_64 ] || { echo 'This build targets x86-64.' >&2; exit 1; }
product='SoftEthos Notes'
name=softethos-notes
ver=$(target/release/notes --version | cut -d ' ' -f 2)
[ "$(target/release/notes-desktop --version)" = "$product $ver" ] &&
  [ "$(target/release/notes-mcp --version)" = "notes-mcp $ver" ] ||
  { echo "Rebuild all three $product binaries together." >&2; exit 1; }
grep -Fqx "version = \"$ver\"" notes-core/Cargo.toml || { echo 'Rebuild the current source.' >&2; exit 1; }
debver=$(printf '%s' "$ver" | sed 's/-/~/')
dist="$PWD/dist"
base="SoftEthos-Notes-$ver-Linux-x86_64"
deb="${name}_${debver}_amd64.deb"
mkdir -p "$dist"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/$base"
pkg="$work/root"
share="$pkg/usr/share"
doc="$share/doc/$name"
bin="$pkg/usr/bin"
src=packaging/linux
mkdir -p "$app/integration" "$pkg/DEBIAN" "$bin" "$doc"

# GNOME uses the executable basename and desktop file ID to group windows.
install -m755 target/release/notes-desktop "$app/$name-portable"
install -m755 "$src/$name" "$src/try-notes" "$src/register-notebooks" "$app/"
install -m755 target/release/notes target/release/notes-mcp "$app/"
install -m644 "$src/$name.desktop" "$src/$name.xml" "$app/integration/"
sed -i "/^\[Desktop Entry\]/a X-SoftEthos-Version=$ver" "$app/integration/$name.desktop"
install -m644 notes-desktop/ui/icon.png "$app/integration/$name.png"
install -m644 README.md INTERFACES.md LICENSE THIRD-PARTY.txt "$app/"
install -m644 README.md INTERFACES.md LICENSE "$doc/"
install -m644 THIRD-PARTY.txt "$doc/copyright"
install -Dm644 "$app/integration/$name.desktop" "$share/applications/$name.desktop"
install -Dm644 "$app/integration/$name.xml" "$share/mime/packages/$name.xml"
install -Dm644 "$app/integration/$name.png" "$share/icons/hicolor/256x256/apps/$name.png"
install -m755 "$app/$name-portable" "$bin/$name"
install -m755 "$app/notes" "$bin/$name-cli"
install -m755 "$app/notes-mcp" "$bin/$name-mcp"
glibc=$(LC_ALL=C readelf -W --version-info "$bin/$name" "$bin/$name-cli" "$bin/$name-mcp" |
    sed -n 's/.*Name: GLIBC_\([0-9.]*\) .*/\1/p' | sort -V | tail -1)
[ -n "$glibc" ] || { echo 'Install binutils and try again.' >&2; exit 1; }
contact=$(cat "$src/maintainer")
case "$contact" in
  ''|*.invalid*) echo 'Set the approved public maintainer before packaging.' >&2; exit 1 ;;
esac
cat > "$pkg/DEBIAN/control" <<CONTROL
Package: $name
Version: $debver
Section: utils
Priority: optional
Architecture: amd64
Maintainer: $contact
Homepage: https://softethos.com/
Installed-Size: $(du -sk "$pkg/usr" | cut -f1)
Depends: shared-mime-info, desktop-file-utils, libc6 (>= $glibc), libgcc-s1, libgtk-3-0t64 | libgtk-3-0, libwebkit2gtk-4.1-0, libjavascriptcoregtk-4.1-0, libsoup-3.0-0, libglib2.0-0t64 | libglib2.0-0, libdbus-1-3, libgdk-pixbuf-2.0-0, libcairo2
Description: $product — Local append-only text notebooks with search
 Includes a Tauri desktop app, command-line client and local MCP server.
CONTROL
dpkg-deb --build --root-owner-group "$pkg" "$dist/$deb"
(cd "$app" && find . -type f ! -name SHA256SUMS -print0 | LC_ALL=C sort -z | xargs -0 sha256sum >SHA256SUMS)
tar -C "$work" --owner=0 --group=0 --sort=name -czf "$dist/$base.tar.gz" "$base"
(cd "$dist" && sha256sum "$deb" "$base.tar.gz" > SHA256SUMS)
echo "$dist/$deb"
echo "$dist/$base.tar.gz"
