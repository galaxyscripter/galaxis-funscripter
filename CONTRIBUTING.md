# Contributing

Thanks for helping. Galaxis Funscripter is free software under the [GNU GPL v3](LICENSE); what you contribute is published under
the same licence.

- **Bugs and ideas:** open an issue. For a bug, paste Settings > About > Copy diagnostics, after taking out file names you don't
  want others to see. Please don't attach videos.
- **Code:** open a pull request against `main`. Keep it to one change, and say what you tried it with (Mac, device, video).
  [BUILDING.md](BUILDING.md) shows how to build and test; `npm test` should pass.
- **The interface** follows [DESIGN.md](DESIGN.md) and [MOTION.md](MOTION.md). Please read them before changing how something looks
  or moves.
- **Safety comes first.** This program moves a machine that touches people. A change must never let the device go past the safety
  limits set under Device > Advanced, and STOP must always work.
