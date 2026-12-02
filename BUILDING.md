# Building it yourself

You need Node 20 or newer and Rust. `bash scripts/setup-mac.sh` installs what is missing.

| Command | What it does |
| --- | --- |
| `npm run dev` | Builds the engine and opens the app with live reload |
| `npm test` | All tests |
| `npm run package` | `dist/Galaxis Funscripter.app`, an installer (.pkg) and a disk image (.dmg) |

`src/main` is the Electron main process, `src/renderer` the interface (React), `src/shared` what both use, `engine/core` the motion, script and
tracking engine in Rust, `engine/node` its bridge to Electron. [DESIGN.md](DESIGN.md) and [MOTION.md](MOTION.md) are the rules of the interface.

The packaged app contains its own mpv and ffmpeg, in `engine/media` (not in git). `scripts/build-media.sh` builds them from the source files in
`scripts/media-sources.txt`; in development, without them, what Homebrew has installed is used.
