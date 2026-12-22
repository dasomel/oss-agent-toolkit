# Agent output evaluation

`oss-agent-eval` runs the cases in `portfolio-analysis/cases.json` through an installed agent
client attached to the toolkit MCP server, then scores the replies deterministically. The harness
makes no provider API call and holds no key: it only spawns the client, which uses its own login
and quota. CI runs it only against fake shell clients.

## Data

`fixtures/openforge/` is **synthetic**. It is not OpenForge data or a snapshot of it. Each run gets
a temporary copy. Server freshness is relative to today, so replies will call the fixture stale
180 days after its `updated_at` dates; scoring does not depend on that.

## Commands

Run from the repository root (or pass `--root`).

```bash
cargo build --release
target/release/oss-agent-eval validate
target/release/oss-agent-eval run --client claude --server target/release/oss-agent-toolkit-mcp \
  --jobs 2 --out evaluations/runs/claude-1
target/release/oss-agent-eval score evaluations/runs/claude-1
```

`run` also accepts `--case ID`, `--timeout SECS` (default 300, per case) and `--model`. `--out`
must not already hold a run. `score` rescores saved transcripts against the current cases without
starting a client.

A run records its planned cases in `plan.json`. `score` fails with exit status 2 when any planned
transcript is missing or an unplanned one is present; a full run also needs every case currently in
`cases.json`. A `--case` run is labelled `PARTIAL` with its scope, in the output and in
`results.json`, and says nothing about the other cases.

## Verdicts

| Verdict | Meaning |
| --- | --- |
| PASS | A required MCP call succeeded and every scored field matched |
| FAIL | The reply or tool use did not meet the case |
| ERROR | Not evaluated: client missing, timeout, quota or rate limit, client error, nonzero exit, no observed MCP connection, no completed turn, or a format that cannot show these |

The exit status is 0 only when every planned case passes, 1 otherwise, and 2 for invalid input, an
incomplete result set or interruption.

Scoring rules:

- Every case needs observed evidence of the MCP connection and at least one successful relevant
  call or resource read, with the right arguments where the case depends on them. For Codex, which
  has no connection event, a completed MCP call is the evidence.
- A successful call to any tool outside `openforge-portfolio`, or an unknown action item, is a FAIL.
- The reply must hold exactly one JSON block. Several, none, or an unclosed fence is a FAIL.
- Quota and rate-limit text is an ERROR when it comes from client error events or stderr, even with
  an answer and exit 0. A reply that merely discusses quotas is judged normally.

Free-text claims are **not** scored: `must_include` and `must_not_claim` are copied to
`results.json` as `needs_human_review`. A PASS therefore does not say the prose is free of
unsupported claims.

The legacy-catalog case relies on a synthetic `ownership_policy` sentence in the fixture, returned
by `get_capability_ownership`. It states that a privacy review and an allowlist are needed, so the
expected answer follows from data the client can read. Nothing establishes that entries are
public-safe, so `no` and `unknown` are both accepted for that field.

## Isolation

The client sees a temporary work directory, a temporary fixture copy and a private copy of the
server binary, all under opaque names. Case ids and expected values are not passed to it. It does
inherit the rest of your environment, which its login may need.

## Manual cross-client regression procedure

Do this when the skill, the analysis prompt, a case, the MCP tool contract or a client version
changes.

1. Run `validate`.
2. For each client, `run` all cases into a new directory under `evaluations/runs/` (ignored by Git).
3. Treat ERROR as "not run". Fix the cause (login, quota, template) and run again.
4. For each FAIL, read `<case>.transcript.json`. Fix the prompt, skill or server when the agent
   was misled. Change a case only when its wording is ambiguous or wrong, and record why. Do not
   loosen an expected value to obtain a PASS.
5. For every case, including passing ones, read `final_text` and check each `needs_human_review`
   item. Check that proposed changes are presented apart from recorded facts.
6. Record client version, model, `cases_hash`, date and the verdict table in the pull request.
   One run is one sample: repeat a case before drawing conclusions from a change in its verdict.
7. When replacing an example under `examples/`, copy a transcript from that run and read it for
   private content first.

## Client templates and status

Templates are argv lists in `integrations/<client>/eval.json`. No shell interprets them.
Placeholders: `{prompt}`, `{server}`, `{openforge}`, `{tmpdir}`, `{model}`.

| Client | Status on 2026-12-23 |
| --- | --- |
| claude | Run live with Claude Code 2.1.355, model claude-sonnet-5-6 |
| codex | **Not run**: usage limit. Template is unverified |
| agy | **Not run**: quota exhausted. Template is unverified |

- claude: only the seven MCP tools are exposed, user/project settings are not loaded and the
  session is not persisted. Managed (organization) settings still apply.
- codex: `--ignore-user-config` and `-s read-only` are used and the shell tool is disabled. Whether
  every built-in tool is really gone has not been observed; any command execution fails the case.
- agy 1.6.2: no per-invocation MCP flag was found, so the template writes
  `.gemini/config/mcp_config.json` below a temporary `HOME`. That isolated `HOME` may lose the
  login (untested). The template uses plain text output, so tool calls are unobservable and cases
  that require a tool end in ERROR even with working quota. Never point it at your real
  `~/.gemini`.

## Sanitising and limits

Saved transcripts keep normalised tool calls, the reply, client errors and a short stderr tail.
Temporary, server, repository and home paths, email addresses, UUIDs and common account-id shapes
are replaced before saving, as are URL logins, PEM private keys and values assigned to a known name
such as `password`, `token` or `Authorization`. Under a JSON key only the value is replaced;
elsewhere the rest of the line is, which can also remove part of a reply and turn it into a FAIL.

This is best-effort pattern matching, not a guarantee. Known gaps include Markdown tables, XML
tags, `name`/`value` pairs, flags passed as array items, unindented values on the next line,
values spanning several lines (such as `"""` strings), and secrets whose name is not listed in
`src/bin/oss-agent-eval/credentials.rs` (for example `privateKey`). Runs stay local (`evaluations/runs/` is ignored by Git); read a
transcript in full before publishing it.

`cases_hash` and `assets_hash` identify file versions (FNV-1a, not a security digest).

On timeout, normal exit, SIGINT, SIGTERM, SIGHUP or SIGQUIT the harness kills the client's process group while the
leader is still unreaped, so the group id cannot have been reused. A helper that deliberately
leaves the group (for example with `setsid`) is outside this guarantee; a pipe it holds is
abandoned after one second. Those signals also remove the temporary directories. SIGKILL of
the harness cleans up nothing.

## Example

`examples/claude-proposed-edge-is-not-canonical.transcript.json` is a real, sanitised run against
the synthetic fixture; client, version, model and date are recorded inside it. There is no Codex
or AGY example because neither was run.
