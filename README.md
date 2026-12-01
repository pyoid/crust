<div align="center">

<img src="resources/crust-logo.svg" alt="Crust logo: a golden pie with one slice cut, on a deep teal tile" width="112">

# Crust

**A fast, native desktop app for the [pi](https://github.com/earendil-works/pi) coding agent, built for Windows.**
Everything is a plugin, and pi can change any of it while you work.

[![Stars](https://img.shields.io/github/stars/pyoid/crust?style=flat&logo=github&color=7ea8ff)](https://github.com/pyoid/crust/stargazers)
[![Release](https://img.shields.io/github/v/release/pyoid/crust?style=flat&color=7ea8ff)](https://github.com/pyoid/crust/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/pyoid/crust/total?style=flat&color=7ea8ff)](https://github.com/pyoid/crust/releases)
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4?style=flat&logo=windows)](https://github.com/pyoid/crust/releases/latest)
[![Rust](https://img.shields.io/badge/built%20with-Rust%20%2B%20GPUI-b7410e?style=flat&logo=rust)](https://github.com/zed-industries/zed/tree/main/crates/gpui)
[![License](https://img.shields.io/github/license/pyoid/crust?style=flat)](LICENSE)
[![Vibecoded](https://img.shields.io/badge/100%25-vibecoded-ff69b4?style=flat)](#vibecoded)

[Download](https://github.com/pyoid/crust/releases/latest) · [How it works](#how-it-works) · [Plugins](docs/PLUGINS.md) · [Report a bug](https://github.com/pyoid/crust/issues/new)

<img src="docs/screenshots/theme-crust-dark.png" alt="Crust with a chat open in the dark theme" width="900">

</div>

> [!IMPORTANT]
> <a id="vibecoded"></a>**This whole project was vibecoded.** Every line was written by an AI (Claude Opus 5.5 in Claude Code) with a human pointing at what to build and what looked wrong. It is tested by running it, not by line-by-line review from a Rust or Windows expert. Treat it as an experimental build and please report what breaks.

## Why Crust

- **Native and quick.** Rust and GPUI (the UI engine behind Zed), drawn on the GPU. No Electron, no web view, no console windows.
- **pi underneath, unchanged.** Your sign-ins, sessions, extensions and skills are pi's own, so the terminal and the app share everything.
- **Everything is a plugin.** Themes, settings, the agent's extra powers, chat gateways. All of it is data or a plugin, and pi can edit it while it works. The app applies changes the moment a file is saved.
- **Pick how much pi does.** Classic pi as it ships, Everyday pi with planning and a task list, or Agentic pi with subagents.
- **You stay in control.** Permission modes from "ask before every change" to "auto", where a model of your choice waves safe steps through.
- **Charcoal and gold, with a little charm.** Calm enough to keep open all day, warm enough that you like opening it. See [BRAND-AND-DESIGN.md](BRAND-AND-DESIGN.md).

## Themes

Seventeen built-in themes, light and dark, with text contrast checked against WCAG (4.5:1). Ask pi for a new one in any chat ("make me an Ocean theme") and it shows up in Settings instantly.

<table>
  <tr>
    <td><img src="docs/screenshots/theme-crust-dark.png" alt="Crust Dark"><p align="center">Crust Dark</p></td>
    <td><img src="docs/screenshots/theme-crust-light.png" alt="Crust Light"><p align="center">Crust Light</p></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/theme-catppuccin-macchiato.png" alt="Catppuccin Macchiato"><p align="center">Catppuccin Macchiato</p></td>
    <td><img src="docs/screenshots/theme-gruvbox-dark.png" alt="Gruvbox Dark"><p align="center">Gruvbox Dark</p></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/theme-solarized-dark.png" alt="Solarized Dark"><p align="center">Solarized Dark</p></td>
    <td><img src="docs/screenshots/theme-ayu-light.png" alt="Ayu Light"><p align="center">Ayu Light</p></td>
  </tr>
</table>

Also included are Catppuccin Latte, Frappé and Mocha, Nord, Gruvbox Light, Tokyo Night, Rosé Pine and Rosé Pine Dawn, Solarized Light, Dracula and Ayu Dark.

## Features

### Pick your pi

<img src="docs/screenshots/experience.png" alt="Choosing between Classic, Everyday and Agentic pi" width="900">

| | Classic pi | Everyday pi | Agentic pi |
|---|---|---|---|
| **What it is** | pi exactly as it ships | Plan first, then watch it get done | Everyday, plus a team of subagents |
| **What you'll see** | Answers and tool steps, nothing else | A Build \| Plan switch in the composer; plans arrive as a card with **Implement plan**, **Keep planning**, copy and save to `.crust/plans`; a live task list with progress; a goal banner (`/goal`) | Subagent cards working side by side with status, time, tokens and their last step, each opening its own session; **autopilot** keeps going until the goal is met |
| **Try** | "Fix the failing test in src/parser.rs" | "Plan adding dark mode to settings" | "Use subagents to map the auth, billing and email code" |
| **Trade-off** | No plan card, goal or task list | Slightly longer prompt | More tokens, extra pi processes |

Pick it during onboarding, at the top of Settings, from the experience chip in the composer, from Ctrl+K, or just ask pi to switch. A separate **verbosity** setting decides how much of each run you see: everything, a balanced one line per step, or just the conversation.

### Permissions

<img src="docs/screenshots/permissions.png" alt="The permission menu in the composer" width="900">

| Mode | What happens |
|---|---|
| **Ask before changes** | pi asks before it edits a file or runs a command |
| **Accept edits** | File edits run, commands ask first |
| **Auto** | Read-only steps run. A model you pick judges every other call and asks you only about risky ones |
| **Plan** | pi reads and plans, and changes nothing |
| **Full access** | Everything runs, like plain pi |

Shift+Tab cycles modes, Claude Code style. Read-only commands (`ls`, `git status`, `grep`, ...) never need a prompt.

### Context, limits and the Overview

<img src="docs/screenshots/context.png" alt="The context popover with plan usage limits, and the Overview panel" width="900">

The ring by the send button opens your context window, your plan's usage limits (with when they reset) and what this chat has used. The **Overview** panel on the right keeps the same at a glance, plus the workspace, the live task list and the files changed. Pick which sections it shows with **Customize**.

### A model picker that makes sense

<img src="docs/screenshots/models.png" alt="The model picker with search and a thinking level control" width="900">

### Find anything with Ctrl+K

<img src="docs/screenshots/palette.png" alt="The Ctrl+K palette searching themes and settings" width="900">

One box for sessions, workspaces, actions, settings, permission modes and themes, with full-text search across every message as the fallback. Ctrl+/ lists every shortcut.

### Git, without leaving the chat

| | |
|---|---|
| **Changes panel** | Everything changed in the project, or just **Last turn**: what pi did since your last message |
| **Review** | Hover a diff line and press **+** to comment on it. Comments gather as chips above the composer and go out with your next message, quoting the file, line and code |
| **Branches** | Click the branch name to switch to another or create one |
| **Commit** | Write the message yourself or let pi write it from the diff. One button commits, **commit & push**, or **commit, push & open a PR** (with the GitHub CLI); pull when you're behind |
| **Worktrees** | Start a new chat in its own `git worktree` on a fresh `crust/…` branch, so its changes stay apart from your checkout |
| **Checkpoints** | The files are snapshotted before every prompt. **Restore files to here** on any message puts them back (and can fork the chat there), and can be undone. Ignored files are never touched |

### A composer with powers

| | |
|---|---|
| **Queue and steer** | Messages sent while pi works wait in a queue you can edit or remove from; Ctrl+Enter, or ⚡ on a queued one, hands it to the running turn instead |
| **@ files** | Type `@` to mention any project file, fuzzy matched |
| **History** | ↑ and ↓ bring back earlier prompts |
| **Stash** | Ctrl+S puts the draft aside; bring it back from the composer later |
| **Find** | Ctrl+F finds and highlights text in the chat |
| **Build \| Plan** | Switch between doing and planning right in the composer, next to the experience and permission chips |
| **/btw** | Ask a side question in a copy of the session; the main chat is left alone |

### Terminal, editors and scripts

| | |
|---|---|
| **Terminal** | Ctrl+J opens a real terminal (PowerShell 7 when installed) below the chat, with tabs. Ctrl+Shift+A adds the selection to your message |
| **Open in** | Open the project in Zed, Cursor, VS Code, Windsurf, IntelliJ, Explorer or the terminal. Crust remembers your pick, and Ctrl+E opens it again |
| **Run** | Scripts from `package.json` (with your package manager), Cargo and Makefiles, plus your own in `.crust/actions.json`, run in a new terminal tab |

### A sidebar that keeps you posted

- **Status at a glance.** A spinner while pi works, amber when it waits on you, gold when a chat finished while you were elsewhere.
- **Pins and archive.** Pin chats to the top, archive the ones you're done with.
- **Notifications.** When Crust is in the background, Windows tells you when pi is done or needs you.

### And

- **Accounts the way pi does them.** Sign in with Claude Code, ChatGPT, GitHub Copilot, OpenRouter and more, or paste an API key for any provider. Usage limits are shown as rings and bars.
- **Chats name themselves.** After your first message the session's own model gives the chat a short title.
- **Gateways.** Talk to pi from Telegram, Discord or Slack. Every conversation is a real session in the sidebar, only people you allow get an answer, and permission questions come to the chat as yes or no.
- **Attach and dictate.** Drop files into the composer, or press the mic for Windows voice typing.
- **Chats without a folder.** Not everything needs a project.
- **Session tree, diff and file panels, message search, steering mid-run and compaction.**

## Install

1. Install [pi](https://github.com/earendil-works/pi) (it needs [Node.js](https://nodejs.org)): `npm install -g @earendil-works/pi-coding-agent`
2. Download `crust-*-windows-x86_64.zip` from [Releases](https://github.com/pyoid/crust/releases/latest), unzip it anywhere and run `crust.exe`.

Onboarding walks you through the look, connecting pi (it checks pi is installed, then you sign in), your pi experience, and bringing in the projects pi already knows from its session history. Everything can be skipped.

<img src="docs/screenshots/welcome.png" alt="The Crust welcome screen with the pie logo and three theme choices" width="900">

## How it works

```
┌──────────────────────── Crust (Rust, GPUI) ─────────────────────────┐
│  sidebar · chat · composer · palette · settings · onboarding             │
│                                                                          │
│   settings.json  ◄── watched, applied on save ──►  you, Settings, or pi  │
│   themes/*.json  ◄── watched ──────────────────►   pi's crust_theme │
└──────┬──────────────────────────┬──────────────────────────┬────────────┘
       │ JSON lines (RPC)          │ JSON lines               │ node
       ▼                           ▼                          ▼
  pi --mode rpc               app plugins                pi's own auth
  ├─ crust-agent.ts      (e.g. gateways:            (sign-in, keys,
  │   experiences, plan,       Telegram, Discord,         usage limits)
  │   /goal, todo_write,       Slack)
  │   subagents, permissions
  └─ pi-gpui-bridge.ts
      session tree, usage,
      chat titles, themes
```

- **One pi per chat.** Each open chat is its own `pi --mode rpc` process. The app sends prompts and draws pi's event stream.
- **The agent plugin** (`extensions/crust-agent.ts`) is loaded into every pi. It reads `settings.json` on each turn, so the experience, permission mode and auto-mode model take effect at once. It adds `/plan`, `/goal`, `todo_write` and `subagent`, and checks every tool call against the permission mode.
- **Settings are a file.** `settings.json` (comments allowed) is the source of truth. The Settings page, a text editor and pi itself all edit the same file, and the app applies each save live. pi is told where it is, so "switch to the light theme" just works.
- **App plugins** are any program that speaks JSON lines. They can add buttons, settings, live views, and drive sessions. The gateways plugin is one, so yours can be too. See [docs/PLUGINS.md](docs/PLUGINS.md).

## Build from source

You need Rust (pinned in `rust-toolchain.toml`) and the MSVC build tools.

```powershell
cargo build --release
.\target\release\crust.exe
```

To try a build without touching your real setup (its own settings, sessions and sign-ins, fresh onboarding):

```powershell
.\script\scratch.ps1 -Reset
```

Run the tests with `cargo test`.

## Credits

Crust started as a Windows fork of [Pi GPUI](https://github.com/bytesbay/pi-gpui) by Miroslaw Shpak and has since been rebuilt around its own design. It drives [pi](https://github.com/earendil-works/pi) and draws with [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui). Icons are [Lucide](https://lucide.dev) (ISC), brand logos come from [LobeHub Icons](https://github.com/lobehub/lobe-icons) and [Simple Icons](https://simpleicons.org) (CC0), and the code font is [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) (SIL OFL 1.1).

## License

MIT, see [LICENSE](LICENSE).
