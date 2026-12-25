# Documentation

This directory is the public documentation hub for Chutes Build.

## Use Chutes Build

- [Getting started](getting-started.md) — installation, authentication, first
  session, headless use, safety habits, and troubleshooting.
- [Configuration](configuration.md) — state layout, credentials, routing,
  browser/search options, media limits, diagnostics, and development overrides.
- [CLI reference](cli-reference.md) — top-level commands, options, JSON modes,
  MCP, plugins, sessions, and worktrees.
- [Interactive slash commands](slash-commands.md) — the built-in TUI command
  surface and capability-gated entries.
- [Model reasoning compatibility](model-reasoning-compatibility.md) — exact
  model-generation controls and forward-compatibility rules.
- [Privacy](../PRIVACY.md) and [security policy](../SECURITY.md) — authoritative
  data boundaries, trust model, supported versions, and vulnerability reports.

The concise guides shown by `/docs` live under
`crates/codegen/chutes-pager/docs/user-guide/` and are embedded into the
binary. Update them with the matching public guide whenever behavior changes.

## Maintain the project

- [Architecture](ARCHITECTURE.md) — runtime layers, routing, media lifecycle,
  ownership boundaries, and retained upstream infrastructure.
- [Performance](performance.md) — prompt, routing, and streaming
  characteristics and how to read timing results.
- [Releasing](releasing.md) — repository protection, version alignment,
  packaging, verification, and manual npm publication.
- [npm distribution](../npm/README.md) — launcher/native package boundaries,
  archive contents, local verification, and publication safeguards.
- [Media artifact architecture](media-artifact-plan.md) — typed artifact
  transport, previews, playback, lifecycle limits, and remaining terminal
  coverage.
- [Contributing](../CONTRIBUTING.md) — development workflow and pull-request
  expectations.
