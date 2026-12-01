#!/bin/bash
# Builds mpv and ffmpeg without their GPL parts, from source files that were downloaded before (it downloads nothing).
#   scripts/build-media.sh <folder with the files> <folder to work in>
# The result is <work>/media: what goes into the app. Versions and checksums: scripts/media-sources.txt.
# Only what exists on Windows too is used, but for decoding in hardware, which each system has its own kind of and which the
# app never needs. Tried on a Mac; on Windows it is meant for MSYS2 with mingw64.
set -euo pipefail
SRC=$(cd "$1" && pwd); mkdir -p "$2"; WORK=$(cd "$2" && pwd)
PRE=$WORK/pre; BLD=$WORK/build; OUT=$WORK/media; LOG=$WORK/log; mkdir -p "$PRE" "$BLD" "$LOG"
here=$(cd "$(dirname "$0")" && pwd)
case "$(uname -s)" in Darwin) OS=mac ;; MINGW*|MSYS*) OS=win ;; *) echo "only Mac and Windows" >&2; exit 1 ;; esac
PY=${PYTHON:-python3}; JOBS=${JOBS:-6}
# Nothing of what else is installed may get in.
[ $OS = mac ] && { export PATH="$WORK/tools/bin:$PRE/bin:/usr/bin:/bin:/usr/sbin:/sbin" MACOSX_DEPLOYMENT_TARGET=13.0; unset CPATH LIBRARY_PATH CFLAGS LDFLAGS; PY=${PYTHON:?set PYTHON to a full path}; }
export PKG_CONFIG_LIBDIR="$PRE/lib/pkgconfig" PKG_CONFIG_PATH=

while read -r sum file; do
  [ -z "$sum" ] || [ "${sum#\#}" != "$sum" ] && continue
  got=$( (shasum -a 256 "$SRC/$file" 2>/dev/null || sha256sum "$SRC/$file") | cut -d' ' -f1)
  [ "$got" = "$sum" ] || { echo "$file isn't the file it should be" >&2; exit 1; }
done < "$here/media-sources.txt"

unpack() { rm -rf "$BLD/$1"; mkdir -p "$BLD/$1"; tar -xf "$SRC/$2" -C "$BLD/$1" --strip-components 1; cd "$BLD/$1"; }
step() { # name: what follows on stdin is its recipe; done ones are skipped
  if [ -e "$LOG/$1.done" ]; then echo "$1: done before"; cat >/dev/null; return; fi
  echo "$1 …"; cat > "$LOG/$1.sh"
  ( set -euo pipefail; . "$LOG/$1.sh" ) > "$LOG/$1.log" 2>&1 </dev/null || { tail -25 "$LOG/$1.log"; echo "$1 failed: $LOG/$1.log" >&2; exit 1; }
  touch "$LOG/$1.done"
}
mes() { meson setup b --prefix="$PRE" --libdir=lib --buildtype=release --wrap-mode=nodownload -Db_lundef=true -Dauto_features=disabled "$@"; ninja -C b -j"$JOBS"; meson install -C b --no-rebuild; }

step tools <<'S'
"$PY" -m venv --system-site-packages "$WORK/tools"
"$WORK/tools/bin/python" -m pip install --no-index --no-deps "$SRC"/meson-*.whl "$SRC"/ninja-*.whl "$SRC"/glad2-*.whl
S
step pkgconf <<'S'
unpack pkgconf pkgconf-3.0.11.tar.xz; ./configure --prefix="$PRE" --disable-shared --with-system-includedir=/usr/include --with-system-libdir=/usr/lib; make -j"$JOBS"; make install; ln -sf pkgconf "$PRE/bin/pkg-config"
S
step freetype <<'S'
unpack freetype freetype-2.15.0.tar.xz; mes --default-library=static
S
step harfbuzz <<'S'
unpack harfbuzz harfbuzz-15.2.0.tar.xz; mes --default-library=static -Dfreetype=enabled -Dtests=disabled -Ddocs=disabled -Dutilities=disabled
S
step fribidi <<'S'
unpack fribidi fribidi-1.0.18.tar.xz; mes --default-library=shared -Ddocs=false -Dtests=false -Dbin=false
S
step libass <<'S'
unpack libass libass-0.17.5.tar.xz
mes --default-library=static $([ $OS = mac ] && echo -Dcoretext=enabled || echo -Ddirectwrite=enabled)
S
step dav1d <<'S'
unpack dav1d dav1d-1.5.5.tar.bz2; mes --default-library=static -Denable_tools=false -Denable_tests=false
S
# Decoders of everything, but only the encoders that are needed, all of them ffmpeg's own.
step ffmpeg <<'S'
unpack ffmpeg ffmpeg-9.1.tar.xz
./configure --prefix="$PRE" --enable-shared --disable-static --disable-gpl --disable-nonfree --disable-autodetect --disable-network --disable-doc --disable-debug --disable-ffplay --disable-avdevice \
  --disable-encoders --enable-encoder=mpeg4,ffv1,mjpeg,rawvideo,pcm_s16le,png --disable-muxers --enable-muxer=rawvideo,pcm_s16le,image2,matroska,nut,null,mjpeg \
  --enable-libdav1d --enable-zlib $([ $OS = mac ] && echo --enable-videotoolbox --enable-audiotoolbox --enable-pthreads || echo --enable-d3d11va --enable-dxva2 --enable-w32threads)
make -j"$JOBS"; make install
S
step libplacebo <<'S'
unpack libplacebo libplacebo-v7.387.0.tar.bz2
mkdir -p 3rdparty/fast_float/include/fast_float; cp "$SRC/fast_float.h" 3rdparty/fast_float/include/fast_float/
# Vulkan is off, but its headers (Apache-2.0 or MIT) are read all the same.
mkdir -p "$PRE/include"; cp -RL "${VULKAN_HEADERS:?the folder that has vulkan/ and vk_video/}"/vulkan "$VULKAN_HEADERS"/vk_video "$PRE/include/"
CFLAGS="-I$PRE/include" CXXFLAGS="-I$PRE/include" mes --default-library=shared -Dopengl=enabled -Ddemos=false
S
step mpv <<'S'
unpack mpv mpv-0.42.0.tar.gz
# The only change to what others wrote: what mpv calls of its Mac window code is left out with it.
perl -pi -e "s{^\s+'player/clipboard/clipboard-mac\.m'\)}{)}" meson.build
perl -pi -e 's/^#if HAVE_COCOA$/#if HAVE_COCOA && HAVE_SWIFT/' player/clipboard/clipboard.c player/main.c input/input.c
LDFLAGS="$([ $OS = mac ] && echo -framework IOSurface -framework CoreVideo)" mes --default-library=shared -Dgpl=false -Dcplayer=false -Dlibmpv=true -Dbuild-date=false -Dgl=enabled -Diconv=disabled -Dzlib=enabled -Dplain-gl=enabled \
  $([ $OS = mac ] && echo -Dcocoa=enabled -Dcoreaudio=enabled -Dgl-cocoa=enabled -Dvideotoolbox-gl=enabled || echo -Dwasapi=enabled -Dd3d11=enabled -Dd3d-hwaccel=enabled)
S
# What goes into the app: libraries that can be replaced, and the two tools. Each finds the others beside it.
step media <<'S'
: "${OUT:?}"; rm -rf "$OUT"; mkdir -p "$OUT"
if [ $OS = mac ]; then
  for f in mpv.2 avcodec.63 avfilter.12 avformat.63 avutil.61 swresample.7 swscale.10 placebo.387 fribidi.0; do cp -L "$PRE/lib/lib$f.dylib" "$OUT/"; done
  cp "$PRE/bin/ffmpeg" "$PRE/bin/ffprobe" "$OUT/"; chmod u+w "$OUT"/*
  for f in "$OUT"/*; do
    case "$f" in *.dylib) install_name_tool -id "@loader_path/$(basename "$f")" "$f" ;; esac
    otool -L "$f" | awk 'NR>1 {print $1}' | { grep -E "^$PRE|^@rpath" || true; } | while read -r d; do install_name_tool -change "$d" "@loader_path/$(basename "$d")" "$f"; done
    otool -l "$f" | awk '/LC_RPATH/{r=1} r&&/ path /{print $2; r=0}' | while read -r r; do install_name_tool -delete_rpath "$r" "$f"; done
    strip -x "$f"; codesign --force -s - "$f"
  done
  if otool -L "$OUT"/* | grep -vE ":$|@loader_path|/usr/lib/|/System/Library/"; then echo "needs something that isn't there"; exit 1; fi
else
  cp "$PRE"/bin/*.dll "$PRE"/bin/ffmpeg.exe "$PRE"/bin/ffprobe.exe "$OUT/"
fi
# The paths it was built in are inside: work in a folder that names nobody.
if LC_ALL=C grep -lai "$(id -un)" "$OUT"/*; then echo "your user name is inside"; exit 1; fi
S
mkdir -p "$OUT/licences"
while read -r name file; do cp "$BLD/$name/$file" "$OUT/licences/$name $(basename "$file")"; done <<'L'
ffmpeg COPYING.LGPLv2.1
ffmpeg LICENSE.md
mpv LICENSE.LGPL
mpv Copyright
libplacebo LICENSE
fribidi COPYING
libass COPYING
freetype LICENSE.TXT
freetype docs/FTL.TXT
harfbuzz COPYING
dav1d COPYING
L
echo "built: $OUT"
