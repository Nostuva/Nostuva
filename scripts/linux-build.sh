set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
TARGET="${CARGO_TARGET_DIR:-$ROOT/src-tauri/target}"
MEDIA="${NOSTUVA_LINUX_MEDIA_BUILD:-$TARGET/linux-media}"
bun run tauri build --ci --no-bundle --target x86_64-unknown-linux-gnu "$@"
if [ -n "${NOSTUVA_SYMBOLS_DIR:-}" ]; then
  bun scripts/release/symbols.mjs collect linux "$TARGET/x86_64-unknown-linux-gnu/release/nostuva" "$NOSTUVA_SYMBOLS_DIR"
fi
python3 scripts/linux-media-build.py "$MEDIA"
python3 scripts/linux-media.py stage "$MEDIA/prefix"
export GSTREAMER_PLUGINS_DIR="$MEDIA/prefix/plugins"
export GSTREAMER_HELPERS_DIR="${NOSTUVA_GSTREAMER_HELPERS:-/usr/lib/x86_64-linux-gnu/gstreamer1.0/gstreamer-1.0}"
export LD_LIBRARY_PATH="$MEDIA/prefix/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export DISABLE_COPYRIGHT_FILES_DEPLOYMENT=1
bun run tauri bundle --target x86_64-unknown-linux-gnu --bundles appimage,deb --ci --no-sign "$@"
BUNDLE="$TARGET/x86_64-unknown-linux-gnu/release/bundle/appimage"
APPDIR="$(python3 -c 'from pathlib import Path; import sys; dirs=list(Path(sys.argv[1]).glob("*.AppDir")); assert len(dirs)==1; print(dirs[0])' "$BUNDLE")"
APPIMAGE="$(python3 -c 'from pathlib import Path; import sys; files=list(Path(sys.argv[1]).glob("*.AppImage")); assert len(files)==1; print(files[0])' "$BUNDLE")"
python3 scripts/linux-media.py finalize "$MEDIA/prefix" "$APPDIR"
rm -f "$APPIMAGE" "$APPIMAGE.sig"
export OUTPUT="$APPIMAGE" ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1
"${XDG_CACHE_HOME:-$HOME/.cache}/tauri/linuxdeploy-plugin-appimage.AppImage" --appimage-extract-and-run --appdir "$APPDIR"
