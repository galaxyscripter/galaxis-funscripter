# Third-party software

Contained, each as files of their own in `Contents/Resources/media` that you may replace (then sign the replaced file:
`codesign -f -s - <file>`), under LGPL-2.1-or-later: mpv 0.42.0 (built without its GPL parts; calls into its Mac window code and clipboard left out, the only change), FFmpeg 9.1
(no GPL or nonfree parts), libplacebo 7.387.0, fribidi 1.0.18. Their source, with the script that builds them, is beside the
download. In them: libass 0.17.5 (ISC), FreeType 2.15.0 (FTL), HarfBuzz 15.2.0 (MIT), dav1d 1.5.5 (BSD-2-Clause), code made by glad 2.0.8
(MIT; Khronos specifications Apache-2.0), fast_float 8.0.0 (MIT, Apache-2.0 or Boost). Portions of this software are copyright
The FreeType Project (www.freetype.org). All rights reserved.

Contained: Electron and Chromium (MIT, BSD and others; with Chromium's own FFmpeg library,
LGPL-2.1-or-later, unchanged, a file of its own that can be replaced, source at github.com/electron/electron), React (MIT), Kode Mono and
Nunito Sans (SIL Open Font License 1.1), SQLite (public domain), and Rust crates under MIT, Apache-2.0, MPL-2.0 or similar: serde,
serialport, rusqlite, walkdir, notify, napi, libloading, objc2. Their texts are in the Licences folder inside the program.

serialport is under MPL-2.0 and used unchanged; its source is at crates.io/crates/serialport.

The geometry of the SR6 (how far it moves and where it turns) follows an open emulator under the MIT licence (looked at; no code was copied).
