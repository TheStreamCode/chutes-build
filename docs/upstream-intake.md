# Upstream release intake

This is the backlog record for ideas taken from the public upstream project's
release notes after the 1.0.45 source baseline. It is not a sync procedure: the public
source stops at 1.0.45 and the upstream relationship stays frozen. See
[upstream-sync.md](upstream-sync.md) for the history.

Snapshot: 2026-12-17. Sources were the upstream release-note index, the
archived 1.0.x pages for 1.0.46 through 1.0.115, and the 2.0.x notes for
2.0.5, 2.0.6, 2.0.7, 2.0.9 and 2.0.13. The original links are intentionally
not repeated here: the product identity guard forbids vendor links from
shipped docs. The pages were temporary review inputs and are not vendored.

The last public commit is `2bdd1d6a` on 2026-09-29, labelled 1.0.45. The
repository has no releases and no tags. Everything after that is a documented
behaviour, not a patch: an adopted item is reimplemented here and gets a test.
Desktop, Web and Android entries were read for context and are out of scope.
The 2.0 line runs a different agent harness and is also out of scope.

Disposition values: **adopt** (in the approved cleanup tranche), **defer**
(sound idea, not now), **skip** (does not fit this product), **already**
(Chutes Build has the behaviour).

## Adopted

| Area | Behaviour to adopt | Release |
| --- | --- | --- |
| Startup | Headless lists MCP servers without waiting for connections | 1.0.98 |
| Startup | Overlap terminal-protocol queries with the agent connection; avoid a login-file wait when the API key is the credential; skip model-catalogue work for worktree commands; no fixed waits on quit | 1.0.88, 1.0.73, 1.0.51, 1.0.69 |
| Memory and rendering | Lazy Markdown replay, release cached off-screen blocks, bounded undo history, large-paste paths, fewer idle repaints while subagents run | 1.0.95, 1.0.74, 1.0.54, 1.0.86 |
| Safety | Auto-allow a shell command only when every segment matches the allowlist; `failClosed` hooks on timeout or crash; warn about permission rules that fail to load | 1.0.64, 1.0.71, 1.0.75 |
| CLI and sessions | `--resume=-N` for the Nth most recent session in the current directory; `--image` for headless prompts; `--system-prompt-file`; `--fork` without stopping the source session | 1.0.99, 1.0.94, 1.0.91, 1.0.115 |
| Rules | `.cursor/rules/*.mdc` loaded by frontmatter (`alwaysApply`, `globs`, `description`) | 1.0.101, 2.0.13 |

The details, edge cases and test obligations for these rows are in the
approved cleanup plan and in the code comments of the resulting changes.

## Deferred

- MCP: token files re-read per request, `headers_helper`, images in results,
  `mcp list-tools`, `mcp login`.
- Plugin marketplace: `--git-ref` pinning and source inspection.
- Agent orchestration from 2.0: agent messaging, JavaScript workflows,
  nested subagents, Jupyter editing.
- UI polish: `/density`, timestamps, table copy, clickable paths.
- `about`/`generate-rule` commands and other low-cost conveniences.

These stay useful ideas without a commitment. A later tranche should start
from fresh measurements and a new entry in this file rather than reopening the
whole list.

## Skipped

- Remote Control, cloud send, session sharing and remote workspace exposure:
  the distribution withholds these capabilities.
- Product telemetry, trace upload, remote feedback, account/OAuth login,
  subscription and team surfaces: the product is API-key-only and local-first.
- Automatic self-update, coding-data retention controls, third-party model
  plans and Cursor compatibility: incompatible with the product contract.
- Release-note entries that only affect Desktop, Web, Android, VS Code
  extensions or team administration.

## Release index

Line 1.0.x, consulted in full: 1.0.46 (2026-09-30) through 1.0.115
(2026-12-16), 70 releases. Each archived page records the version and date.
The line 2.0.x entries consulted are 2.0.5, 2.0.6, 2.0.7, 2.0.9 and 2.0.13.

| Version | Date | Version | Date |
| --- | --- | --- | --- |
| 1.0.46 | 2026-09-30 | 1.0.81 | 2026-11-11 |
| 1.0.47 | 2026-10-01 | 1.0.82 | 2026-11-11 |
| 1.0.48 | 2026-10-02 | 1.0.83 | 2026-11-11 |
| 1.0.49 | 2026-10-02 | 1.0.84 | 2026-11-12 |
| 1.0.50 | 2026-10-06 | 1.0.85 | 2026-11-13 |
| 1.0.51 | 2026-10-09 | 1.0.86 | 2026-11-14 |
| 1.0.52 | 2026-10-11 | 1.0.87 | 2026-11-14 |
| 1.0.53 | 2026-10-12 | 1.0.88 | 2026-11-16 |
| 1.0.54 | 2026-10-12 | 1.0.89 | 2026-11-17 |
| 1.0.55 | 2026-10-13 | 1.0.90 | 2026-11-18 |
| 1.0.56 | 2026-10-13 | 1.0.91 | 2026-11-19 |
| 1.0.57 | 2026-10-14 | 1.0.92 | 2026-11-19 |
| 1.0.58 | 2026-10-14 | 1.0.93 | 2026-11-20 |
| 1.0.59 | 2026-10-14 | 1.0.94 | 2026-11-25 |
| 1.0.60 | 2026-10-15 | 1.0.95 | 2026-11-30 |
| 1.0.61 | 2026-10-16 | 1.0.96 | 2026-11-30 |
| 1.0.62 | 2026-10-16 | 1.0.97 | 2026-11-30 |
| 1.0.63 | 2026-10-17 | 1.0.98 | 2026-12-01 |
| 1.0.64 | 2026-10-19 | 1.0.99 | 2026-12-01 |
| 1.0.65 | 2026-10-20 | 1.0.100 | 2026-12-02 |
| 1.0.66 | 2026-10-20 | 1.0.101 | 2026-12-02 |
| 1.0.67 | 2026-10-21 | 1.0.102 | 2026-12-02 |
| 1.0.68 | 2026-10-22 | 1.0.103 | 2026-12-03 |
| 1.0.69 | 2026-10-23 | 1.0.104 | 2026-12-04 |
| 1.0.70 | 2026-10-23 | 1.0.105 | 2026-12-05 |
| 1.0.71 | 2026-10-26 | 1.0.106 | 2026-12-06 |
| 1.0.72 | 2026-10-27 | 1.0.107 | 2026-12-07 |
| 1.0.73 | 2026-10-28 | 1.0.108 | 2026-12-08 |
| 1.0.74 | 2026-11-02 | 1.0.109 | 2026-12-09 |
| 1.0.75 | 2026-11-04 | 1.0.110 | 2026-12-10 |
| 1.0.76 | 2026-11-04 | 1.0.111 | 2026-12-10 |
| 1.0.77 | 2026-11-05 | 1.0.112 | 2026-12-11 |
| 1.0.78 | 2026-11-06 | 1.0.113 | 2026-12-14 |
| 1.0.79 | 2026-11-08 | 1.0.114 | 2026-12-15 |
| 1.0.80 | 2026-11-09 | 1.0.115 | 2026-12-16 |

## Progress log

- 2026-12-18: `--system-prompt-file` (1.0.91) and `--resume=-N` (1.0.99)
  implemented with parser and end-to-end tests; docs updated.
- 2026-12-18: Sentry, the `ErrorReporting` capability, the local OTLP tracing
  layer and the pre-rebrand CLI aliases removed as the first cleanup tranche.
  Remaining items above are still backlog.
- 2026-12-18: removed the remaining upstream-only surfaces: WebSocket relay and
  remote control, session relay sync and sharing, the bot-relay protocol,
  automatic self-update, and the trace command's cloud upload branch. Manual
  `chutes-build update`, local trace export, local ACP transports and all
  MCP/plugin tooling remain.
- 2026-12-18: the review fixes and the final measurement landed at a stripped
  Linux binary of 160,791,672 bytes, 1.86% below the 2.0.11 baseline. The 10%
  target is not reached.
