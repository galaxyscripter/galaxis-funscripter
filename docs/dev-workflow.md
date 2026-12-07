# Dev workflow [notes]

- Stack: Electron + React + TS, Rust engine (`engine/`, `npm run engine`). Dev: `npm run dev`. Tests: `npm test`, core `cargo test` (~5 s).
- Cloud container has cargo + npm (`npm ci --ignore-scripts`) and ffmpeg; Tim's Mac device shell has no Rust. Move work via `git bundle`
  (save under `/mnt/project-files/xfer/`, `device_commit_files`, `git fetch <bundle> branch:branch` on his repo). Land work on a branch;
  other threads commit to main. Measurement tests need `/opt/homebrew/bin/ffmpeg` (Mac only; shim in cloud).
- Real app in cloud: `npm ci`, `node node_modules/electron/install.js`, `npm run engine`, `npx electron-vite build`, Playwright `_electron.launch`
  under `xvfb-run` with `GALAXY_USER_DATA`, `GALAXY_OPEN`, `GALAXY_CONNECT=simulated`. libmpv unusable on Linux: needs an uncommitted fake player.
  Light theme: set via `window.galaxy.settings.set`, not the html class.
- Avoid Remote Control on Tim's Mac (draws his plan). Ask before pushes/PRs to Tim's repo. Licence GPL-3.0.
- Token rule (Tim): read these docs first; don't re-read CLAUDE.md/code or take screenshots unless the doc is missing the fact. Bug fixes on Sonnet.
