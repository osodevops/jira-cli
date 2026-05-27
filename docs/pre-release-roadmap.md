# Pre-Release Roadmap

Date: 2026-05-27

This roadmap covers the release blockers the project should finish before a first production release:

- OAuth 2.0 3LO
- SQLite cache and dynamic completions
- Bulk operations
- Agile board, sprint, and epic commands

The implementation can run in two lanes:

- Auth lane: OAuth 3LO and profile/base-URL handling.
- Product lane: cache foundation, Agile commands, then bulk operations.

Do not cut a production release until both lanes pass the release-candidate gate at the end of this document.

## Implementation Status

As of 2026-05-27, the release-blocking implementation items in this roadmap are present in the codebase:

- OAuth 2.0 3LO login/refresh with Atlassian gateway routing.
- SQLite metadata cache, cache commands, and cache-backed dynamic completion candidates.
- Jira Software board, sprint, and epic commands plus concrete sprint JQL macros.
- Bulk operations with bounded concurrency, dry-run previews, partial-failure summaries, and issue-command aliases.

Keep the release-candidate gate below as the final verification checklist.

## Current OAuth Finding

Atlassian's current Jira Cloud 3LO documentation describes OAuth 2.0 authorization-code grants and shows refresh-token exchange with `client_id`, `client_secret`, and `refresh_token`. It also documents `GET https://api.atlassian.com/oauth/token/accessible-resources` for site selection and Jira API calls through `https://api.atlassian.com/ex/jira/{cloudId}/...`.

Plan from that finding:

- Do not ship a secretless PKCE-only native-client flow unless Atlassian documents it.
- Support API-token auth for automation as the stable non-interactive path.
- For OAuth 3LO, support either user-provided `client_id`/`client_secret` or a future product-owned confidential-client broker. For this repository, implement the user-provided confidential-client path first because it is testable and does not embed a client secret in the binary.

Primary docs:

- Atlassian OAuth 2.0 3LO apps: <https://developer.atlassian.com/cloud/jira/software/oauth-2-3lo-apps/>
- Atlassian OAuth scopes: <https://developer.atlassian.com/cloud/jira/platform/scopes-for-oauth-2-3LO-and-forge-apps/>

## Release Ordering

### Phase A: OAuth 3LO Foundation

Goal: allow interactive users to authenticate without API tokens while keeping CI/agent auth deterministic.

Implementation tasks:

- Add dependencies: `oauth2`, `tiny_http`, `open`.
- Extend profile config:
  - `auth_method = "oauth"`
  - `cloud_id`
  - `site_url`
  - `client_id`
  - no plaintext `client_secret` in config; read from env or secure token store.
- Extend secure token storage to support:
  - access token
  - refresh token
  - expiry
  - scopes
  - OAuth client metadata reference
- Add auth commands:
  - `jira auth login`
  - `jira auth refresh`
  - `jira auth logout`
  - `jira auth status`
  - `jira auth doctor`
- Implement login flow:
  - generate CSRF `state`
  - start localhost callback server
  - open browser
  - exchange code at `https://auth.atlassian.com/oauth/token`
  - call `accessible-resources`
  - select a site if multiple resources are returned
  - store `cloud_id`, normalized site URL, token expiry, and refresh token
- Add an API base abstraction:
  - `SiteBase("https://example.atlassian.net")` for API-token/basic auth
  - `GatewayBase("https://api.atlassian.com/ex/jira/{cloudId}")` for OAuth
  - remove ad hoc URL construction from endpoint callers
- Refresh expired OAuth tokens automatically before a request.
- Handle refresh token rotation.
- Keep `JIRA_TOKEN` override behavior for automation.

Acceptance criteria:

- OAuth and API-token profiles can coexist.
- `jira --profile oauth-prod issue view KEY` routes through Atlassian gateway URLs.
- `jira --profile token-prod issue view KEY` routes through the site URL.
- `auth doctor` reports token expiry, cloud ID, scopes, and resource URL.
- Refresh-token rotation is covered by tests.
- Missing `client_secret` produces a clear setup error.
- No token or secret appears in JSON output, logs, debug curl output, or config files.

Tests:

- Wiremock login callback and token exchange.
- Wiremock refresh flow with rotated refresh token.
- Wiremock `accessible-resources` with one site and multiple sites.
- Profile switching between API-token and OAuth.
- Error mapping for denied consent, invalid state, token exchange failure, refresh failure, and missing cloud ID.

Docs:

- Add `docs/auth.md`.
- Document user-provided Atlassian 3LO app setup.
- Document why PKCE-only is not shipped unless Atlassian documents it.

### Phase B: SQLite Cache And Dynamic Completions

Goal: make metadata lookup, custom fields, transition resolution, and shell completion fast and deterministic.

Implementation tasks:

- Add dependencies: `rusqlite` with bundled SQLite, `time` or existing `chrono` for timestamps.
- Add `src/cache` module:
  - connection lifecycle
  - schema migrations
  - stale/TTL policy
  - profile/site namespace
  - lock handling
- Cache tables:
  - `metadata_state(profile, site, schema_version, last_refresh_at)`
  - `projects(profile, site, id, key, name, type, raw_json, updated_at)`
  - `fields(profile, site, id, name, custom, schema_type, raw_json, updated_at)`
  - `users(profile, site, account_id, display_name, email, active, raw_json, updated_at)`
  - `transitions(profile, site, issue_type_or_key, id, name, to_status, raw_json, updated_at)`
  - `boards(profile, site, id, name, type, project_key, raw_json, updated_at)`
  - `sprints(profile, site, id, board_id, name, state, start_date, end_date, raw_json, updated_at)`
  - `epics(profile, site, id, key, name, done, raw_json, updated_at)`
- Add cache commands:
  - `jira cache info`
  - `jira cache refresh`
  - `jira cache refresh fields|projects|users|boards|sprints`
  - `jira cache clear`
  - `jira cache path`
- Add custom-field resolution:
  - `jira issue create --field "Customer Tier=Gold"`
  - ambiguity errors with candidate IDs
  - stable fallback to explicit `customfield_*`
- Add dynamic completions:
  - project keys
  - field names and IDs
  - users/account IDs
  - issue statuses/transitions
  - board names/IDs
  - sprint names/IDs
- Completion behavior must degrade gracefully when cache is missing or stale.

Acceptance criteria:

- Fresh install works without a cache.
- `jira cache refresh` works against Wiremock fixtures.
- Dynamic completions do not hit the network.
- Field-name ambiguity errors show candidates.
- Cache is namespaced by profile and site.
- Cache schema migration is tested.

Tests:

- Migration from empty DB to latest schema.
- Cache clear/info/path.
- Field resolution with exact match, case-insensitive match, ambiguity, and missing field.
- Completion generation with populated and missing cache.
- Cache namespace isolation for two profiles.

Docs:

- Add cache section to README.
- Add `docs/cache.md`.
- Document TTL, refresh strategy, and privacy expectations.

### Phase C: Agile Board, Sprint, And Epic Commands

Goal: support sprint workflows through the Jira Software Agile REST API instead of fragile JQL shortcuts.

Implementation tasks:

- Add Agile API base support:
  - site auth: `https://{site}/rest/agile/1.0/...`
  - OAuth auth: `https://api.atlassian.com/ex/jira/{cloudId}/rest/agile/1.0/...`
- Add endpoint wrappers:
  - boards list/view/config/backlog
  - sprints list/view/current/previous/create/start/close/move/add-issues/remove-issues
  - epics list/view/add-issues/remove-issues/rank
- Add commands:
  - `jira board list`
  - `jira board view <board-id>`
  - `jira board config <board-id>`
  - `jira board backlog <board-id>`
  - `jira sprint list --board <id> --state active|future|closed`
  - `jira sprint current --board <id>`
  - `jira sprint previous --board <id>`
  - `jira sprint create --board <id> --name <name> --goal <goal>`
  - `jira sprint start <id> --start <date> --end <date>`
  - `jira sprint close <id>`
  - `jira sprint add-issues <id> KEY...`
  - `jira sprint remove-issues <id> KEY...`
  - `jira epic list --board <id>`
  - `jira epic view <key-or-id>`
  - `jira epic add-issues <epic> KEY...`
  - `jira epic remove-issues <epic> KEY...`
- Extend config/profile:
  - `default_board`
  - `default_sprint_strategy = "active-only"`
- Extend JQL macros:
  - `@current-sprint`
  - `@next-sprint`
  - `@previous-sprint`
- Resolution rules:
  - if `--board` is passed, use it
  - else if profile has `default_board`, use it
  - else search cached boards for the default project
  - if ambiguous, fail with candidates
  - never silently pick the first board

Acceptance criteria:

- Current sprint resolution is deterministic.
- Ambiguous board resolution errors with candidates.
- `@current-sprint` expands to a concrete sprint clause or fails clearly.
- Agile commands return normalized JSON objects.
- Agile commands work through both site and OAuth gateway base URLs.

Tests:

- Board list/view/config fixtures.
- Sprint active/current/previous selection.
- Ambiguous board resolution.
- `@current-sprint` macro with board config, with CLI override, and missing board.
- Sprint add/remove issue payloads.
- OAuth gateway path coverage for Agile APIs.

Docs:

- Add `docs/agile.md`.
- Add README examples for current sprint, board backlog, and sprint add-issues.

### Phase D: Bulk Operations

Goal: provide safe, observable backlog operations for humans, CI, and agents.

Implementation tasks:

- Add bulk command module under `src/cli/bulk.rs` or `src/cli/issue_bulk.rs`.
- Commands:
  - `jira issue bulk-transition`
  - `jira issue bulk-edit`
  - `jira issue bulk-assign`
  - `jira issue bulk-comment`
  - `jira issue bulk-link`
  - `jira issue bulk-delete`
- Input sources:
  - positional issue keys
  - `--keys KEY-1,KEY-2`
  - `--file keys.txt`
  - `--jsonl issues.jsonl`
  - `--jql "project = ENG AND @open"`
- Execution model:
  - dry-run affected-set preview
  - bounded concurrency from config
  - per-issue retry using existing client retry rules
  - partial failure collection
  - resumable JSONL progress stream for agents
- Output events:
  - `planned`
  - `started`
  - `succeeded`
  - `failed`
  - `skipped`
  - `summary`
- Safety:
  - destructive bulk delete requires `--yes`
  - `--no-input` forbids prompts
  - default concurrency conservative, for example 4
  - server-side bulk endpoints only where their failure behavior is predictable; otherwise use per-issue operations for clearer partial failure reporting

Acceptance criteria:

- Bulk commands continue after per-issue failures.
- Exit code reflects the highest severity encountered.
- Non-TTY progress is machine-readable JSONL.
- TTY progress is human-readable but does not hide failures.
- Dry-run does not mutate and does not require confirmation.
- Partial failure summary includes issue key, operation, error code, and retryability.

Tests:

- Input parsing from keys, file, JSONL, and JQL.
- Mixed success/failure.
- 429 retry path inside bulk worker.
- Non-interactive destructive guard.
- Dry-run affected set.
- Exit-code precedence.
- JSONL event schema snapshots.

Docs:

- Add `docs/bulk.md`.
- Add recipes for backlog triage, release comments, sprint transition, and CI-driven assignment.

## Cross-Phase Design Decisions

### Config Additions

```toml
[auth.oauth]
callback_host = "127.0.0.1"
callback_port = 8080

[cache]
enabled = true
ttl_seconds = 86400

[bulk]
concurrency = 4
continue_on_error = true

[profiles.prod]
auth_method = "oauth"
site = "example.atlassian.net"
cloud_id = "..."
default_project = "ENG"
default_board = 42
```

### Shared Test Gate

Run after each phase:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo audit
cargo build --release
actionlint .github/workflows/*.yml
./target/release/jira --help >/dev/null
./target/release/jira completions man --dir /tmp/jira-man
test -s /tmp/jira-man/jira.1
```

### Release-Candidate Gate

Before production release:

- OAuth profile smoke against Wiremock.
- API-token profile smoke against Wiremock.
- Manual Jira Cloud sandbox smoke with API token.
- Manual Jira Cloud sandbox smoke with OAuth.
- Cache refresh against sandbox.
- Agile current sprint resolution against sandbox.
- Bulk dry-run against sandbox.
- Bulk comment against sandbox on two throwaway issues.
- Release archive contains binary, README, LICENSE, CHANGELOG, completions, and all man pages.

## Recommended Milestones

1. OAuth base abstraction and user-provided 3LO flow.
2. Cache schema and cache commands.
3. Dynamic completions from cache.
4. Agile board/sprint/epic read commands.
5. Agile sprint mutation commands.
6. `@current-sprint` and related JQL macros.
7. Bulk input and dry-run framework.
8. Bulk mutation commands with JSONL progress and partial failures.
9. Docs, man pages, sandbox smoke updates, and release-candidate gate.

## Explicit Non-Goals For This Release

- Embedding an Atlassian OAuth client secret in the binary.
- Shipping a PKCE-only OAuth flow without Atlassian-documented support.
- MCP server mode.
- Full Jira REST API coverage outside the user-facing workflows above.
- TUI mode.
