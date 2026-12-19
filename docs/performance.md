# Performance and latency

Chutes Build targets the fastest practical time to first token (TTFT) and the
fewest round trips when Chutes is the inference provider. This page covers what
to measure, the benchmark included in the repository, and the fixed costs the
client controls.

## Measure the provider, not the TUI

The TUI adds render and input cost, so provider measurements use the same
streaming chat-completions contract directly:

```powershell
$env:CHUTES_API_KEY = "cpk_..."
python scripts/bench_chutes.py --model default:latency
python scripts/bench_chutes.py --model default --runs 3
python scripts/bench_chutes.py --model zai-org/GLM-5.2-TEE --runs 5
```

The script prints JSON per run plus medians:

- `ttft_median_ms`: time from request start to the first content delta.
- `itl_median_ms`: median interval between content-bearing chunks.
- `total_median_ms`: full stream time for the requested `--max-tokens`.
- `chunks_median` / `characters_median`: output shape, so runs stay comparable.

Compare routing strategies with the same prompt and model pool. `default:latency`
selects the pool member with the fastest first token, `default` is sequential
failover, and a single concrete model id bypasses routing. A model id with a
`:latency` or `:throughput` suffix is an inline pool; see
`crates/codegen/chutes-pager/docs/user-guide/25-chutes-ecosystem.md`.

Do not benchmark with a cold prompt cache and a warm one as if they were the
same: the first run pays full prefill, later runs can read the cached prefix.
Run `--runs 3` and compare the median, and restart the script between cache
conditions.

## Fixed costs Chutes Build controls

- Tool catalog: 16 exposed tools / 5,795 estimated tokens in the default
  token-budget harness, from a full built-in catalog of 28 tools / 9,663
  estimated tokens. Optional built-ins (browser, media, schedulers, Context7
  and update_goal) are deferred until `search_tool` finds them; loaded tools
  are appended to the next model step. The 2.0.3 compact schema export still
  removes nested `description`/`examples` fields for `browser`,
  `generate_media` and `scheduler_create`; dispatch still validates against
  the full schema.
- System prompt: 2,311 estimated tokens, including the Chutes platform map and
  the work-policy batching rule. Full platform knowledge is a bundled skill
  loaded on demand, not fixed prompt text.
- Tool loop: independent tool calls are issued in one response and dispatched
  concurrently, so a multi-read or multi-search step costs one model round trip
  instead of several.
- Streaming: the sampler keeps a shared HTTP/2 pool with keepalive, TCP no-delay,
  transport prewarm, and an HTTP/1.1 fallback. Prompt/tool prefixes are stable
  across turns so Chutes prompt caching can discount cache reads.

Capability-scoped disclosure now covers the optional built-ins while keeping
the full registry and its permissions intact. Workflow, task and monitor stay
exposed because prompt and reminder text names them directly. The remaining
token-efficiency workstreams are tracked in `docs/token-efficiency-plan.md`.

## Reading the result

A slow TTFT with a short prompt points at routing, model load, or the provider,
not at the client. A slow TTFT with a long prompt points at prefill size: check
the prompt and catalog estimates above, and whether cache reads were reported.
ITL is dominated by the provider's decode speed; the client-side budget is the
stream parser, which tests pin separately. Never report a speed claim without a
fresh run of this script and the exact model or routing string used.

## Footprint and startup baseline

Snapshot 2026-12-17, against the published 2.0.11 artifacts and the Windows x64
release executable from the GitHub release. Host: AMD Ryzen 9 7900X, 31.1 GB
RAM, Windows 11 Pro, PowerShell 7. `--version` and `--help` were measured after
one warm-up, using `Measure-Command` around the process; values are milliseconds.

| Metric | Baseline |
| --- | ---: |
| Windows x64 release executable | 139,591,680 bytes |
| Windows x64 `.tgz` package | 58,183,581 bytes |
| Linux x64-gnu release executable | 164,019,552 bytes |
| Linux x64-gnu `.tgz` package | 66,052,832 bytes |
| `--version`, 10 runs, median | 16.04 ms |
| `--help`, 5 runs, median | 15.39 ms |

Interactive startup was measured in a Linux container on the same host
(`rust:1.94-bookworm`, Debian bookworm), with a repository fixture made from
`git archive HEAD` at commit 4600c048 and the stripped Linux binary
(163,842,648 bytes; the published asset is 164,019,552 bytes). Five runs per
mode, terminal 120x50, default seed: medians in milliseconds.

| Probe metric | Cold | Resume (`--seed-turns 12`) |
| --- | ---: | ---: |
| `first_byte_ms` | 36 | 33 |
| `first_frame_ms` | 178 | 166 |
| `welcome_ms` | 178 | 204 |
| `interactive_ms` | 184 | 224 |
| `keystroke_latency_ms` | 5 | 21 |
| `frames_to_interactive` | 2 | 4 |
| `resume_updates_bytes` | 0 | 51,562 |

`startup-tui-probe` lives in `chutes-pager-pty-harness`; do not compare these
numbers with a different terminal size, fixture or profile. Working set at
idle welcome and after resume is still unmeasured; add it before using memory
as a success criterion. The same source also builds on Windows only after the
local MSVC D8050 failure is resolved; this Linux baseline does not depend on
that host.

After removing Sentry and the `ErrorReporting` capability (2026-12-18), the
same stripped Linux binary measured 163,424,888 bytes, 417,760 bytes less than
the 2.0.11 baseline. That is a real saving but only about 0.25%; the binary
target needs substantially more removal or build-level work.

After removing the external OTLP layer and its export code (2026-12-18), the
same measurement is 162,472,280 bytes: 1,370,368 bytes below baseline, about
0.84%. The build is still far from the 10% target.

After the upstream-only cleanup (relay/remote control, session sharing, bot-relay,
automatic self-update and the trace command's cloud upload branch), the same
stripped Linux binary measured 160,791,672 bytes: 3,050,976 bytes below
baseline, about 1.86%. The 10% target is still not reached.
