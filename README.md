# Pulse for Claude Code: a live progress widget for Windows

**Pulse** is a small floating card that shows what every Claude Code session on your PC is doing right now. It covers sessions in the terminal, in your editor and in the Claude desktop app, and it pops up when one of them needs you. It shows:

- the plan step it's on;
- the tool it's running;
- how long the turn has taken;
- context use, tokens and files changed;
- subagents;
- your plan usage limits.

When nothing is running, it turns into a dashboard of your Claude Code activity.

![Pulse card showing a Claude Code session on step 3 of 5, with plan, activity and subagents](docs/images/card-large.png)

It runs locally and needs no setup. Pulse reads the files Claude Code already writes on your machine. It doesn't need an API key, a hook or a plugin to get started, and it never sends your prompts or code anywhere.

## Features

### Works now (v0.1)

- **Every session, one card.** Pulse finds Claude Code sessions from the terminal (`claude`), IDE extensions and the Claude desktop app. Each one is labelled with where it runs.
- **Shift + scroll to switch sessions.** A horizontal scroll or the hover arrows work too. With several sessions, an overview page lists them all.
- **Follows what matters.** The card jumps to the session that needs your permission or just started working. It stays put once you've picked a page yourself.
- **Accurate progress.** Each plan step sits at its true fraction, and the marker lands exactly on the finish flag when the plan is done. Alternative styles are available from the right-click menu: segments, ring, step chips, thin line, percent, or none.
- **Resizable, adaptive layout.** Compact, Small, Medium and Large sizes each have their own layout. Drag any edge to resize.
- **Idle dashboard.** When no session runs, the card shows:
  - today's prompts, tool calls, active time, tokens, lines changed and API-equivalent cost;
  - 30-day activity and the hours you work most;
  - recent sessions, top projects and model mix;
  - your streak and plan usage with reset times.
- **Tray app and global hotkeys:**

  | Hotkey | Action |
  |---|---|
  | `Win+Alt+P` | Show or hide the card |
  | `Win+Alt+]` / `Win+Alt+[` | Next or previous session |
  | `Win+Alt+O` | Cycle the window mode |
  | `Win+Alt+Space` | Peek: bring the card over everything for 5 seconds |

- **Window modes.** Use the toolbar, the tray menu or the hotkey to switch between:
  - **always on top**;
  - **a normal window** that other windows can cover;
  - **a desktop widget** under all windows, which stays visible when you press Win+D to show the desktop.
- **Smart behaviour.** Each of these can be switched off in Settings:
  - it moves out of the way when your text cursor goes under it, and comes back afterwards;
  - it steps behind fullscreen games, videos and presentations;
  - it pops over everything for a few seconds when a session needs you, unless Do Not Disturb is on;
  - holding **Ctrl** over it makes it see-through and click-through;
  - it dims when idle and snaps to screen edges while you drag it.
- **Optional instant alerts for terminal sessions.** Settings › Data sources can add a small hook to Claude Code's settings, after saving a backup. It reports permission prompts the moment they happen, and the same button takes it out again.
- **Settings window and visual layout editor.** Open it from the tray, or from the card's right-click menu. For each size (Compact, Small, Medium and Large), pick the header parts, rows, columns and components it shows. A live preview shows the result, and the card updates as you edit. Hide the progress style and that row disappears. Presets give a quick start: Default, Minimal, Focus, Info only and Dashboard.
- **Light, dark or system theme.** You can also set an accent colour, opacity, size and how much animation you want.

### Coming next

- **Code signing,** and a `winget` package.

| Small | Idle dashboard (light) |
|---|---|
| ![Small card](docs/images/card-small.png) | ![Idle dashboard with activity, busy hours, usage and recent sessions](docs/images/idle-light.png) |

## Install

1. Download `claude-pulse.exe` from the [latest release](https://github.com/rafiferdos/claude-code-pulse/releases/latest).
2. Put it somewhere permanent, for example `%LOCALAPPDATA%\Programs\ClaudePulse\`, and run it.

A tray icon appears, and the card shows up when a working session goes into the background. Pulse starts with Windows by default; turn that off in Settings › General. To uninstall, quit Pulse from its tray menu and delete the file.

The exe isn't code-signed yet, so Windows SmartScreen may warn the first time you run it. Choose **More info › Run anyway**, or build it yourself from source. It needs Windows 10 or 11 (x64).

## How it works

Pulse reads these sources, all on your PC:

| Source | Used for |
|---|---|
| `~/.claude/sessions/*.json` | Which Claude Code sessions are running, and where |
| `~/.claude/projects/**/*.jsonl` | Plan steps, tool calls, timings, tokens and context, read incrementally. Only tool names and file *base names* are shown. |
| Claude desktop app session records | Titles and "needs your input" state for desktop sessions |
| Claude Code hook records (optional) | Instant permission alerts for terminal sessions |
| Your Claude login | Plan usage limits, polled every few minutes. You can switch this off. |

History statistics are computed in a low-priority background thread and cached in `%APPDATA%\ClaudePulse`.

## FAQ

**How do I see Claude Code progress while the terminal is minimized?**
Run Pulse. When you switch away from a window where Claude Code is working, the card appears after a few seconds and shows the live step, tool and elapsed time.

**Can it show my Claude usage limits?**
Yes. The 5-hour and weekly limits appear with their reset times, on the idle dashboard and as an optional component on the live card.

**Does it work with the Claude desktop app?**
Yes. Desktop-app sessions are detected next to terminal ones and marked with a window icon.

**Does it use tokens or call the model?**
No. Pulse only reads local files. The one network call is the optional usage-limit check.

## Build from source

```sh
git clone https://github.com/rafiferdos/claude-code-pulse
cd claude-code-pulse
cargo build --release
# target/release/claude-pulse.exe
```

To try it with made-up sessions, set `PULSE_FIXTURE=demo` (or `idle`) and run `claude-pulse.exe --card --asked`.

## Credits

Pulse grew out of a progress card built for [Claude Code Taskbar Expanded](https://github.com/Abhisek571/Claude-Code-Taskbar-Expanded), itself based on [Claude Code Usage Monitor](https://github.com/CodeZeno/Claude-Code-Usage-Monitor) by Code Zeno (MIT). Its build setup and parts of the native window code come from there. Icons are from [Lucide](https://lucide.dev).

Pulse is not affiliated with Anthropic. Claude and Claude Code are trademarks of Anthropic.

## License

MIT
