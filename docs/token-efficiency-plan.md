# Token Efficiency Plan

## Implementation status (reviewed 2026-08-29)

The low-risk foundation is implemented:

- generated media now returns a compact model receipt while the complete typed
  metadata remains available to ACP and the TUI;
- project instructions keep verbatim delivery: exact-body compression was
  evaluated and rejected because instruction fidelity outranks the token
  saving, and the prompt-contract tests pin full content;
- prompt rendering records local numeric character/token estimates; existing
  per-turn signals already record provider input/cache/output tokens and TTFT.
- a deterministic local micro-benchmark compares the compact typed-media receipt
  against its legacy form, including an explicit content-preservation invariant.
- repeated identical tool-call signatures now receive one corrective reminder
  and terminate at a bounded threshold; repeated `true` no-ops stop earlier.

Workstream 1 progress (2026-08-26): a prompt-contract test now pins the
duplicate-paragraph invariant — no normalized policy paragraph may repeat
across the base prompt, subagent/apply-patch templates, and the
project-instructions boilerplate (census found the curated sources already
clean), and the standard primary render is pinned at 1297 estimated tokens
(ceiling 1300) so fixed policy text cannot silently re-bloat. The
named/hashed-section restructure and the ≥15% fixed-token reduction remain
the next steps, followed by workstream 2 (capability-scoped tool disclosure)
— the tool catalog, not the base prompt, dominates the per-turn fixed cost.

Workstream 1 re-baseline (2026-10-14): the upstream 1.0.45 template rebased
the fixed prompt to 2,236 estimated tokens (ceiling 2,250); compressing the
fork's `official_chutes_sources` block to one tight paragraph with identical
policy coverage cut it to 2,161 (ceiling 2,175, −75 tokens every turn).

Workstream 2 baseline (2026-08-26): finalizing the default toolset measures
the full per-turn catalog at 11,170 estimated tokens across 24 tools
(`builder::tests::tool_catalog_token_budget`, ceiling 11,200). The top three
definitions — browser (1,318), spawn_subagent (1,200), workflow (1,112) —
carry a third of the cost, and their weight is JSON schema plus parameter
descriptions, not prose; trimming prose alone cannot reach the target, so
the deferred-loading architecture (short stable summaries in the initial
schema, full details on demand) is where the reduction lives.

Workstream 2 increment 1 (2026-08-30): the default toolset configures
`browser`, `spawn_subagent`, and `workflow` to export compact schemas — every
recursive `description`/`examples` field is dropped from the exported copy,
while parameter names, types, enum values, `required`, and union members
survive, and dispatch keeps validating against the untouched canonical
`input_schema`. The measured catalog drops 11,170 → 9,877 estimated tokens
(−11.6%) and the budget test's ceiling drops to 9,900 so the fixed cost cannot
silently re-bloat. Aggregate savings land on every turn; the "detail on
demand" meta-tool and capability-based filtering remain the next steps.

Workstream 2 re-baseline (2026-10-14): the 1.0.8-era census and compact-schema
export were both lost in the 1.0.12 sync, so the catalog grew unpinned across
three upstream syncs. The census is re-ported onto the 1.0.45 tree
(`builder::tests::tool_catalog_token_budget`, now building through the
production test helper): 12,784 estimated tokens across 30 tools (ceiling
12,820). Top three are browser (1,318), send_feedback (1,269, new upstream
addition), and extract_document (803). The four Phase 2 ecosystem tools
(extract_document, generate_media, embed_texts, transcribe_audio) cost 2,363
tokens per turn combined — 18% of the catalog. Their weight is JSON schema
plus parameter descriptions, so the compact-schema re-port (deferred-loading
architecture) is still where the reduction lives; it needs a fresh port onto
the 1.0.45 `ToolConfig` contract and stays follow-up work.

Workstream 2 increment (2026-10-23, 2.0.2): `send_feedback` is now gated on
the telemetry capability. The Chutes build withholds telemetry, so the tool
could only return a refusal while its schema cost 1,269 estimated tokens on
every turn; the default catalog drops 12,784 / 30 tools -> 11,573 / 29 tools
(-1,211 tokens, -9.5%) and the budget ceiling follows to 11,700. Distributions
that do serve feedback keep the tool unchanged.

Workstream 2 increment (2026-10-24, 2.0.3): compact schema export is re-ported
onto the current `ToolConfig` contract for the four heaviest prose schemas.
`browser`, `extract_document`, `generate_media`, and `scheduler_create` drop
nested `description`/`examples` keys from the model-facing definition while
dispatch still validates the canonical `input_schema`; parameter names, types,
enums, `required`, and union members are untouched. The default catalog drops
from 11,573 to 10,239 estimated tokens across 29 tools (-11.5%, -1,334 tokens
per turn) and the budget ceiling follows to 10,300.

Workstream 1 platform-knowledge increment (2026-10-24): the fixed prompt gains
a compact `<chutes_platform>` map (both host planes, the single API key, the
catalog as the source of truth, saved and inline `:latency`/`:throughput`
routing) plus one work_policy rule telling the model to batch independent tool
calls, which the dispatch layer already runs in parallel. The standard primary
render re-baselines from 2,161 to 2,286 estimated tokens (ceiling 2,300), and
the same block points at the new bundled `chutes-platform` skill, taking it to
2,311 (ceiling 2,325). A second bundled skill, `chutes-build-harness`, gives the
model the harness's tools, permission modes, commands, config locations, and a
failure-recovery matrix on demand; one pointer in the same block takes the
render to 2,359 (ceiling 2,375). Both pointers name the bundled SKILL.md paths,
so they work in every toolset whether or not a skill tool is advertised, taking
the render to 2,392 and, with the pointer explicitly scoped to CLI questions as
well as failures, 2,408 (ceiling 2,420). Both skills are loaded only when needed and
are shadowable by user or repository skills, so this is the complete fixed-cost
increase, paid back on any turn that avoids a tool round trip or an unnecessary
web search.

Workstream 2 increment (2026-12-19): progressive built-in tool disclosure is
in place. The default token-budget harness exposes 16 tools / 5,795 estimated
tokens from a full built-in catalog of 28 tools / 9,663 estimated tokens;
browser, scheduler, update_goal, Context7, OCR and media tools are deferred.
`search_tool` searches those built-ins alongside MCP, marks matched deferred
tools loaded, and appends them after the stable core schema on the next model
step (including within the same turn). The core schema stays in its original
order, the full registry and permissions are unchanged, and loaded names are
re-seeded from restored history. Workflow, task and monitor remain exposed
because prompt and reminder text names them directly. The task benchmark
corpus cannot yet attribute a real TTFT change to this increment; that
measurement remains follow-up work.

No model, reasoning level, validation evidence, or answer-quality setting is
reduced by these changes. The full task benchmark corpus, capability-scoped
tool-result budgets, content-hash context reuse, structured conversation
deltas, and the release gate remain follow-up work; the targets below are not claimed as
achieved yet.

Run the implemented micro-benchmark locally with:

```powershell
cargo run -p chutes-agent --example token_efficiency_benchmark --quiet
```

It uses built-in synthetic fixtures, prints JSON, performs no network access,
and reads no repository source or user prompts.

## Objective

Reduce input tokens, time to first token, and avoidable model work without
lowering answer quality, silently changing reasoning modes, or hiding evidence
needed for safe coding decisions.

The optimization target is the complete agent workload: main-loop prompts,
tool results, repository context, compaction, advisor calls, and subagent
handoffs. Output brevity alone is not a sufficient optimization.

## Non-negotiable quality constraints

- Preserve the user's selected model and reasoning mode.
- Do not lower validation, truncate error evidence, or omit requested detail to
  meet a token target.
- Keep full tool artifacts locally when their inline representation is reduced.
- Measure success on task completion and regression suites, not token counts in
  isolation.
- Keep metrics local and free of prompt, secret, and source-content payloads.

## Baseline and measurement

Add a local per-turn efficiency record containing only numeric and categorical
metadata:

- model and route selected;
- input, cached-input, reasoning, and output tokens when reported;
- estimated tokens by prompt section;
- time to first token, total latency, and streaming throughput;
- tool-call count and inline tool-result bytes;
- compaction count and before/after token estimates;
- fallback, advisor, and subagent counts;
- task outcome from deterministic checks where available.

Aggregate this data only through an explicit local diagnostic command. Never
send it to Chutes Build or third-party telemetry services.

## Workstreams

### 1. Stable prompt core

Build the system prompt from named, hashed sections. Keep the stable safety and
agent contract first, followed by session-specific sections. Remove repeated
policy text across the base prompt, project instructions, subagent templates,
and tool guidance. Add snapshot tests that fail when duplicate normalized
paragraphs reappear.

Success criterion: at least 15% fewer fixed prompt tokens with identical policy
coverage in prompt-contract tests.

### 2. Capability-scoped tool disclosure

Expose only tools available in the active mode and defer long instructions
until the relevant tool, skill, MCP server, or media workflow is selected.
Preserve short, stable tool summaries in the initial schema and load detailed
operating guidance on demand.

Success criterion: tool-definition tokens scale with active capabilities, not
with the total installed ecosystem.

### 3. Repository context selection

Prefer the existing codebase graph, symbol boundaries, focused search results,
and changed hunks over whole-file replay. Cache immutable file excerpts by
content hash within the session and reference unchanged evidence instead of
re-inserting it. Invalidate entries when file identity or content changes.

Success criterion: repeated edits to the same area do not resend unchanged
files, while repository-grounded evaluation accuracy remains unchanged.

### 4. Tool-result budgets with durable artifacts

Give each tool a typed inline budget. Deduplicate search matches, collapse
repeated diagnostics, and summarize long command or MCP output while retaining
the complete raw result in the existing local artifact storage. The model must
receive the artifact path, truncation reason, retained ranges, and a supported
way to retrieve more.

Success criterion: no unmarked truncation and at least 30% fewer tool-result
tokens on log-heavy benchmark tasks.

### 5. Incremental conversation state

Stop re-describing stable task state every turn. Maintain a compact structured
state containing the objective, accepted constraints, decisions, changed
files, verification evidence, and remaining work. Include only deltas plus the
small current state in normal turns.

Success criterion: a 20-turn coding session grows sublinearly when the working
set is stable.

### 6. Evidence-preserving compaction

Tune the existing compaction system around structured state. Summaries must
retain exact file paths, commands, failures, decisions, and unverified claims.
Large historical evidence remains recoverable through local compaction
segments instead of being copied into every post-compaction turn.

Success criterion: post-compaction task completion matches the uncompressed
baseline, with no increase in repeated reads or forgotten constraints.

### 7. Advisor and subagent handoffs

Send workers a minimal task capsule rather than the full main transcript. A
capsule contains scope, relevant constraints, selected evidence references,
expected output, and budget. Workers return structured findings with artifact
references; the orchestrator merges findings once and removes duplicates.

Success criterion: parallel execution consumes fewer aggregate input tokens
than sequential full-transcript replay for the same decomposed task.

### 8. Provider-aware caching

Record provider-reported cached tokens and keep cacheable prompt prefixes
stable. Do not assume a Chutes model or route supports a specific cache-control
extension. Enable model-specific wire fields only when the live capability
contract explicitly advertises them.

Success criterion: supported routes show higher cache reuse without changing
requests sent to routes that do not advertise caching.

### 9. Output discipline

Default to outcome-first, non-repetitive answers while honoring requests for
detail. Avoid restating plans, logs, and diffs already visible to the user.
This is presentation discipline, not a hidden output-token cap.

## Benchmark suite

Create reproducible local scenarios for:

1. small bug fix with one regression test;
2. repository-wide investigation;
3. long failing build output;
4. documentation lookup with Context7 and official sources;
5. advisor-assisted architecture decision;
6. three-worker parallel implementation;
7. image/video generation followed by inspection;
8. a 20-turn session crossing the compaction threshold.

Compare the baseline and candidate on median and p95 input tokens, time to first
token, total latency, tool calls, compactions, deterministic test results, and a
fixed quality rubric.

## Delivery order

1. Instrument local measurements and freeze the benchmark corpus.
2. Remove prompt duplication and scope tool disclosure.
3. Add typed tool-result budgets and content-hash reuse.
4. Introduce structured conversation state and compact worker capsules.
5. Tune compaction and provider-aware caching from measured results.
6. Enable optimizations by default only after quality and safety gates pass.

## Release gate

The first release should target at least 25% fewer median input tokens and 20%
faster median time to first token on the benchmark suite, with no regression in
deterministic task success, safety decisions, or reviewer-rated output quality.
Results must be published as local reproducible benchmark data, not marketing
estimates.
