<div align="center">

<img src="docs/images/icon.png" width="128" height="128" alt="">

# Disk Manager

**Find what fills your developer Mac, see why it is there, and delete it only after you say so.**

<b>English</b> · <a href="README.ko.md">한국어</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.ja.md">日本語</a>

[![License: MIT](https://img.shields.io/badge/license-MIT-0b63ce?style=flat-square)](LICENSE)
![macOS 14+](https://img.shields.io/badge/macOS-14%2B-0a7890?style=flat-square&logo=apple&logoColor=white)
![Rust](https://img.shields.io/badge/engine-Rust-5a54d0?style=flat-square&logo=rust&logoColor=white)
![Swift](https://img.shields.io/badge/app-Swift-b45c06?style=flat-square&logo=swift&logoColor=white)

</div>

https://github.com/user-attachments/assets/ee785fc4-6687-4b1f-a9b2-e8a96e280259

Cleaning tools know which folders are caches. They do not know that a worktree still holds an unpushed commit, that a
script depends on an old emulator, or that deleting a 13 GB folder would free only 3 GB because the rest is shared.

Disk Manager checks those things **before** it offers anything.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.en.webp">
  <img src="docs/images/hero-light.en.webp" alt="The Disk Manager window and its menu bar panel" width="1000">
</picture>

## Highlights

- **Made for developers.** Git worktrees, Xcode and Gradle builds, simulators, emulators, package caches and AI models.
- **Explains each item.** What it is, who uses it, when it was last touched, what a delete takes, and how to get it back.
- **Careful.** Looks again right before every delete, backs up unsaved work, and keeps a log.
- **Honest sizes.** Counts only what a delete surely frees, not blocks shared with other folders.
- **Light.** The menu bar item uses about 15 MB and no measurable processor time while idle.
- **All your Macs.** Sees and cleans the others over SSH. No account, no server.
- **Optional AI opinions.** One sentence about what an item was for. It never decides.

## Install

You need macOS 14 or newer, on Apple silicon or Intel.

1. Download the **DMG** from the [latest release](https://github.com/ananjaemin/disk-manager/releases/latest).
2. Open it and drag **Disk Manager** to Applications.
3. Open the app. macOS says that it cannot check who made it. Close that message.
4. Go to **System Settings > Privacy & Security**, scroll down, and click **Open Anyway**. Then click **Open**.

Steps 3 and 4 are needed because the app is not signed with a paid Apple developer account. Apple explains them
[here](https://support.apple.com/en-us/102445). If you would rather not, [build it yourself](#build-it-yourself).

> [!IMPORTANT]
> macOS then asks whether the app may read folders such as Documents, and may ask again after an update. Answer right
> away: until you do, other programs can be kept waiting for those folders.

The first check reads every folder and takes several minutes. Later ones take seconds. To have the menu bar item after
every restart, turn on **Open at login** in the app's settings. To update, download the new DMG and replace the app.

### Build it yourself

This needs [Xcode](https://developer.apple.com/xcode/) and [Rust](https://rustup.rs), and skips steps 3 and 4:

```sh
git clone https://github.com/ananjaemin/disk-manager.git
cd disk-manager
app/install.sh
```

It puts Disk Manager in `/Applications` and starts its menu bar item at login. Use `--no-login` to leave that out. Run it
again to update.

## What it looks at

| | Marked “safe to delete” when |
|---|---|
| **Git worktrees** | clean, merged, idle, and not open in any program, container or coding agent |
| **Caches and builds**: Xcode, Gradle, npm, pnpm, Yarn, Bun, uv, pip, Go, Cargo, CocoaPods, SwiftPM, Homebrew, Playwright, Cypress | nothing has it open and it was not used in the last day |
| **iOS simulators, Android emulators** | unused for 30 days and not named in your scripts |
| **Simulator runtimes** | nothing runs or uses them |
| **Hugging Face models** | never: always asks |

Everything else needs a look, with the reasons, or is in use and left alone. Main checkouts, Docker data and personal
folders are never offered.

## Nothing goes without your yes

<table>
<tr>
<td width="50%" align="center" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/confirm-discard-dark.en.webp"><img src="docs/images/confirm-discard-light.en.webp" alt="The question before a delete, listing unsaved files" width="380"></picture></td>
<td width="50%" align="center" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/opinion-dark.en.webp"><img src="docs/images/opinion-light.en.webp" alt="The details of one item with an AI opinion" width="380"></picture></td>
</tr>
<tr>
<td valign="top"><b>One last question</b><br>It lists exactly what goes and what it costs you. Unsaved work is backed up first.</td>
<td valign="top"><b>Facts first, opinion apart</b><br>Checked facts decide. What an AI thinks is marked as an opinion and changes nothing.</td>
</tr>
</table>

- Every item is checked again right before it is deleted. If it is in use or has changed, it is left alone.
- If a check that protects your work cannot run, the item is not deleted.
- Unsaved files are backed up to `~/.local/state/disk-manager/backups`, and the backup is tested, before a worktree goes.
- Branches stay. Commits that are on no branch are kept under `refs/disk-manager/`.
- Signing keys and git checkouts hidden in build folders are found and shown.
- Worktrees with submodules, with another worktree inside, or with a mounted disk inside are never deleted.
- The log says what was deleted, when, and how to get it back.

Deleted items do not go to the Trash. macOS shows open files only of your own user, so a program that runs as root is
noticed only when the folder is in its command line.

## Light on your Mac

Measured on an M1 Max with 63 items in 71 folders:

| | Time | Processor time | Memory |
|---|---|---|---|
| A usual check | about 4 s | 2 to 3 s | 10 MB |
| Menu bar item, idle | – | under 0.01 s per minute | 14 MB |
| Window, while open | – | 0.01 s per minute | about 45 MB |

The engine runs when asked and exits. It asks macOS what changed and reads only that. Closing the window gives its memory
back. Asking GitHub about a pull request starts `gh`, which briefly needs about 60 MB of its own.

## Your other Macs

Copy the engine out of the app to the other Mac once, and again after an update:

```sh
scp "/Applications/Disk Manager.app/Contents/Helpers/disk-manager" mini.local:.local/bin/
```

Then add it under `hosts` in the [settings](#settings). It appears in the sidebar and in the menu bar. Everything goes
through your own SSH keys, and each Mac checks its own items before a delete.

## AI opinions

Off until you connect one: **Settings > AI opinions > Connect…**. Choose Anthropic, OpenAI, Ollama or another server, paste
your key, choose a model, and the app tries it out before it saves anything. Ollama runs on your Mac and
needs no key; only its models with “cloud” in their name send anything away.

- **Sent:** names, paths, titles of commits, pull requests and agent sessions, names of unsaved files, and the reasons for
  the verdict. **Never** what is in a file.
- An opinion changes no verdict, ticks nothing and deletes nothing.
- Answers are remembered for two weeks, so only new or changed items are asked about. Your own account pays for them.
- **Your key** is kept in the macOS keychain and goes only to the server it was entered for. Programs that run as you can
  read it there, as with a key in a file, but it lies encrypted on the disk.
- Another server needs OpenAI's format (an address that ends in `/chat/completions`) or Anthropic's (`/messages`). Without
  the app, write `ai` into the [settings](#settings) yourself; `keyFile` then names a file that holds only the key.

Apart from this and pull request lookups through your own `gh`, nothing leaves your Mac.

## Terminal and coding agents

The command line is inside the app. Link it to a folder in your `PATH`:

```sh
ln -s "/Applications/Disk Manager.app/Contents/Helpers/disk-manager" ~/.local/bin/

disk-manager scan                    # look and explain; deletes nothing
disk-manager show worktree-1a2b3c    # everything known about one item
disk-manager clean <plan> <id>...    # check again, ask, delete
disk-manager log <text>              # what was deleted and how to get it back
```

Add `--json` for programs and `--host mini` for another Mac. To let a coding agent do the explaining, point it at
[`skills/disk-manager/SKILL.md`](skills/disk-manager/SKILL.md). Sizes here count 1024³ bytes; the app counts 1000³ like
System Settings.

## Settings

`~/.config/disk-manager/config.json`. Everything is optional:

```json
{
  "repoRoots": ["~/Developer"],
  "referenceRoots": ["~/scripts"],
  "protect": ["~/Developer/keep-this"],
  "idleDays": { "worktree": 3, "device": 30, "runtime": 60 },
  "hosts": { "mini": { "ssh": "mini.local", "command": "~/.local/bin/disk-manager" } },
  "ai": {
    "url": "https://api.example.com/v1/chat/completions",
    "model": "some-model",
    "keyFile": "~/.config/disk-manager/ai-key"
  }
}
```

| | |
|---|---|
| `repoRoots` | folders to search for git repositories |
| `referenceRoots` | folders with scripts. A simulator, emulator or model that is named there is not offered as unused |
| `protect` | never offered, nor anything inside |
| `idleDays` | how long something must be unused |

## Themes

Six of them, each light and dark. The app speaks English and Korean.

<img src="docs/images/themes.webp" alt="The six themes: Sky, Sea, Lilac, Dusk, Citrus, Graphite" width="1000">

## Uninstall

Turn off “Open at login” in the app's settings, quit the menu bar item, and move the app to the Trash. Settings are in
`~/.config/disk-manager`, the log and backups in `~/.local/state/disk-manager`.

## Develop

```sh
cd engine && cargo test && cargo clippy --all-targets
cd app && swift test        # needs the engine built with --release
app/pictures.sh             # draws the pictures on this page
app/release.sh              # makes the DMG
```

`engine/` is the Rust program that looks, checks and deletes. `app/` holds the window (SwiftUI) and the menu bar item
(AppKit). [`AGENTS.md`](AGENTS.md) has the rules that keep deletes safe. Bug reports and pull requests are welcome.

## License

[MIT](LICENSE). The licenses of the libraries in the app are listed in its settings.
