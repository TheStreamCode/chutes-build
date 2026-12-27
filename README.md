# Chutes Build

<p align="center">
  <img src="assets/chutes/brand/readme-v4/chutes-build-hero.webp" alt="Chutes Build: a paper-craft terminal mascot descends under a copper parachute beside file cards and a terminal window; the title reads Chutes Build. A Chutes-native terminal coding agent, with no telemetry, an opt-out update check, Rust and Apache-2.0." width="100%">
</p>

[![CI](https://github.com/TheStreamCode/chutes-build/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/TheStreamCode/chutes-build/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](LICENSE)
[![npm](https://img.shields.io/npm/v/chutes-build?logo=npm&color=cb3837)](https://www.npmjs.com/package/chutes-build)

Chutes Build is a terminal-based AI coding agent for the [Chutes](https://chutes.ai) ecosystem. It runs as a full-screen TUI that understands a codebase, edits files, runs shell commands, searches the web, and manages long-running tasks, interactively, headlessly for scripts and CI, or through the Agent Client Protocol (ACP). It is an independent, unofficial fork of [xai-org/grok-build](https://github.com/xai-org/grok-build), not affiliated with or endorsed by xAI.

## Screenshots

<p align="center">
  <img src="assets/chutes/screenshot/chutes-build-session.png" alt="A real Chutes Build 2.0.12 session in the ChutesNight theme. Asked for a read-only tour of the Atlas Notes repository, the agent reports that it listed one directory and read two files, then summarizes the project and suggests an improvement." width="100%">
</p>

<p align="center">
  <img src="assets/chutes/screenshot/chutes-build.png" alt="Chutes Build 2.0.12 welcome screen in the dark ChutesNight theme" width="49%">
  <img src="assets/chutes/screenshot/chutes-build-day.png" alt="Chutes Build 2.0.12 welcome screen in the light ChutesDay theme" width="49%">
</p>

## Install

Install the npm launcher, which resolves the native binary for the current platform:

```sh
npm install -g chutes-build
chutes-build --version
```

Run it once without installing:

```sh
npx chutes-build
```

Each release also publishes the six platform executables on the [releases page](https://github.com/TheStreamCode/chutes-build/releases).

Chutes Build checks npm's public `latest` metadata at most once a day (an anonymous request; disable it with `[cli].auto_update = false` or `--no-auto-update`) and shows a dismissible notice for new versions. Nothing installs until you choose **Update now**. See [`CHANGELOG.md`](CHANGELOG.md) for release notes.

## Quick start

1. Create a Chutes API key at [chutes.ai/app/settings/api-keys](https://chutes.ai/app/settings/api-keys).
2. Provide the key once with `chutes-build login`, paste it on the welcome screen, or export `CHUTES_API_KEY` for the current process. An explicit environment key wins over a saved one.
3. Run `chutes-build` from the repository you want the agent to inspect. Start with `/help`, `/model`, and `/docs`.

```sh
chutes-build login
cd path/to/your/repository
chutes-build
```

Headless runs use the same binary:

```sh
chutes-build -p "Summarize this repository" --output-format plain
chutes-build -p "Return the package list" --output-format json
```

Controls such as `--max-turns`, `--tools`, and `--json-schema` require a headless prompt.

Full documentation is under [`docs/`](docs/README.md): [getting started](docs/getting-started.md), [configuration](docs/configuration.md), [CLI reference](docs/cli-reference.md), and [slash commands](docs/slash-commands.md). The [in-binary guide](crates/codegen/chutes-pager/docs/user-guide/README.md) covers shortcuts, theming, MCP, skills, plugins, hooks, sessions, and sandboxing.

## Features

- Chutes-native inference and routing: requests go to Chutes, the model catalog is Chutes', and the default route is Chutes' native routing, either the saved `default` pool or an inline pool set with `CHUTES_ROUTING_POOL`.
- Automatic equivalent-model fallback when a chute is unavailable, with `CHUTES_FALLBACK_MODELS` and `CHUTES_STRICT_MODEL=1` to disable fallback.
- Full-screen TUI with file edits, shell commands, code search, plan mode, rewind and undo, sessions, and background tasks.
- Headless mode for scripts and CI, plus ACP for editor integrations.
- Chutes ecosystem tools: image generation and editing, speech-to-text and text-to-speech, OCR, and Context7 documentation lookup.
- Isolated browser automation over the DevTools protocol, plus automatic vision delegation for text-only models.
- Privacy boundaries compiled in: telemetry, remote error reporting, upload, session sharing, remote workspace exposure, and automatic self-install are disabled at build time. See [`PRIVACY.md`](PRIVACY.md).
- Permission prompts, a sandbox, local memory, MCP servers, skills, plugins, and hooks.

## Requirements

- Windows, macOS, or Linux, on x64 or arm64.
- Node.js 18 or newer for the npm launcher.
- A Chutes API key. It is the only credential; there is no browser login.
- For a source build: Git, Rust (pinned in [`rust-toolchain.toml`](rust-toolchain.toml)), a C/C++ toolchain, and [DotSlash](https://dotslash-cli.com) on `PATH`. On Windows, use the vendored `protoc`.

## Configuration

Configuration layers command-line arguments, environment variables, user and project configuration, and project instructions. `chutes-build inspect --json` shows the effective non-secret structure; [`docs/configuration.md`](docs/configuration.md) is the full reference.

| Setting | Purpose | Default |
| --- | --- | --- |
| `CHUTES_API_KEY` | Ambient Chutes API credential, sent only to allowlisted official HTTPS endpoints | Unset; prompted or saved by `chutes-build login` |
| `CHUTES_BUILD_HOME` | Relocates the complete user state tree, including credentials, sessions, logs and plugins | `~/.chutes-build` |
| `CHUTES_BUILD_DEFAULT_MODEL` | Default model id, or a native routing string such as `default` or an inline pool | Chutes native routing (`default`) |
| `CHUTES_ROUTING_POOL` | Inline routing pool of comma-separated catalog ids | Unset |
| `CHUTES_ROUTING_STRATEGY` | Routing strategy for a pool: `sequential`, `latency` or `throughput` | `sequential` |
| `CHUTES_FALLBACK_MODELS` | Ordered comma-separated fallback chain | Unset |
| `CHUTES_STRICT_MODEL` | Set to `1` to disable automatic fallback | Disabled |
| `CHUTES_EXTRA_CA_BUNDLE` | PEM bundle of extra TLS roots for networks that intercept TLS | Unset; no file is read |

Environment variables are read from the process environment; `.env` files are not loaded automatically. Endpoint overrides fail closed unless they use an allowlisted Chutes HTTPS host with no URL credentials and the default port.

## Privacy and security

Sessions, memory, configuration, logs, traces, and generated artifacts stay local unless a documented feature needs a provider request. Telemetry, remote error reporting, trace upload, session sharing, remote workspace exposure, managed remote configuration, and automatic self-install stay off. The only automatic outbound check is the anonymous npm update-metadata GET, controlled by `[cli].auto_update`. [`PRIVACY.md`](PRIVACY.md) is the authoritative data-boundary statement.

Report vulnerabilities privately through [`SECURITY.md`](SECURITY.md), never in a public issue.

## Troubleshooting

### Missing `CHUTES_API_KEY`

Create a key at [chutes.ai/app/settings/api-keys](https://chutes.ai/app/settings/api-keys) or export `CHUTES_API_KEY`. `.env` files are not loaded automatically. Run `chutes-build inspect --json` to verify the effective non-secret configuration.

### Model-pool routing errors

The default route is Chutes' native routing: the saved `default` pool (managed at chutes.ai/app, Model Routing) or an inline pool from `CHUTES_ROUTING_POOL`. A saved dashboard pool takes priority; when the `default` alias cannot resolve, the fallback chain steps down to a live inline pool from the current catalog. Check the saved pool, set `CHUTES_ROUTING_POOL` explicitly, review `CHUTES_FALLBACK_MODELS`, and pick a strategy with `CHUTES_ROUTING_STRATEGY`.

### Windows issues

If `chutes-build login` reports `permission denied (os error 5)` for `C:\Users\<you>\.chutes-build\api_key`, Windows Controlled folder access is blocking the unsigned binary. Allow `chutes-build.exe` through **Windows Security → Ransomware protection → Controlled folder access**, or point `CHUTES_BUILD_HOME` at an unprotected folder. On the legacy Windows console, decorative glyphs fall back to ASCII; use Windows Terminal for full rendering.

### Browser or media tools unavailable

Browser automation needs Chrome or Edge, or `CHUTES_BROWSER_EXECUTABLE`. Video inspection needs FFmpeg, or `CHUTES_FFMPEG_EXECUTABLE`; install it and restart.

### No model available for a media category

If the live catalog has no model for a requested category, `/imagine`, `/imagine-video`, and `generate_media` report that no model is available and do not invent one. Image, video, and speech are the supported generation categories; retry later or pick another category.

## Development

Clone the repository and build with the pinned toolchain:

```sh
git clone https://github.com/TheStreamCode/chutes-build.git
cd chutes-build
cargo run -p chutes-build              # build and launch the TUI
cargo build -p chutes-build --release  # release binary: target/release/chutes-build
cargo check --workspace                # fast validation
```

Run checks on the crates you touched instead of the whole workspace:

```sh
cargo test -p chutes-config   # per-crate tests
cargo clippy -p <crate>         # lint configuration: clippy.toml at the repository root
```

The root `Cargo.toml` is generated and read-only: change the owning crate manifest or generator source. `Cargo.lock` is committed. The npm launcher resolves prebuilt native binaries; it never compiles Rust and has no install lifecycle script.

Upstream synchronization from `xai-org/grok-build` is frozen at 2.0.0. See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for the repository layout, runtime layers, and ownership boundaries.

## Support

See [`SUPPORT.md`](SUPPORT.md) and GitHub Discussions for usage questions. Bug reports belong in GitHub Issues; security problems follow [`SECURITY.md`](SECURITY.md) and never a public issue.

## Contributing

External contributions are not accepted. See [`CONTRIBUTING.md`](CONTRIBUTING.md) for the licensing terms that apply to this source.

## License

First-party code is licensed under the Apache License, Version 2.0; see [`LICENSE`](LICENSE). The project is derived from `xai-org/grok-build`, used under Apache-2.0; the upstream attribution is preserved in [`NOTICE`](NOTICE). Third-party and vendored code remains under its original licenses, listed in [`THIRD-PARTY-NOTICES`](THIRD-PARTY-NOTICES) and [`third_party/NOTICE`](third_party/NOTICE). Trademark attribution is in [`TRADEMARKS.md`](TRADEMARKS.md).

---

Maintained by [Michael Gasperini (Mikesoft)](https://mikesoft.it).
If this project is useful to you, consider [sponsoring its maintenance](https://github.com/sponsors/TheStreamCode).
