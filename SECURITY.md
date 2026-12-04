# Security

Pulse reads local Claude Code files: session lists, transcripts and the desktop app's session records. It shows only metadata, such as tool names, file base names, timings and token counts. It never stores or sends prompt text or code.

The only network request is the optional plan-usage check to `api.anthropic.com`. It uses your existing Claude Code login and can be turned off in Settings › Data sources.

To report a vulnerability, open a [private security advisory](https://github.com/rafiferdos/claude-code-pulse/security/advisories/new) instead of a public issue.
