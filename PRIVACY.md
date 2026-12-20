# Privacy

Chutes Build is privacy-first: it collects no product analytics, emits no
telemetry, performs no remote error reporting, and does not upload traces or
sessions. There is no hidden opt-in or installation identifier.

The external OTEL telemetry stream is **deadened at compile time**: `init` is
a no-op, `is_active()` is always `false`, and no OTLP exporter is ever
constructed. No data can leave the process via this path regardless of any
environment variable or remote setting.

## Local data

The CLI may store configuration, the saved API key (`api_key`) and MCP
credentials (`mcp_credentials.json`) — both plaintext owner-only files —
sessions, logs, local exports, and user memory under
`~/.chutes-build` (or `CHUTES_BUILD_HOME`). Plugins, user roles/personas, and
managed bundled-agent definitions use that same root; setting
`CHUTES_BUILD_HOME` does not fall back to those resources in the default home.
Project and global memory are maintained in `MEMORY.md` under that root, with
per-session logs beside them. Known secret formats are filtered before every
memory write, but users should still avoid entering secrets into prompts. Memory
files are created owner-only (mode 0600 where the platform has POSIX
permissions), including the bootstrap templates written on first run.

`chutes-build trace` always creates a local archive. Remote session sharing and
search, remote workspace exposure, and upstream managed configuration commands
are disabled — compiled out through `chutes-build-core::product`, with their
endpoints pointed at a closed loopback port rather than left resolvable.
At startup, when `[cli].auto_update` is enabled (the default), Chutes Build
checks npm's public `latest` metadata for `chutes-build` at most once a day. This
is one anonymous HTTPS GET to the configured npm registry, with a static user
agent and no credentials, installation id, query parameters or other user data.
The result and the last dismissed version are cached locally in
`~/.chutes-build/update-check.json`, so later launches reuse them instead of
contacting the registry. A failed or offline check is silent. The result only
drives a dismissible update notice; nothing is installed until you choose
**Update now**, which exits the TUI and updates through the installer that owns
this copy. Disable the startup check with **Settings → Auto-update**,
`[cli].auto_update = false`, `--no-auto-update` or
`CHUTES_BUILD_DISABLE_AUTOUPDATER=1`. `chutes-build update` remains explicit.

There is no coding-data retention opt-in. Upstream offers one, both as a settings
row and as a startup banner; here the setting is locked with the reason shown
inline and the banner never appears, because the control would have nothing to
enable. Nothing in this build sends your prompts, code, or traces to us or to
anyone else for retention or training. Session storage is forced to local mode
even if inherited write-back settings are present. Updates are installed only
on explicit user action.

Sampling diagnostics are disabled by default. When explicitly enabled with
`--log-sampling` or `CHUTES_BUILD_LOG_SAMPLING=1`, the local
`logs/sampling.jsonl` file records operational metadata such as model, endpoint,
effort, token counts, errors, and SSE chunk byte lengths. It does not record
credential values or prefixes, request/response bodies, or normal SSE chunk
text. Provider-supplied error messages may still appear and should be reviewed
before sharing a diagnostic archive.

Prompt-efficiency debug events and the optional deterministic benchmark contain
only local numeric size estimates and built-in fixture data, never prompt or
source contents. Generated-media preview and audio playback stay local:
image/video decoding uses local image codecs and FFmpeg tools when installed,
and audio uses `ffplay` or the operating system's default player. Preview work
is bounded, off-thread, serialized, and deferred while inference is active. No
remote preview, thumbnail, codec, waveform, or playback service is used.
Non-JSON media downloads stream through local temporary files and are removed
after persistence or failure; error and JSON bodies remain memory-bounded.

## Outbound connections

Connections occur when required by startup model/account discovery or an
explicit hosted feature:

| Destination | Purpose | Data sent |
| --- | --- | --- |
| `llm.chutes.ai` | Chutes inference (including native model routing via the `model` field), model catalog, semantic memory, voice transcription, OCR, and vision | model requests and the selected inputs: prompts/context, memory chunks, audio, images, PDF pages, or sampled video frames; Chutes API credential |
| `api.chutes.ai` | Chutes account and media APIs | account requests, media parameters and user-selected media assets; Chutes API credential |
| `chutes.ai/docs`, `chutes.ai/news` | mandatory primary-source verification for Chutes topics | requested official page URLs; no Chutes API credential |
| `context7.com` | current library documentation | library names and documentation queries; known secrets are rejected and an optional Context7 key is sent only to the official HTTPS service |
| `html.duckduckgo.com` | web search | search query; no Chutes API credential |
| User-selected web pages | web fetch/browser automation | normal HTTP/browser traffic required by the requested action |
| User-configured MCP servers/plugins | external tools | data required by the selected tool and its own configuration |

The ambient Chutes API credential — the only credential this build holds;
there is no login session and no session token — is accepted only for
allowlisted HTTPS Chutes and router hosts. It is never reused for a custom
endpoint, web search, Context7, arbitrary websites, MCP servers, or browser
automation. Custom inference models must declare a dedicated
`api_key`/`env_key`; a custom model-catalog endpoint uses
`CHUTES_MODELS_API_KEY`.

Local endpoint overrides are rejected unless they pass the official-host HTTPS
policy or the operator explicitly enables the development-only insecure
endpoint opt-in. That opt-in relaxes URL/DNS trust for a controlled local fork;
it does not attach ambient Chutes credentials to arbitrary custom models.
Likewise, a custom Context7 endpoint never receives `CONTEXT7_API_KEY`.

Model catalog and account usage requests may run during startup after
authentication. Prompts and repository content are not sent by those discovery
requests. They leave the machine only in a model/tool request that needs them.

Semantic memory is local at rest, but hybrid recall uses a Chutes-hosted
embedding model and therefore sends the selected memory text chunks to Chutes.
Use `--no-memory` to disable both memory recall and writes for that session.
Voice capture is manual and sends the recorded audio only after activation.
OCR, vision, video analysis, and media generation send only the inputs selected
for that operation.

For Chutes research, the agent prefers direct official pages and indexes over a
broad search query. Search and page requests must not include credentials,
private code, prompts, or repository content. If web access is disabled, the
agent reports that current official verification could not be completed.

## Browser isolation

Agentic browser control launches a temporary Chrome/Edge profile and connects
through a loopback-only DevTools endpoint. It does not attach to the user's
normal browser profile. Sync and background network features are disabled.
Screenshots are restricted to the active workspace.

Browser actions can still disclose data to websites the user asks the agent to
visit. Review navigation, form submissions, uploads, and authenticated actions
before approval.

`chutes-build mcp list --json` intentionally reports configuration structure,
not credential material: environment/header values and URL credentials, query,
and fragment components are redacted. MCP servers and plugins still receive
the data required by tools the user enables, so their own privacy policies
apply.

## Disabling stateful features

- Start with `--no-memory` to disable agent memory for a session.
- Disable web search with `--disable-web-search`.
- Do not configure external MCP servers or plugins you do not trust.
- Set `CHUTES_STRICT_MODEL=1` to disable model fallback.

Privacy regressions are security issues and should be reported through the
private process in [SECURITY.md](SECURITY.md).
