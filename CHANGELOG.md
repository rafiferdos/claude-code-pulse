# Changelog

## 0.1.1 (2026-12-04)

- The title shows the session's own name when there's no plan, instead of repeating the current tool.
- The optional hook runs asynchronously, so Claude Code never waits for it.
- The Acrylic and Mica background options are hidden from Settings: they didn't show through on the card yet.

## 0.1.0 (2026-12-04)

First release.

- **Session detection.** Live progress for every Claude Code session on Windows, from the terminal, editor extensions and the Claude desktop app.
- **Moving between sessions.** Shift + scroll, a horizontal scroll or the hover arrows switch sessions. An overview page lists them all, and the card follows the session that needs you.
- **Progress line.** Steps sit at their exact positions. Choose from seven progress styles, or hide the row.
- **Layouts.** The card has four size tiers, each with its own layout, and an idle dashboard (usage limits, activity, busy hours, recent sessions, projects, models, streak) for when nothing runs.
- **Settings window.** Includes a visual layout editor with a live preview, and the card reloads changes instantly.
- **Window modes:**
  - always on top;
  - a normal window;
  - a desktop widget that stays visible under Show Desktop.
- **Smart behaviour:**
  - dodges your text cursor;
  - steps behind fullscreen apps;
  - pops over when a session needs you, and respects Do Not Disturb;
  - Ctrl + hover makes it see-through and click-through;
  - dims when idle;
  - snaps to screen edges.
- **Tray app and hotkeys.** Global hotkeys: Win+Alt+P, Win+Alt+] and [, Win+Alt+O, and Win+Alt+Space.
- **Optional hook.** An opt-in Claude Code hook gives instant permission alerts from terminal sessions. It backs up your settings first and removes cleanly.
