# Phase 7-8 Completion And Remaining PRD Plan

Date: 2026-05-27

The previous "next phase" focused on turning the read-only/comment MVP into a daily-use Jira CLI. That implementation is now in place for the main command surface: issue mutations, full comment CRUD, worklogs, attachments, and metadata reads.

## Implemented In This Phase

- `jira issue create/edit/delete/assign/transitions/transition/link/unlink`
- `jira comment view/update/delete` plus visibility support for add/update
- `jira worklog list/view/add/update/delete/total`
- `jira attachment list/upload/download/delete`
- `jira project list/view/components/versions`
- `jira field list/view`
- `jira user search/view/current`
- Common mutation helpers for explicit stdin reads, ADF body conversion, `--set field=value`, visibility parsing, destructive confirmations, and safe attachment filenames
- Jira REST wrappers for issue, comment, worklog, attachment, project, field, and user endpoints
- Wiremock coverage for representative create, transition, destructive guard, comment update, worklog, metadata, and attachment flows

## Production Gaps Before Beta

These are the remaining hardening items from the same phase. They should land before calling the CLI beta-ready.

1. Retry and rate limiting
   - Extend the shared retry/backoff behavior with configurable limits from `config.toml`.
   - Add integration coverage for 429/503 retry paths against Wiremock.
   - Add command-level controls only if a real workflow needs them.

2. Debug and diagnostics
   - Extend `--debug-curl` coverage to every API-backed command.
   - Add `jira auth doctor` to report missing site, auth mode, scopes where discoverable, and profile health.
   - Keep secrets redacted in every diagnostic path.

3. CI hardening
   - Add workflow validation through `actionlint` or an equivalent pinned tool.
   - Add a release smoke job that downloads the packaged binary and runs `--version`, `--help`, and manpage generation.
   - Decide whether GitHub Actions refs stay on major tags or are SHA-pinned with automated updates.

4. Documentation
   - Update `README.md` examples for the new write commands.
   - Add `docs/auth.md` covering API tokens now and the OAuth decision tree.
   - Add `docs/agent-integration.md` with JSON/JSONL examples and `--no-input` guidance.

## Next PRD Phase Plan

The release-blocking version of this plan now lives in [pre-release-roadmap.md](pre-release-roadmap.md). Keep this section as the short phase summary, and use the roadmap for implementation sequencing, test gates, and release acceptance.

### Phase 9: Bulk Operations

Goal: make backlog triage reliable for humans and agents.

Tasks:

- Add `jira issue bulk-transition`, `bulk-edit`, `bulk-assign`, `bulk-comment`, `bulk-link`, and `bulk-delete`.
- Accept issue keys from flags, files, JSONL, or explicit `--jql`.
- Emit JSONL progress events in non-TTY mode.
- Support bounded concurrency with per-issue retry and partial failure reporting.
- Keep `--dry-run` as an affected-set preview.

Acceptance:

- Bulk commands continue after per-issue failures.
- Exit code reflects the highest severity encountered.
- Tests cover mixed success/failure, 429 retry, and non-interactive delete guards.

### Phase 10: Cache And Dynamic Completions

Goal: make custom fields, projects, users, transitions, and Agile metadata fast and predictable.

Tasks:

- Add SQLite cache at the configured cache path.
- Cache fields, projects, users, transitions, boards, sprints, and custom field mappings.
- Add `jira cache info`, `jira cache refresh`, and `jira cache clear`.
- Resolve human field names to `customfield_*` IDs for create/edit/bulk commands.
- Add dynamic completions backed by the cache.

Acceptance:

- Cache invalidation is deterministic and inspectable.
- Dynamic completions degrade gracefully when the cache is missing.
- Field-name ambiguity errors show candidates.

### Phase 11: Agile API

Goal: support sprint and board workflows without relying on fragile JQL shortcuts.

Tasks:

- Add `jira board list/view`, `jira sprint list/view/current/previous`, and epic reads.
- Resolve `@current-sprint` through board/profile context.
- Add board default configuration per profile.
- Normalize Agile objects for stable JSON output.

Acceptance:

- Current sprint resolution is deterministic.
- Ambiguous board resolution errors with candidates.
- Agile commands are covered by Wiremock fixtures.

### Phase 12: OAuth 3LO

Goal: support interactive desktop auth without weakening automation auth.

Tasks:

- Complete the Atlassian 3LO spike before implementation.
- If Atlassian still requires confidential-client token exchange, support user-provided `client_id` and `client_secret` or a product-owned app model.
- Resolve `cloud_id` from `accessible-resources`.
- Route OAuth Jira calls through `https://api.atlassian.com/ex/jira/{cloudId}/rest/...`.
- Implement login, refresh, logout, status, and profile switching.

Acceptance:

- No PKCE-only flow ships unless Atlassian documents public-client support.
- Token refresh rotation is tested.
- API-token and OAuth profiles can coexist.

### Phase 13: MCP Server

Goal: expose the stable CLI/API layer to coding agents.

Tasks:

- Add `jira mcp serve` over stdio JSON-RPC.
- Reuse normalized models and command execution paths where possible.
- Expose search, issue view, comment, transition, worklog, and metadata tools first.
- Add installation docs for Codex, Claude Desktop, Cursor, and Claude Code.

Acceptance:

- MCP tool schemas stay aligned with CLI output models.
- Protocol tests cover initialization, tool listing, tool calls, and error mapping.
- Agent examples avoid interactive prompts and hidden stdin.

## Verification Gate

Run this gate before merging each phase:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo audit
cargo build --release
./target/release/jira --help >/dev/null
./target/release/jira --version
./target/release/jira completions man --dir /tmp/jira-man
test -s /tmp/jira-man/jira.1
```
