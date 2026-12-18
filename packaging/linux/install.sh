#!/usr/bin/env sh
# Installs AstroStream for the current user (no root needed).
set -e
here="$(cd "$(dirname "$0")" && pwd)"
dest="${XDG_DATA_HOME:-$HOME/.local/share}/astrostream"
bin="$HOME/.local/bin"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/256x256/apps"
mkdir -p "$dest" "$bin" "$apps" "$icons"
cp -r "$here"/astrostream "$here"/ffmpeg "$dest"/
cp "$here"/astrostream.png "$icons"/astrostream.png
ln -sf "$dest/astrostream" "$bin/astrostream"
cp "$here"/astrostream.desktop "$apps"/astrostream.desktop
echo "AstroStream installed. Launch it from your app menu or run: astrostream"
