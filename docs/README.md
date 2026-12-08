# Docs index (read one file, not the code)

| Job | Read |
|---|---|
| Change how something looks (colour, type, spacing, elements) | `../DESIGN.md` (full), `ui-conventions.md` (short rules + pitfalls) |
| Change how something moves | `../MOTION.md` (full), digest in `ui-conventions.md` |
| Touch tracking / script generation | `tracking-engine.md` (tests: `model-tests-results.md`, `base-angle-results.md`) |
| Touch a Studio step or its UI flow | `studio-workflow.md` |
| Build, test, move commits around | `dev-workflow.md` |

Rules: values live in `design/galaxy.css` and `design/motion.css` (the app and the boards share them). Keep each doc under ~4 KB.
Status tags: **[main]** verified in code on `main`; **[notes]** from project notes, branches not in this repo (`studio-r13`, `contact-tracking` live on Tim's Mac) so re-verify before relying on it.
