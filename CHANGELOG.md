# Changelog

All notable changes to Chutes Build are documented in this file. The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Native video generation through `generate_media` and `/imagine-video [model] <description>`. Video models are selected from the live Chutes catalog or named explicitly, structured video prompt schemas such as Wan 3.0 are handled automatically, asynchronous video operations (`status_url`) are polled until ready, and outputs are saved as workspace artifacts.

## [2.0.14] - 2026-12-20

### Fixed

- The update notice now fits every install: npm installs run the npm install,
  WinGet installs print the WinGet upgrade command, and other installs print
  download guidance instead of running npm blindly.
- The startup npm check runs at most once a day and caches its result, so
  relaunches and screen-mode re-execs do not contact the registry again.
  Dismissing a version skips that version until a newer one appears, and the
  notice is also committed to scrollback in minimal mode and resumed sessions.
- The notice shows its `ctrl+u` shortcut, keeps a keyboard hint on narrow
  terminals, and no longer displaces the privacy banner.
- `update --help` no longer describes the retired release channel or offers
  inert channel flags; `agent --reauthenticate` parses again; the legacy OAuth
  flags are hidden from `login`; the `--leader-socket` help text is a complete
  sentence; `version --json` and `inspect` omit an unknown channel; session
  summaries are truncated with an ellipsis.
- `--output-format streaming-json` emits each distinct `available_commands`
  catalog once instead of repeating it for every session-start trigger.

## [2.0.13] - 2026-12-20

### Added

- The interactive TUI checks npm's public `latest` metadata at startup and
  shows a dismissible update notice with **Update now** and **Dismiss**. Update
  now exits the TUI and runs `npm install -g chutes-build@latest`; the startup
  check sends no credentials or user data and can be disabled with
  `[cli].auto_update = false`, `--no-auto-update`, or
  `CHUTES_BUILD_DISABLE_AUTOUPDATER=1`.

### Changed

- Optional built-in tools are now loaded on demand through `search_tool`, which
  cuts the default exposed catalog from 9,663 to 5,795 estimated tokens across
  16 tools. Core tools, the full registry and permissions are unchanged.

### Fixed

- Media model discovery now surfaces AudioDojo speech models and image-edit
  chutes instead of hiding them behind broad keyword filters, so
  `generate_media` can auto-select speech and edit models again.

### Removed

- Video and music generation, including `/imagine-video`, because Chutes
  publishes no model for either category. `generate_media` now accepts only
  `image` and `speech`. Video input, local video inspection and playback remain
  available.
- `extract_document` and `embed_texts`, whose Chutes chutes
  (`vonkaiser-docuextract` and `chutes-qwen-qwen3-embedding-8b-tee`) no longer
  exist. `ocr_page` remains available through a live vision model.

## [2.0.12] - 2026-12-18

### Added

- `--system-prompt-file` supplies the system prompt override from a file.
- `--resume=-N` resumes the Nth most recent session in the current directory
  (`-1` is the most recent), including as the source for `--fork-session`.

### Changed

- The night and day themes use the Chutes paper/ink, copper and pale-blue
  palette.
- `chutes-build update` remains the explicit manual update. Automatic update
  checks, downloads, install prompts and update-triggered restarts have been
  removed; the legacy opt-out flags and settings remain accepted as no-ops.
- `chutes-build trace` only writes a local archive. The remote upload branch
  has been removed; the old `--local` flag is a hidden compatibility no-op.

### Removed

- Product telemetry exporters, remote error reporting, local OTLP tracing
  export and the external OTel stream. `chutes-otel` now carries only the
  trace-context helpers.

## [2.0.11] - 2026-11-08

### Changed

- Chutes now bills pay-as-you-go: `chutes-build account` and `/account` report
  **Pay-as-you-go**, omit monthly price/cap values, hide the Plus/Pro plan
  reference, and keep the rolling four-hour and daily request windows plus the
  PAYG balance.

### Fixed

- `list_media_models` now returns an explicit message when a category has no
  available model (for example video), and `/imagine`/`/imagine-video` tell the
  user that generation is unavailable instead of inventing a model.

## [2.0.10] - 2026-10-31

### Fixed

- PAYG catalog rows that omit `context_length` now use their vendor context
  instead of the 256k fallback: DeepSeek V4.1 Flash and V4 Pro 1M, Qwen3.8 Max
  and GLM-5.3/GLM-5.2 Fast 1M, Qwen3.8-2.4T and Kimi-K2.7 262k. Explicit
  catalog values still win.
- Updated `libz-sys` to 1.1.31 for RUSTSEC-2026-0418; `cargo deny` is clean.

## [2.0.9] - 2026-10-30

### Fixed

- Tool calls with an empty function name are repaired before dispatch when
  their arguments identify one tool unambiguously: `target_file`/`file_path`
  becomes `read_file`, and `kind` with `prompt`/`params` becomes
  `generate_media`. The inferred tool must exist and parse its arguments.
- The external `chutes-media` skill under `~/.agents/skills` is no longer
  discovered, so it cannot shadow the native `generate_media` path. Media
  generation stays native and does not require the MCP server or the CLI.
- `generate_media` now moves caller fields into a cord's `args`/`input_args`
  wrapper and fills a required `model` with the resolved catalog entry,
  fixing the `model is a required property` and unexpected `width`/`height`
  errors.

## [2.0.8] - 2026-10-28

### Fixed

- Updated `pulldown-cmark` to 0.13.5 for RUSTSEC-2026-0414; `cargo deny` is
  clean again.

## [2.0.7] - 2026-10-27

### Changed

- Auto now pools tool-capable PAYG models together with TEE models. The
  subscription-only split is gone: a catalog row no longer has to be
  confidential to join Auto. PAYG rows keep their `PAYG` notice, and a dry
  balance still surfaces Chutes' 402 instead of being hidden.
- Tool support for the PAYG beta rows is curated from endpoint probes
  (`DeepSeek-V4-Pro`, `DeepSeek-V4.1-Flash`, `Qwen3.8-Max`, `Qwen3.8-2.4T-A95B`,
  `GLM-5.3`, `GLM-5.2-Fast`, `Kimi-K2.7-Code`), because the catalog still
  omits `supported_features` for them.

## [2.0.6] - 2026-10-26

### Added

- `chutes-build routing` and the `/routing` slash command show the saved
  Chutes model-routing pool, the three strategies, and live TTFT/TPS from
  `GET /invocations/stats/llm`. Pool members and stats are resolved by
  `chute_id` against the live catalog, so the view shows model names rather
  than private chute labels.
- The routing view is read-only. Alias writes are not a supported surface yet:
  the Chutes endpoint is eventually consistent and intermittently answers 502,
  so the write path stays hidden until the platform stabilises.
- When the account has a saved `default` routing pool, Auto targets
  `default:latency` instead of composing an inline pool, so the server-side
  routing choice made in the Chutes web app is honoured.
- Reasoning-effort controls are exposed only for models whose accepted values
  were probed against the Chutes endpoint. The catalog publishes the
  `reasoning` feature but not the effort menu, so the verified value set is used
  instead of the generic fallback.
- The external-provider `deepseek-ai/DeepSeek-V4-Pro-0813` and
  `Qwen/Qwen3.8-Max-0902` rows carry no feature list, so their effort menus come
  from endpoint-verified values (`low|medium|high` and `low|medium|xhigh`).
  `DeepSeek-V4-Flash` and `Kimi-K3` use their verified value sets too. The
  2026-10-26 beta wave adds `DeepSeek-V4.1-Flash` (`low|medium|high`), `GLM-5.3`
  and `GLM-5.2-Fast` (`low|high|max`), `Kimi-K2.7-Code`
  (`low|medium|high|max`), and `Qwen3.8-2.4T-A95B` (`low|medium|xhigh`). All of
  these are PAYG-only non-TEE rows; Auto still leaves them out, so selecting
  them is explicit and never spends PAYG silently.

### Fixed

- The live invocation-stats body is tens of megabytes: fetch it with a longer
  deadline and `Accept-Encoding: identity` so the routing view can decode it
  behind edges that negotiate an unsupported compression.
- `/routing` does not block the TUI on the stats fetch: a cold or stale cache
  starts a background refresh and asks the user to run the command again.
- Auto excludes `confidential_compute: false` models explicitly instead of
  relying on their missing feature list, so a PAYG model can never join the
  automatic pool.
- The saved-pool alias cache is seeded on every interactive startup path, not
  only the headless one, so Auto can honour `default:latency` in the TUI and
  leader modes.
- Credential headers are marked sensitive, so keys cannot appear in HTTP debug
  logs even for management routes that need the raw-key form.
- The zstd stack is on the patched 0.14 line (RUSTSEC-2026-0391, -0398,
  -0403, -0410) and the unused tonic zstd feature is gone; `cargo deny` is
  clean again.

## [2.0.5] - 2026-10-25

### Fixed

- **External-provider 402s no longer masquerade as the weekly limit.** New
  non-TEE catalog entries such as `deepseek-ai/DeepSeek-V4-Pro-0813` and
  `Qwen/Qwen3.8-Max-0902` run on external providers and require a positive PAYG
  balance; Chutes answers `402 A positive balance is required for external
  provider execution`. The pager treated every 402 as a credit-limit denial and
  opened "You hit your weekly limit" even when the subscription window was
  nearly empty. Now that specific 402 is shown with the provider's message, and
  non-TEE models carry a `PAYG` warning notice in the model picker. The
  subscription/weekly quota is not involved.

## [2.0.4] - 2026-10-25

### Added

- **A native `chutes-build-harness` skill explains the CLI to the model.** It
  covers the tool inventory, permission modes, slash commands, configuration
  and session locations, diagnostic commands, and a troubleshooting matrix for
  missing tools, denied calls, 401/403/429, chute-id and media payload errors,
  document/media capacity failures, missing skills, npm updates, output limits,
  and loops. The system prompt points at it only when a tool, command,
  permission, session, or capability fails, or when harness detail is needed.

### Changed

- **New sessions default to Chutes Auto in API-key builds.** The live catalog
  replaces the bundled model list, which dropped the compiled Auto entry, so the
  default silently fell back to the first listed model. Chutes Build now rebuilds
  Auto from the visible chat models as a latency-routed inline pool
  (`modelA,modelB,...:latency`), because the saved `default` alias needs a
  dashboard pool that API-key-only accounts do not have. The pool includes every
  visible chat model that explicitly advertises tool support in
  `supported_features` and has at least a 32k context, so Auto cannot route an
  agent turn to a model that cannot call the harness tools. Entries that omit the
  feature list are excluded rather than assumed capable.
  `models` and the picker show `model-router` / Chutes Auto again, and a concrete
  model still bypasses routing.

### Fixed

- **`ocr_page` is advertised again.** The tool was registered but never added to
  the ecosystem toolsets, so models could not call it even though the guide
  documented it. Every toolset that offers `extract_document` now offers it too.
- **Document, embedding, and speech tools resolve public slugs to chute ids.**
  `extract_document`, `embed_texts`, and `transcribe_audio` passed the catalog
  slug to the account describe API, which only accepts the chute id, so they
  failed with "Chute not found" even when the model was live. They now resolve
  through the live catalog first, like `generate_media`.
- **Media calls place the prompt inside v2 `args` wrappers.** Cords whose schema
  requires a single `args`/`input_args` object without resolvable nested
  properties now receive `{args: {prompt}}` instead of failing with "nothing to
  send". Published schemas that reference missing definitions no longer block
  the call: local validation is best-effort and the server stays authoritative.

## [2.0.3] - 2026-10-24

### Added

- **The tool catalog is 11.5% lighter.** `browser`, `extract_document`,
  `generate_media`, and `scheduler_create` now export a compact model-facing
  schema: nested `description` and `examples` fields are dropped while every
  parameter name, type, enum, required entry, and union member survives.
  Dispatch keeps validating against the canonical schema, so behavior is
  unchanged. The default catalog drops from 11,573 to 10,239 estimated tokens
  across 29 tools.
- **Independent tool calls batch in one response.** The prompt now tells the
  model to issue non-dependent calls together, which the parallel dispatch
  path already runs concurrently, cutting a round trip on multi-tool work.

## [2.0.2] - 2026-10-23

### Fixed

- **The palette's feedback entry opens GitHub.** "Send Feedback" still launched
  the dormant in-app feedback modal, which made the spec's "unreachable" claim
  false and advertised a flow the build cannot complete. The entry now runs
  `/feedback`, so it opens the public issue form like the command does.
- **`/feedback <text>` keeps the report.** GitHub issue forms ignore a URL
  body prefill, so the command copies the message to the clipboard before
  opening the issue-form chooser.
- **Web search and `deep-research` work again.** The Chutes router serves Chat
  Completions, not the OpenAI Responses API, so the old client hit
  `POST /v1/responses` and a 404 HTML page. With a Chutes base URL the
  `web_search` tool now queries the direct public search provider
  (DuckDuckGo's HTML endpoint), sends no Chutes credential to it, returns
  titles/URLs/snippets with the configured domain filters applied, and leaves
  model-hosted search intact for custom Responses-capable endpoints.
- **A build without a feedback backend no longer advertises `send_feedback`.**
  The tool is gated on the telemetry capability the Chutes distribution withholds,
  so its schema no longer costs ~1.2k prompt tokens on every turn while every call
  would be refused; the default catalog is 29 tools / 11,573 estimated tokens
  (was 30 / 12,784).
- **Media generation follows the live catalog.** `/imagine` and
  `/imagine-video` no longer pin a model name: a bare command lists the
  currently available image/video models, `<description>` lets the tool pick
  an available model, and `<model> <description>` (or `--model`) selects one
  explicitly. `generate_media` resolves catalog entries by Chutes chute id
  (the account `describe` endpoint 404s on slugs), classifies video before
  image so image-to-video chutes never serve image requests, and falls back
  only to available generation models of the requested kind.
- **Clearing the API key refreshes the model catalog.** The catalog credential
  refresh now keys off any credential change, so removing a key cannot leave
  the catalog on the stale `ApiKey` identity.

## [2.0.1] - 2026-10-23

### Fixed

- **`/model` lists the full catalog after the welcome-screen key.** The API-key
  path never refreshed the model-catalog credential, so the shell kept the
  `Session` auth it resolved at startup, every catalog fetch failed, and the
  picker offered only the bundled "Chutes Auto" route. Saving a key now
  re-resolves the catalog auth and refetches.

## [2.0.0] - 2026-10-22

### Breaking

- Chutes Build is now Chutes-branded end to end: CLI, TUI, environment variables, configuration keys, and the local wire use Chutes names. Local state and legacy configuration keys written by 1.7.2 and older are still read for compatibility.
- Upstream-only surfaces were removed, and a custom endpoint configured with a legacy base URL keeps working through the canonical `CHUTES_API_BASE_URL` setting.

### Fixed

- `models --json`, `setup --json`, and `trace --json` emit the documented JSON output and error envelopes.
- `update --check` reports release-channel failures as `HTTP <status>` without dumping raw response bodies.
- Key-save failures are reported in English with the path and OS error code, including guidance for Windows Controlled folder access.
- Session list, search, and delete run locally without contacting a remote session registry.

## [1.7.2] - 2026-10-19

### Fixed

- Chutes tools work right after welcome-screen login. The agent held the mid-session key only in its runtime slot while media, vision, account, document, embedding, and speech tools read plain env, so they failed until restart.
- `login` no longer echoes the key on a terminal. Terminal echo is disabled while the TTY prompt reads, and restored afterwards; piped input is unchanged.

## [1.7.1] - 2026-10-17

### Fixed

- `chutes.ai/setApiKey` no longer requires the login store: on builds without account login the key goes memory-only (runtime override visible to sampling resolution), since the client persists to its own key store first.
- `/apikey` text now states welcome-screen entry applies immediately and only changing an existing key needs a restart.

## [1.7.0] - 2026-10-17

### Added

- Interactive API-key entry, no dead ends. The welcome setup screen accepts the key inline (paste and submit validates it live against the Chutes API, saves it to the key store, and resumes the session); `chutes-build login` validates then saves (`logout` removes), and `/apikey` explains mid-session rotation (restart to take effect).

### Changed

- Media routes through Chutes-native `generate_media`. `/imagine` and `/imagine-video` gate on `generate_media` (live-catalog resolution with equivalent-model fallback); the legacy `image_gen`/`image_edit`/ `image_to_video`/`reference_to_video` tools default off (re-enable only via `CHUTES_BUILD_IMAGE_GEN=1`, `CHUTES_BUILD_IMAGE_EDIT=1`, `CHUTES_BUILD_VIDEO_GEN=1`, `[features]`, or remote flags, for xAI-compatible hosts).

## [1.6.0] - 2026-10-16

### Added

- Account dashboard from the API key alone. `chutes-build account` (human or `--json`) and the TUI `/account` command show the key's Chutes plan, quotas, usage windows, and PAYG credit, normalized from the account endpoints.
- Inference speed after every turn. Completed turns report output tokens per API second next to the elapsed time (`Worked for 12.4s · 38.2 tok/s`), the session usage totals gain a Speed row (per model when several were used), and API timing persists in the usage file.

## [1.5.1] - 2026-10-15

### Fixed

- Authentication is API-key-only: no login screen, ever. Starting without a key showed a login option that could only fail when no OAuth2 configuration was available.
- Terminal tab no longer says `grok`. The TUI title string is now `chutes-build` (or `<title> - chutes-build`), still within the 80-column guarantee.

## [1.5.0] - 2026-10-15

### Changed

- The Chutes ecosystem is now native to the agent. New agent-callable tools: document extraction from PDF/images (DocuExtract), speech transcription (AudioDojo STT), and text embeddings (Qwen3-Embedding-8B), joining image, video, music, image-edit, OCR, usage, browser, and Context7 tools.
- Reasoning registry refreshed against the live catalog. Qwen3.8 joins the verified `enable_thinking` toggle family; Kimi-K3, DeepSeek-V4-Flash, and Nemotron-3-Nano stay fail-closed (`Unknown`, no reasoning keys sent) until a chat-template switch is verified for them.

## [1.4.0] - 2026-09-03

### Fixed

- The Windows dev build no longer overflows its stack on startup. The 1 MiB main-thread reserve was too small for the opt-level-0 profile; the linker now reserves 8 MiB.
- Worktree detection keeps native path separators. git2 reports the common dir with forward slashes; the display name is re-assembled from native components so `~`-collapsed output matches local paths.

## [1.3.0] - 2026-08-25

### Added

- Opt-in model switching around plan mode. `[models] plan_model` switches to a stronger model when plan mode engages and `[models] build_model` back to a cheaper one when it exits; each direction fires only when its key is set, a key that resolves to nothing logs a warning and keeps the current model, and the mode change itself never fails because of it.

## [1.2.4] - 2026-08-24

### Changed

- Brighter welcome shimmer. The light sweep across the logo is clearly visible on a bright terminal too: peak strength doubled (0.33 → 0.60), a wider band and a longer sweep per cycle, deeper background breathing.

### Fixed

- The welcome wordmark no longer disappears on some consoles. Terminal detection used to suppress the Chutes Build logo entirely on hosts flagged as a legacy Windows console — a plain PowerShell launch could trip it, leaving the first screen without any identity.

## [1.2.3] - 2026-08-23

### Fixed

- Auto (Chutes Router) works without a dashboard-configured pool. The native `default` alias resolves only against a routing pool saved at chutes.ai/app; accounts without one got a raw `404 model not found: default`.

## [1.2.2] - 2026-08-23

### Changed

- Model routing targets Chutes' native grammar. The standalone router deployment the virtual `model-router` id pointed at no longer exists; routing is native to the inference host now — the saved-pool alias `default` (with optional `:latency` / `:throughput`), or inline comma-separated pools composed from CHUTES_ROUTING_POOL and CHUTES_ROUTING_STRATEGY.

### Fixed

- `update --check` works on Windows. The updater spawned bare `npm`, which does not resolve to `npm.cmd` there, so the version check always reported "program not found".

## [1.2.1] - 2026-08-22

### Fixed

- `du` works on Windows. Worktree-home resolution read `$HOME` directly, which is typically unset there, so `chutes-build du` aborted with "neither $CHUTES_BUILD_HOME nor $HOME is set"; the resolver now falls back to `std::env::home_dir()` (`%USERPROFILE%` on Windows), leaving Unix behavior unchanged.

## [1.2.0] - 2026-08-21

### Added

- Parallel media-generation calls are capped per tool name. image_gen/image_edit cap at 8 per model step and video-generation tools cap at 4; a burst at least twice the cap is discarded once and retried with a reminder, while any other over-cap keeps the first K and rejects the tail.

### Fixed

- `models` no longer fails with "unknown ACP extension method". The model-list client and handler had drifted onto different wire namespaces after the re-base; the client now sends what the handler registers (`chutes.build/models/list`).

## [1.1.0] - 2026-08-18

### Added

- Tool calls emitted as plain text are recovered. An open-weight model served through vLLM or SGLang can emit a well-formed tool call in its own chat-template syntax while the server-side parser returns an empty `tool_calls` array, so the turn ends having done nothing and the user sees raw markup.
- `/usage` reports cache effectiveness. A `cache_read_ratio` (cached read tokens divided by input tokens, clamped to `[0, 1]`) and per-call `cache_hit_calls` / `cache_miss_calls` counters join the token totals; the TUI usage block now shows the cached percentage and the hit count.

## [1.0.4] - 2026-08-12

### Added

- A failed `SKILL.md` read now says where that skill is actually registered, instead of a bare "does not exist".
- Every workspace RPC declares whether it reads or writes (`ACTIVITY`), and the proxy client can report the server binary's version.

## [1.0.3] - 2026-08-11

### Fixed

- Every model claimed a 256,000-token context. The catalog at `llm.chutes.ai/v1/models` publishes `context_length` per model; `parse_remote_model_value` looked for `contextWindow`, `context_window` and two `_meta` spellings, none of which Chutes sends, so all thirteen fell through to one default.
- Each model now carries its own output limit, from `max_output_length` — but only where that is *smaller* than the window.

## [1.0.2] - 2026-08-11

### Changed

- Silver is the brand accent. Not a rename of the green: in this palette one constant carried both the brand and the *meaning* of success and of a diff's insertion side.

### Fixed

- `/model` offered a single model. `ModelFetchAuth::resolve` treated any stored credential as a *session*, and logging in with an API key stores one — so `auth.json` holding a `chutes::api_key` entry sent the catalog fetch down the session path, which asks the router proxy.

## [1.0.1] - 2026-08-11

### Security

- The `agent serve` token comparison no longer rests on a function that disclaims the property it was chosen for. It used `ring::constant_time::verify_slices_are_equal`, which ring now deprecates as an "internal function not intended for external use with no promises regarding side channels" — while the reason for calling it at all is that `==` on `&str` returns at the first differing byte, and over a socket with no rate limit that leaks the token one byte at a time.

### Fixed

- The screen-mode settings described opening "plain grok", the welcome gate read "SuperGrok subscription required", and the feedback prompt opened with "You've been using Grok Code productively!".

## [1.0.0] - 2026-08-07

### Changed

- The coding-data retention row in settings is locked with a reason instead of offered: this build has no such control, and the extension behind the row already refused the call.

### Fixed

- Cloudflare edge failures (520–524, 529, 530) are retried instead of ending the turn, while origin-TLS 525/526 stay fatal.

## [0.4.3] - 2026-08-03

### Added

- Documented desktop control as an opt-in MCP integration, including what enabling it gives away, since no built-in tool captures the screen or synthesizes input.
- `streaming-json` now reports tool activity as `tool_call` and `tool_call_update` lines.

## [0.4.2] - 2026-08-01

### Added

- `/undo` is accepted as an alias for `/rewind`.

### Fixed

- Repeated-tool-call reminders are injected only after the preceding tool results are committed, preventing duplicate results from corrupting session history.

## [0.4.1] - 2026-07-26

### Added

- Remote ACP background terminal tasks now persist their cumulative output locally while they run; terminal results use the real remote exit status.
- Repeated identical tool calls are detected, warned about, and eventually stopped without emitting a misleading assistant response; repeated `true` no-ops use a shorter limit.

## [0.4.0] - 2026-07-23

### Added

- Machine-readable `--json` output for the model catalog and local session list/search/delete commands.
- Headless worktree creation, including `--worktree-ref`, and headless `--no-subagents` / memory controls.

## [0.3.0] - 2026-07-22

### Added

- Voice recording bar: an animated wave visual while the mic is capturing.
- Auto-update checks re-enabled (were previously hardcoded off regardless of config or CLI flag).

## [0.2.0] - 2026-07-22

### Added

- Chutes-native inference, model discovery, automatic routing, and fallback handling.
- Adaptive reasoning controls backed by a centralized model capability registry.
