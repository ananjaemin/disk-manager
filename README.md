# disk-manager

Finds what fills a developer Mac, explains each item, and deletes only what you confirm.

Cleaning tools know which folders are caches. They do not know that a worktree still has an
unpushed commit, that a bot depends on an old emulator, or that a 13 GB folder would free only
3 GB because the rest is shared. disk-manager checks those things before it offers anything.

There are three ways to use it: a Mac app with a menu bar item, a coding agent, or a terminal. All of
them run the same engine, so the same checks stand before every delete.

## What it looks at

| Kind | Marked ready when |
|---|---|
| Caches (Gradle, Xcode, npm, pnpm, Bun, uv, CocoaPods and more) | nothing has it open and it was not used today |
| Git worktrees | clean, merged, idle, and not open in any program or agent |
| iOS simulators and Android emulators | unused for 30 days and not named in your scripts |
| Simulator runtimes | nothing runs or uses them |
| Hugging Face models | never: always asks |

Main checkouts, Docker data and personal folders are never offered.

## Use

Needs macOS, and Rust to build it. The result is one file of about 1 MB.

    cargo build --release --manifest-path engine/Cargo.toml
    cp engine/target/release/disk-manager ~/.local/bin/

    disk-manager scan                    # measure and explain; deletes nothing
    disk-manager show worktree-1a2b3c    # everything known about one item
    disk-manager clean <plan> <id>...    # check again, ask, delete
    disk-manager log <text>              # what was deleted and how to get it back

To let an agent run it, point the agent at `skills/disk-manager/SKILL.md`.

## Sizes

macOS files can share disk blocks, so a folder's size is not what deleting it frees. A range such as
`2.8G to 13G` means at least 2.8 GB is freed, and up to 13 GB if everything sharing it goes too.

## The Mac app

    app/install.sh            # builds it, puts it in /Applications, starts the menu bar item at login
    app/install.sh --no-login # the same without the login part

Needs macOS 14 and Xcode to build. The app is signed for your own Mac only. When you first open it, macOS
asks whether it may read folders such as Documents, and asks again after an update. Answer right away: other
programs can be kept waiting for those folders until you do.

- The window shows what can go, true to size. Closing it ends it, which gives its memory (about 45 MB)
  back.
- The menu bar item shows the free space. It is a separate program without SwiftUI: about 15 MB, and
  no measurable processor time while idle.
- Other Macs from `hosts` in the settings below appear in the sidebar, reached over SSH with your own keys.
  Copy the engine there once, and again after an update:
  `scp engine/target/release/disk-manager mini.local:.local/bin/`
- Six themes, light and dark, in English and Korean.

Sizes in the app count gigabytes like System Settings does (1000³ bytes). The command line uses 1024³.

## AI opinions

An AI can say in a sentence what an item was for and whether it can probably go. Its answer is marked as an
opinion. It changes no verdict, ticks nothing and deletes nothing. It is off until you name one in the settings:

```json
"ai": { "url": "https://api.example.com/v1/chat/completions", "model": "some-model", "keyFile": "~/.config/disk-manager/ai-key" }
```

Any address that ends in `/chat/completions` (OpenAI's format) or `/messages` (Anthropic's) works, also one on this
Mac such as Ollama. `keyFile` holds only the key and can be left out.

- **Sent:** names, paths, titles of commits, pull requests and agent sessions, names of unsaved files, and the
  reasons for the verdict. What is in a file is never sent.
- Answers are remembered for two weeks. Only items that are new or changed are asked about again.
- In the terminal: `disk-manager advise --language Korean`.

## What it costs

The engine runs when asked and exits, so nothing stays in memory. On a Mac with 63 items in 71 folders
a scan reads everything once. After that, macOS tells it what changed: a scan with little new takes
about 4 seconds, 2 to 3 seconds of processor time and 10 MB of memory. Asking GitHub about a pull request
starts `gh`, which briefly needs about 60 MB of its own.

- Only folders that changed are read again. One that is in use, or was used today, keeps the size from
  its last look, because it is not offered anyway. `sizeAsOf` says when that was.
- `--background` uses the efficiency cores and gives way to all other work.
- `--fresh` forgets what is remembered.

The second look before a delete never uses remembered answers.

## Safety

- `scan` never deletes. `clean` takes a plan less than a day old and the exact items in it.
- Right before each delete the item is checked again. If it is in use or changed, it is skipped.
- If a check that protects your work cannot run, the item is not deleted.
- Unsaved work needs `--discard`, one item at a time, and is backed up first to
  `~/.local/state/disk-manager/backups`.
- Worktrees are removed through git, so branches stay. Commits on no branch, such as amended ones,
  are kept under `refs/disk-manager/`.
- A worktree whose submodules were ever fetched, or hold files, is never deleted: their work may exist
  nowhere else.
- Build folders count as rebuildable, but signing keys and git checkouts inside them are found, shown and
  backed up. A folder with another disk mounted in it is never deleted.
- Stopping the program stops the delete. On another Mac (`--host`) a delete that has begun may go on.
- Every delete is logged with what the item was and how to restore it.

macOS shows open files only for your own user. A program running as root is noticed only when the
folder is in its command line.

Nothing leaves your Mac except pull request lookups through your own `gh`, and what an AI is told if you
set one up.

## Settings

`~/.config/disk-manager/config.json`, all optional:

```json
{
  "repoRoots": ["~/Developer"],
  "referenceRoots": ["~/scripts"],
  "protect": ["~/Developer/keep-this"],
  "idleDays": { "worktree": 3, "device": 30, "runtime": 60 },
  "hosts": { "mini": { "ssh": "mini.local", "command": "~/.local/bin/disk-manager" } }
}
```

`referenceRoots` are searched for the names of simulators, emulators and models, so something a
script still uses is not offered as unused. With `hosts`, add `--host mini` to run on that Mac.

## Develop

    cd engine
    cargo test
    cargo clippy --all-targets
    cargo run --release --example costs    # what each part of a scan costs on this Mac

    cd app
    swift test                             # needs the engine built with --release
    "build/Disk Manager.app/Contents/MacOS/DiskManager" --snapshot <folder>    # draws every page

For `--snapshot`, set `DISK_MANAGER_REPO` to this folder. `design/themes.json` holds the colors.
