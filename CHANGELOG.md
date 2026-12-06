# Changelog

## 0.3.0 (2026-12-06)

- Liquid Glass skin (Settings › Card › Skin): the card bends and blurs the desktop behind it, with a lit rim, on the body and on panels, chips, buttons, the toolbar and the views popover. Quality Off paints frosted glass instead; Low refreshes the copy when the card moves and every 5 s, High twice a second. Refraction sets how far edges bend. While glass is on, Pulse is hidden from screenshots, recordings and screen sharing (Windows' exclude-from-capture flag), so it doesn't refract itself. The shader follows rust-glass (see THIRD_PARTY_NOTICES.md).
- Smarter Auto layout: every section gets a relevance score from what changed lately, how big it is and how much it usually matters. The leader changes only after 4 s and a clear margin, so layouts stop flickering, and what's changing takes the main cell (subagents over the plan, for example) and is the last to be dropped when space runs out. One plan threshold (3 steps) for Auto and suggested views.
- Compact card, Auto layout: the last line is a spotlight on the section most worth a look (file, subagents, errors, context, limits, time, git), cross-fading when it changes. Small dots at its right end mark other sections that changed in the last minute and pulse when fresh; hover one to peek, click to pin it (click the pin to unpin).
- Learning (Settings › Smart › Smart layout): views you pick and sections you pin move up the order next time. About 45 numbers in `learn.json`, bounded around the built-in order, fading over weeks; Reset learning forgets them.

## 0.2.5 (2026-12-04)

- Suggested views: each session page suggests three views from what that session is doing: one productive (plan, ticker, clock, glance), one animated (buddy, squad, zen) and one data-driven (usage, stats, timeline, dashboard), each with the size it needs. Pick one from the toolbar's sparkle button or right-click › Views for this session. It applies to that session only and grows the card when the view needs more room; Auto goes back.

## 0.2.4 (2026-12-04)

- Hot corner (Settings › Card › Hot corner): the card tucks into a screen corner as a small tab. Rest the pointer in that corner (or press the tab) and the card slides out, sized for what is going on: large when a session needs you, medium while one works, small otherwise. It stays while the pointer is on it; Esc or moving away tucks it back. When a session needs you, the tab knocks instead of popping over.
- Ctrl see-through is no longer used in desktop-widget mode or while tucked into a corner.

## 0.2.3 (2026-12-04)

- Settings › Card has its own Transparency section (opacity, fade when left alone, faintest, delay) and Position section with one "Move by itself" switch for dodging and finding free space.

## 0.2.2 (2026-12-04)

- Compact card: the current step, the action running now with its running time, and the file Claude is working on (new File component). A "may be stuck" warning shows where you look.
- Questions and plan approvals from the transcript count as waiting for you, so they reach the attention view even without a hook. A question's every option and description is shown, and the card grows to fit it, then shrinks back (Settings › Grow to fit questions). Show on the compact card does the same for any request.
- Fixed: a session stayed "Error" after a failed call that Claude retried past.
- Fixed: an interrupted turn could keep showing as working.
- Fixed: masking missed `Authorization: Bearer …`, PowerShell `$env:` secrets and quoted values with spaces; URLs no longer show credentials or query strings.
- Fixed: the second and third window modes in the right-click menu ran other commands.
- Fixed: Undo while editing could write one size's layout into another after a resize.
- Fixed: the layout editor in Settings raised small row heights and narrow widths on its own.
- Fixed: the hotkey key F couldn't be used.
- Fixed: adding the hook again after moving the app left the old path in place, and overwrote the backup of your original settings.

## 0.2.1 (2026-12-04)

- Editing on the card: a component dropped from the tray onto the middle of another gets its own row, instead of stacking into a full cell where it could be squeezed out.

## 0.2.0 (2026-12-04)

- Attention view: the request in large type, jump to the session that needs you, open where it runs, snooze, reminders, tray balloon in fullscreen.
- Six pixel characters with 11 actions, adjustable size, subagent sidekicks; Buddy and Squad components.
- Auto layout, 18 presets, priority order, 11 new components.
- Drag-and-drop layout editing on the card (`Win+Alt+E`), layout copy and paste.
- 14 skins, custom skin, Windows accent, evening schedule, Calm and Focus modes.
- Synthesized sounds for 12 events.
- Fade when left alone, find free space, stuck detector, copy resume command, lower CPU use.
- Fixed: Work mix legend overlapping the chart.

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
