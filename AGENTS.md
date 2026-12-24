# disk-manager

macOS only. `engine/` is a Rust program that runs on demand and exits. Low memory and processor use come
first, right after safety.

- Run `cargo test` and `cargo clippy --all-targets` in `engine/`, and `swift test` in `app/`, before you finish. Tests use real git worktrees and processes in a temp folder.
- A check that cannot run must never look like a check that passed. Use `must` for commands whose
  answer decides a delete, and `output` only when failure adds a doubt.
- Every delete goes through `clean` in `engine/src/clean.rs`, which looks at the item again first. That
  second look must not use anything remembered: `Sizes::Remembered` and `answers.json` are for scans.
- A remembered answer may make an item look less finished than it is, never more. The one exception is
  a commit found in the main branch, which is believed for a week.
- Before adding a program to run or a folder to read, measure it. Reading files is the main cost, so
  read less instead of faster. `scan` prints what each step cost.
- `app/` holds two programs. `Sources/Menu` runs all day: AppKit only, no SwiftUI, no plan in memory.
  Measure it with `footprint` after a change; it must stay under 30 MB. `Sources/Window` ends when closed.
- An AI's opinion is only shown. Never let it reach a verdict, a check box or `clean`, and never send it what
  is in a file. `engine/src/advise.rs` lists what goes out.
- An AI's key goes only to the server it was entered for, and never into an argument, a log or the config. `engine/src/ai.rs`
  saves and reads it with Apple's `security`, whose access to the keychain survives an update of this app.
- The app never decides what may be deleted and never deletes: it runs the engine, and passes `--confirmed`
  only from the button of the sheet that listed those items.
- Sentences are their own keys: `say!("…")` in the engine, `t("…")` in the app. Add the Korean to
  `app/Resources/ko.json`; `swift test` finds what is missing.
- Blockers stop a delete. Doubts are shown to a person. Add a new rule to a collector as one of them.
- This repository is meant to be public. Keep names of people, companies, hosts and private projects
  out of code, tests and docs. They belong in the user's config.
- A release needs the same new version in `app/Support/Window.plist`, `app/Support/Menu.plist` and `engine/Cargo.toml`.
  The window renews the menu bar program when the version differs. `app/release.sh` checks this and makes the DMG.
- The README is in four languages. Change `README.md` first, then the same place in `README.ko.md`, `README.zh-CN.md`
  and `README.ja.md`. `app/pictures.sh` draws their pictures from example data, never from a real Mac.
- The video at the top of the READMEs is an attachment on GitHub, not a file here. GitHub shows a player only for those.
