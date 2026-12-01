# Building it yourself

You need Node 20 or newer and Rust. `bash scripts/setup-mac.sh` installs what is missing.

| Command | What it does |
| --- | --- |
| `npm run dev` | Builds the engine and opens the app with live reload |
| `npm test` | All tests |
| `npm run package` | `dist/Galaxis Funscriptor.app` and a zip of it |

`src/main` is the Electron main process, `src/renderer` the interface (React), `src/shared` what both use, `engine/core` the motion, script and
tracking engine in Rust, `engine/node` its bridge to Electron. [DESIGN.md](DESIGN.md) and [MOTION.md](MOTION.md) are the rules of the interface.
