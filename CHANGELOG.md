# Changelog

## 3.0.0

Clean up AI leftovers on Windows and Linux.

- Every item says which project and which task it came from, what it is, where it is and what cleaning it means.
- A conversation is one item together with its undo copies, logs, attachments and temporary files.
- Leftovers of deleted conversations and of deleted projects are told apart.
- 24 agents and editors. See [what AgentSweep finds](docs/COVERAGE.md).
- Windows x64 and Linux x64 with the same app.
- [MCP server](docs/MCP.md): agents can look, plan, move to quarantine and restore. They cannot delete for good.
- Command line with filters and JSON. See [the command line](docs/CLI.md).
- Dark interface with projects stacked by the space they take.
- Quarantine on any local drive. Between drives, files are copied and compared before the original leaves.
- The scan goes straight to agent folders and reads them in parallel. A profile with 60,000 conversations takes about 1.3 seconds on four cores.
- No scan history is written to disk.
- Nothing expires by itself. Items leave the quarantine only when you restore or purge them.
