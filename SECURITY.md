# Security

Pulse reads local Claude Code files: session lists, transcripts and the desktop app's session records. It shows metadata, such as tool names, file base names, timings and token counts. When a session waits for you, it also shows what it asks for (a command, a file edit summary, a question), with secret-looking values masked; this can be turned off in Settings › Smart behaviour. It never stores your prompt text, and nothing leaves your PC.

The only network request is the optional plan-usage check to `api.anthropic.com`. It uses your existing Claude Code login and can be turned off in Settings › Data sources.

To report a vulnerability, open a [private security advisory](https://github.com/rafiferdos/claude-code-pulse/security/advisories/new) instead of a public issue.
