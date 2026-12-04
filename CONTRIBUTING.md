# Contributing

Bug reports, ideas and pull requests are welcome.

## Building and testing

```sh
cargo build
cargo test
```

## Running without real sessions

Set `PULSE_FIXTURE=demo` (or `idle`) and run `claude-pulse.exe --card --asked`. This shows made-up sessions, so you can test layouts without starting Claude Code.

Set `PULSE_APP_DIR` to a scratch folder so your own settings stay untouched. To test the hook installer, set `PULSE_CLAUDE_HOME` to a folder containing a test `settings.json`.

## Guidelines

- Keep screenshots and test data synthetic. Never commit real transcripts, session files or credentials.
- Pulse must stay light: the card should use almost no CPU when idle, and `--hook` must return in milliseconds.
- New card components go in `src/layout/catalog.rs`, with a draw call in `src/card/render.rs`.
