# Product Requirements Document: `jira-cli`

## A Fast, Modern, AI-Friendly Command-Line Interface for Atlassian Jira Cloud

**Version:** 1.0.0-draft
**Author:** Sion (osodevops)
**Date:** 26 May 2026
**Language:** Rust (edition 2021)
**License:** MIT
**Target API:** [Jira Cloud Platform REST API v3](https://developer.atlassian.com/cloud/jira/platform/rest/v3/intro/)

---

## 1. Executive Summary

`jira-cli` (binary: `jira` — falls back to `jcli` if conflicting) is a Rust-based command-line tool for Atlassian Jira **Cloud** built directly on top of the **REST API v3**. It is a single static binary that handles OAuth 2.0 (3LO) and scoped API tokens, native Atlassian Document Format (ADF) ↔ Markdown round-tripping, the new `/rest/api/3/search/jql` paginated search endpoint, multi-instance/multi-site management, and pipeline-friendly output (JSON / CSV / YAML / table / TSV).

It is designed for engineers, SREs, technical PMs, and — explicitly — for **AI coding agents** (Claude Code, Codex, Cursor, etc.) that need a reliable, fast, deterministic way to read and mutate Jira state from a shell.

### Why this exists

The current Jira-CLI landscape has degraded sharply over 2025–2026:

- **[ankitpokhrel/jira-cli](https://github.com/ankitpokhrel/jira-cli)** (Go, 5.6k★) — the de-facto community CLI — has [stalled maintenance](https://github.com/ankitpokhrel/jira-cli/issues/961), [broken pagination](https://github.com/ankitpokhrel/jira-cli/issues/898) on the new JQL endpoint (caps at 100 issues, ignores `nextPageToken`), [broken markdown ↔ Jira-wiki conversion](https://github.com/ankitpokhrel/jira-cli/issues/935), [hangs in non-TTY environments](https://github.com/ankitpokhrel/jira-cli/issues/948) (blocking subprocess/agent usage), [no multi-instance token support](https://github.com/ankitpokhrel/jira-cli/issues/973), and a long tail of open feature requests (comment update/delete, cascading selects, granular scopes, `issue view --description`).
- **[go-jira](https://github.com/go-jira/jira)** — abandoned (no commits since 2022) and still uses the **deprecated** `/rest/api/3/search` endpoint that was [removed from Jira Cloud on 1 August 2025](https://confluence.atlassian.com/jirakb/run-jql-search-query-using-jira-cloud-rest-api-1289424308.html).
- **Atlassian's official `acli`** — newly released, but Java/Node-based, slow cold-start, opinionated UX, limited scripting ergonomics, no multi-format output, no first-class ADF↔Markdown.
- **Other CLIs** (foxythemes, alisaifee, etc.) — small, single-maintainer, mostly v2-only.

Meanwhile Atlassian's API has shifted under everyone's feet:

| Change | Impact |
|---|---|
| `GET/POST /rest/api/3/search` **removed** (Aug 2025) | Every old CLI that hasn't migrated to `/search/jql` is broken |
| `nextPageToken` replaces `startAt` for issue search | Existing CLIs return only the first 100 issues |
| ADF mandatory for `description`, `comment.body`, `environment`, multi-line custom fields in v3 | Wiki-markup CLIs render incorrectly |
| **Scoped API tokens** (granular scopes, 1-year expiry) replacing unscoped tokens | CLIs without scope awareness break or are insecure |
| Basic auth being phased out in favour of OAuth 2.0 (3LO) | CLIs without OAuth flow lock users into legacy auth |
| API tokens auto-expire (rolling 1-year from May 2025) | Silent token failures in long-running automations |

`jira-cli` is built **API-v3-native, ADF-native, OAuth-3LO-native, scope-aware, and agent-friendly from day one** — and inherits every architectural pattern that worked in [`xero-cli`](https://github.com/osodevops/xero-cli) (PKCE, multi-profile config, rate limiting, caching, output formatters, single-binary distribution).

---

## 2. Goals & Non-Goals

### Goals

- Complete coverage of the Jira Cloud REST API v3 surface developers actually use day-to-day (issues, search, transitions, comments, worklogs, sprints, boards, epics, links, attachments, fields, projects, users, groups, permissions, webhooks).
- **First-class ADF**: bidirectional ADF ↔ Markdown conversion, lossless round-trip for descriptions and comments. Editor-friendly (open `$EDITOR` with Markdown, write back ADF).
- **Correct pagination on the new `/search/jql` endpoint** using `nextPageToken` + `isLast` — including auto-pagination and `--all` flag for >100 issues.
- **OAuth 2.0 (3LO) PKCE flow** for interactive use, **scoped API tokens** for CI/automation, **secure token storage** (OS keychain + encrypted file fallback).
- **Multi-instance / multi-profile**: switch between Atlassian sites, accounts, projects with one flag or env var. Each profile has independent tokens, scopes, default project, default board.
- **Pipe-friendly**: auto-detect TTY → table; non-TTY → JSON. Stable JSON schema. Never hang on stdin in non-interactive mode. `--no-input` must work in any environment (subprocess, socket, cron).
- **Agent-friendly**: deterministic exit codes, structured JSON errors, no spinner/colour leakage on pipes, machine-readable `--format json`, `--fields` projection, `--jq`-style filters, single-shot subcommands (no interactive prompts behind flags).
- **JQL ergonomics**: saved queries, `@me`, `@current-sprint`, `@open`, named filter aliases, JQL linter/validator, dry-run mode.
- **Bulk operations**: `issue bulk-transition`, `issue bulk-edit`, `issue bulk-assign` with streaming progress and partial-failure reporting.
- **Local caching**: SQLite-backed cache for fields, project metadata, users, custom-field IDs, transition graphs — invalidated on schema change.
- **Intelligent rate limiting**: respect `X-RateLimit-*` and `Retry-After`, token bucket per site, automatic exponential backoff with jitter.
- **Single static binary** for macOS (arm64+x86_64), Linux (musl + glibc), Windows (x86_64). Distributed via Homebrew tap, Cargo, GitHub Releases, and `cargo binstall`.
- **Shell completions** (bash/zsh/fish/PowerShell/nushell) with **dynamic completion** for project keys, issue keys, statuses, sprint names, board names, custom fields.
- **MCP server mode**: optional `jira mcp` subcommand exposing the CLI as a Model Context Protocol server for Claude Desktop / Cursor / Claude Code.

### Non-Goals

- **No Jira Server / Data Center support in v1.** Cloud-only. (v2 may add it once v3 is stable.)
- **No Confluence, Bitbucket, Trello, Compass, JSM-specific endpoints in v1.** (JSM may follow in v1.x.)
- **No GUI/TUI in v1** — pure CLI. (A `jira tui` subcommand using `ratatui` is post-v1.)
- **No write operations to Forge apps / Connect modules.**
- **No replication of the full Jira UI** — we surface workflows that are painful in the UI, not all of them.
- **Not an SDK** — there's a public crate (`jira-cli-core`) but the primary deliverable is the binary.

---

## 3. Target Users

| Persona | Use Case |
|---|---|
| **Backend / DevOps engineer** | Transition tickets from CI, attach build logs, comment on PR merges, query sprint state from scripts. |
| **Tech lead / EM** | Bulk-triage backlogs, generate sprint reports, find stale issues, audit blocked work. |
| **AI coding agent** (Claude Code, Codex, Cursor) | Read ticket context, post status updates, create sub-tasks, transition issues without human-in-the-loop. **Primary v1 persona.** |
| **SRE / on-call** | Auto-create incident tickets from alerts, link to runbooks, transition to resolved with post-mortem URL. |
| **Solo dev / indie hacker** | Personal task tracking without opening Jira's UI; quick `jira new` from terminal. |
| **Release manager** | Generate changelogs from "Fixed in version X" JQL, list unresolved issues per release. |

---

## 4. Competitive Analysis & Pain-Point Matrix

Direct mapping of competitor weaknesses → `jira-cli` requirements.

| # | Competitor pain point | Source | Our solution |
|---|---|---|---|
| 1 | `ankitpokhrel/jira-cli` capped at 100 issues — ignores `nextPageToken` from new `/search/jql` endpoint | [ank/jira-cli #898](https://github.com/ankitpokhrel/jira-cli/issues/898) | Native cursor pagination, auto-paginate by default, `--page-size`, `--max` and `--all` flags |
| 2 | Markdown → Jira-wiki conversion broken in `issue edit` | [ank/jira-cli #935](https://github.com/ankitpokhrel/jira-cli/issues/935) | Direct Markdown ↔ ADF (v3) — no wiki-markup intermediate |
| 3 | `--no-input` hangs in subprocess / Unix-socket stdin | [ank/jira-cli #948](https://github.com/ankitpokhrel/jira-cli/issues/948), [#984](https://github.com/ankitpokhrel/jira-cli/issues/984) | Never read stdin unless `-` is explicit or `--stdin` set; detect TTY rigorously |
| 4 | No multi-instance API token env var | [ank/jira-cli #973](https://github.com/ankitpokhrel/jira-cli/issues/973) | First-class profiles + per-profile env vars (`JIRA_TOKEN_WORK`, `JIRA_TOKEN_OSS`) |
| 5 | No `comment update` / `comment delete` | [ank/jira-cli #975](https://github.com/ankitpokhrel/jira-cli/issues/975) | Full CRUD on comments, worklogs, attachments |
| 6 | No `issue view --description` (no quick body fetch for scripting) | [ank/jira-cli #933](https://github.com/ankitpokhrel/jira-cli/issues/933) | `--fields` projection on every read command; `jira issue body KEY-1` shortcut |
| 7 | Cascading select custom fields unsupported | [ank/jira-cli #949](https://github.com/ankitpokhrel/jira-cli/issues/949) | Full custom-field type matrix incl. cascading, multi-select, user-picker, version, sprint |
| 8 | Comment visibility (role/group) not settable | [ank/jira-cli #994](https://github.com/ankitpokhrel/jira-cli/issues/994) | `--visibility role:Developers` / `--visibility group:eng` |
| 9 | Sprint commands unreliable (`--current`, `--previous` broken) | [ank/jira-cli #896](https://github.com/ankitpokhrel/jira-cli/issues/896), [#969](https://github.com/ankitpokhrel/jira-cli/issues/969) | Explicit Agile API support, deterministic resolution of `@current-sprint` per board |
| 10 | `release list` 404s for some instances | [ank/jira-cli #922](https://github.com/ankitpokhrel/jira-cli/issues/922) | Cloud-only scope — endpoints validated at compile-time against OpenAPI spec |
| 11 | API token in plain config file | [ank/jira-cli #921](https://github.com/ankitpokhrel/jira-cli/issues/921), [#929](https://github.com/ankitpokhrel/jira-cli/issues/929) | OS keychain by default (keyring crate); encrypted file fallback; never plain-text |
| 12 | Markdown emphasis (`___`) corrupted on save | [ank/jira-cli #941](https://github.com/ankitpokhrel/jira-cli/issues/941), [#974](https://github.com/ankitpokhrel/jira-cli/issues/974) | Fuzz-tested round-trip; characterisation tests against real ADF samples |
| 13 | `--plain` doesn't imply `--table`; inconsistent output flags | [ank/jira-cli #968](https://github.com/ankitpokhrel/jira-cli/issues/968), [#931](https://github.com/ankitpokhrel/jira-cli/issues/931) | One canonical `--output {table,json,jsonl,csv,tsv,yaml,plain,template}` flag |
| 14 | Sub-task creation broken on next-gen projects | [ank/jira-cli #900](https://github.com/ankitpokhrel/jira-cli/issues/900), [#959](https://github.com/ankitpokhrel/jira-cli/issues/959) | Issue-type hierarchy fetched per project; `--parent` validated client-side |
| 15 | No batch/bulk operations | community + [HN feedback](https://news.ycombinator.com/item?id=36379930) | `bulk-transition`, `bulk-edit`, `bulk-assign`, `bulk-link`, `bulk-comment` with concurrency cap |
| 16 | No agent-friendly mode — interactive prompts everywhere | community + [r/ClaudeAI](https://www.reddit.com/r/ClaudeAI/comments/1j2b9vg/so_am_i_the_only_one_who_is_basically_piping_jira/) | `--json`, `--no-input`, deterministic exit codes, optional MCP server |
| 17 | Slow Java/Node official CLIs | [r/programming](https://www.reddit.com/r/programming/comments/nnn82s/) | Rust → <30ms cold start, single static binary |
| 18 | Unbounded JQL queries now error 400 on new endpoint | [Adaptavist docs](https://docs.adaptavist.com/sr4jc/latest/release-notes/breaking-changes/atlassian-rest-api-search-endpoints-deprecation) | Client-side JQL validator with helpful errors, auto-add `ORDER BY` when missing |
| 19 | Search comments/changelog capped at 20 per issue in v3 | [Adaptavist docs](https://docs.adaptavist.com/sr4jc/latest/release-notes/breaking-changes/atlassian-rest-api-search-endpoints-deprecation) | Transparent secondary fetches for `--expand comments,changelog,all` |
| 20 | Token scope confusion for new users | [ank/jira-cli #989](https://github.com/ankitpokhrel/jira-cli/issues/989) | `jira auth doctor` — diagnoses missing scopes against last failed call |

---

## 5. Architecture

### 5.1 High-Level Design

```
┌──────────────────────────────────────────────────────────┐
│                     jira-cli binary                        │
├────────────┬──────────┬──────────┬───────────┬────────────┤
│  CLI       │  Auth    │  API     │  ADF      │  Output    │
│  Parser    │  Engine  │  Client  │  Codec    │  Formatter │
│  (clap v4) │ (OAuth2) │ (reqwest)│ (md↔ADF)  │ tbl/json/… │
├────────────┴──────────┴──────────┴───────────┴────────────┤
│                    Core Services                            │
├────────────┬──────────┬──────────┬───────────┬────────────┤
│ Rate       │ Cache    │ Config   │ Scope     │ JQL        │
│ Limiter    │ (SQLite) │ Manager  │ Manager   │ Validator  │
├────────────┴──────────┴──────────┴───────────┴────────────┤
│              Token Store (keyring → file fallback)          │
├────────────────────────────────────────────────────────────┤
│             Optional: MCP Server  /  TUI (post-v1)          │
└────────────────────────────────────────────────────────────┘
```

### 5.2 Crate Dependencies

| Crate | Purpose |
|---|---|
| `clap` (v4, derive) | CLI with subcommands, env-var fallbacks, dynamic completions |
| `clap_complete` / `clap_complete_nushell` | Shell completion scripts |
| `clap_mangen` | Manpage generation |
| `reqwest` (rustls-tls) | Async HTTP client |
| `tokio` | Async runtime (rt-multi-thread) |
| `serde` / `serde_json` / `serde_yaml` / `toml` | Serialization |
| `oauth2` | OAuth 2.0 (3LO) PKCE + refresh flows |
| `keyring` | OS keychain (macOS Keychain, Secret Service, Windows Credential Store) |
| `chrono` | Date/time |
| `comfy-table` | Terminal tables (compatible with `xero-cli`) |
| `csv` | CSV output |
| `dirs` | XDG config/cache paths |
| `miette` + `thiserror` | Diagnostic errors with source-spans on JQL |
| `indicatif` | Progress bars (off when piped) |
| `tracing` + `tracing-subscriber` | Structured logging (JSON when `--log-format json`) |
| `rusqlite` (bundled) | Local SQLite cache |
| `is-terminal` | TTY detection |
| `tiny_http` | Local OAuth callback server (port 8080 default) |
| `url` / `urlencoding` | URL building |
| `pulldown-cmark` | Markdown → AST for ADF conversion |
| `regex` / `once_cell` | Pattern matching helpers |
| `uuid` | Correlation IDs |
| `open` | Open browser for OAuth |
| `tokio-stream` + `futures` | Streaming pagination |
| `wiremock` (dev) | HTTP fixtures for tests |
| `insta` (dev) | Snapshot tests for ADF/Markdown round-trip |
| `assert_cmd` / `predicates` (dev) | End-to-end CLI tests |

### 5.3 Project Structure (mirrors `xero-cli`)

```
jira-cli/
├── Cargo.toml
├── Cargo.lock
├── LICENSE
├── README.md
├── CHANGELOG.md
├── build.rs
├── docs/
│   ├── jira-cli-prd.md            # This document
│   ├── adf-spec.md                # ADF ↔ Markdown mapping table
│   ├── auth.md                    # OAuth & token-scope guide
│   ├── recipes.md                 # 30+ copy-pasteable shell recipes
│   ├── agent-integration.md       # Claude Code / Codex / MCP usage
│   └── jql-cookbook.md
├── src/
│   ├── main.rs                    # Binary entrypoint
│   ├── lib.rs                     # Library entrypoint (jira_cli_core)
│   ├── error.rs                   # JiraError + miette diagnostics
│   ├── cli/
│   │   ├── mod.rs                 # clap App; global args
│   │   ├── common.rs              # Shared args (--output, --jql, --fields, --no-input)
│   │   ├── completions.rs
│   │   ├── auth.rs                # login / logout / status / doctor / setup-token
│   │   ├── config.rs              # init / set / get / list / profile-*
│   │   ├── issue.rs               # CRUD + list + view + transition + assign + link + ...
│   │   ├── comment.rs             # add / list / update / delete
│   │   ├── worklog.rs             # add / list / update / delete
│   │   ├── attachment.rs          # upload / download / list / delete
│   │   ├── search.rs              # ad-hoc JQL search (top-level alias for `issue list`)
│   │   ├── sprint.rs              # list / view / create / move / start / close
│   │   ├── board.rs               # list / view / config
│   │   ├── epic.rs                # list / link-issues / rank
│   │   ├── project.rs             # list / view / components / versions
│   │   ├── version.rs             # list / create / release / archive
│   │   ├── user.rs                # search / view / groups
│   │   ├── group.rs               # list / members
│   │   ├── field.rs               # list / view / customfields
│   │   ├── filter.rs              # list / save / delete / share
│   │   ├── webhook.rs             # list / create / delete
│   │   ├── bulk.rs                # bulk-transition, bulk-edit, bulk-assign, ...
│   │   ├── open.rs                # `jira open KEY-1` → browser
│   │   ├── me.rs                  # current user / current sprint / my issues
│   │   └── mcp.rs                 # MCP server mode
│   ├── api/
│   │   ├── mod.rs                 # JiraClient
│   │   ├── client.rs              # reqwest + middleware (auth, rate, retry, cache)
│   │   ├── pagination.rs          # Cursor pagination (nextPageToken) + offset (legacy)
│   │   ├── retry.rs               # Exponential backoff w/ jitter, Retry-After-aware
│   │   ├── errors.rs              # Map HTTP → typed JiraApiError
│   │   └── endpoints/
│   │       ├── mod.rs
│   │       ├── search.rs          # POST /rest/api/3/search/jql + /search/approximate-count
│   │       ├── issue.rs           # GET/POST/PUT/DELETE /rest/api/3/issue
│   │       ├── issue_bulk.rs      # /rest/api/3/issue/bulk
│   │       ├── comment.rs
│   │       ├── worklog.rs
│   │       ├── attachment.rs
│   │       ├── transition.rs
│   │       ├── link.rs
│   │       ├── project.rs
│   │       ├── component.rs
│   │       ├── version.rs
│   │       ├── field.rs
│   │       ├── customfield.rs
│   │       ├── user.rs
│   │       ├── group.rs
│   │       ├── myself.rs
│   │       ├── permission.rs
│   │       ├── filter.rs
│   │       ├── dashboard.rs
│   │       ├── webhook.rs
│   │       ├── agile_board.rs     # /rest/agile/1.0/board
│   │       ├── agile_sprint.rs    # /rest/agile/1.0/sprint
│   │       ├── agile_epic.rs
│   │       └── server_info.rs
│   ├── adf/
│   │   ├── mod.rs                 # Public Adf type
│   │   ├── node.rs                # ADF node tree
│   │   ├── from_markdown.rs       # Markdown → ADF (pulldown-cmark walker)
│   │   ├── to_markdown.rs         # ADF → Markdown (text & for $EDITOR)
│   │   ├── to_plain.rs            # ADF → plain text (for grep-able output)
│   │   ├── mentions.rs            # @user → ADF mention node
│   │   ├── code_blocks.rs         # Language-tagged code fences
│   │   └── tests/                 # Snapshot tests w/ insta
│   ├── auth/
│   │   ├── mod.rs
│   │   ├── pkce.rs                # 3LO PKCE flow
│   │   ├── token.rs               # Scoped API token flow
│   │   ├── refresh.rs             # Auto-refresh on 401
│   │   ├── token_store.rs         # keyring + encrypted file fallback
│   │   ├── scopes.rs              # Required-scope catalogue per endpoint
│   │   └── doctor.rs              # Diagnose missing scopes
│   ├── cache/
│   │   ├── mod.rs
│   │   ├── store.rs               # SQLite via rusqlite
│   │   ├── schema.sql
│   │   ├── fields.rs              # Custom-field id ↔ name cache
│   │   ├── projects.rs            # Project metadata cache
│   │   ├── transitions.rs         # Workflow transition graphs
│   │   └── invalidation.rs
│   ├── config/
│   │   ├── mod.rs
│   │   ├── file.rs                # ~/.config/jira-cli/config.toml
│   │   ├── profiles.rs            # Multi-site/multi-account profiles
│   │   └── defaults.rs            # Default project, board, sprint
│   ├── output/
│   │   ├── mod.rs
│   │   ├── table.rs
│   │   ├── json.rs                # Stable schema, --compact, --jsonl
│   │   ├── csv.rs
│   │   ├── tsv.rs
│   │   ├── yaml.rs
│   │   ├── plain.rs
│   │   └── template.rs            # `--format template=...` with handlebars-like syntax
│   ├── rate_limit/
│   │   ├── mod.rs
│   │   ├── limiter.rs             # Token bucket per host
│   │   ├── budget.rs              # Daily call budget
│   │   └── headers.rs             # X-RateLimit-* parser
│   ├── jql/
│   │   ├── mod.rs
│   │   ├── lexer.rs
│   │   ├── parser.rs              # Mini JQL grammar for client-side validation
│   │   ├── macros.rs              # @me, @current-sprint, @open, @overdue
│   │   └── builder.rs             # Fluent builder for safe interpolation
│   ├── models/
│   │   ├── mod.rs
│   │   ├── issue.rs
│   │   ├── comment.rs
│   │   ├── worklog.rs
│   │   ├── user.rs
│   │   ├── project.rs
│   │   ├── sprint.rs
│   │   ├── board.rs
│   │   ├── transition.rs
│   │   ├── attachment.rs
│   │   ├── field.rs
│   │   ├── filter.rs
│   │   ├── webhook.rs
│   │   └── common.rs              # Page<T>, CursorPage<T>, AccountId, etc.
│   └── mcp/
│       ├── mod.rs                 # MCP server (stdio JSON-RPC)
│       ├── tools.rs               # Exposed tool catalogue
│       └── schema.rs
└── tests/
    ├── cli_integration.rs
    ├── adf_roundtrip.rs
    ├── pagination.rs
    ├── auth_flow.rs               # Wiremock'd OAuth
    └── snapshots/                 # insta snapshots
```

### 5.4 Cargo.toml (skeleton)

```toml
[package]
name = "jira-cli"
version = "0.1.0"
edition = "2021"
description = "A fast, modern, ADF-native CLI for Atlassian Jira Cloud (REST API v3)"
license = "MIT"
repository = "https://github.com/osodevops/jira-cli"
keywords = ["jira", "atlassian", "cli", "oauth2", "agile"]
categories = ["command-line-utilities", "development-tools"]

[lib]
name = "jira_cli_core"
path = "src/lib.rs"

[[bin]]
name = "jira"
path = "src/main.rs"

[dependencies]
tokio = { version = "1", features = ["full"] }
reqwest = { version = "0.12", default-features = false, features = ["rustls-tls", "json", "stream", "multipart"] }
clap = { version = "4", features = ["derive", "env", "string", "wrap_help"] }
clap_complete = "4"
clap_complete_nushell = "4"
clap_mangen = "0.2"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
serde_yaml = "0.9"
toml = "0.8"
toml_edit = "0.22"
dirs = "6"
chrono = { version = "0.4", features = ["serde"] }
comfy-table = "7"
csv = "1"
oauth2 = "5"
keyring = "3"
tiny_http = "0.12"
open = "5"
uuid = { version = "1", features = ["v4"] }
url = "2"
urlencoding = "2"
is-terminal = "0.4"
indicatif = "0.17"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "json"] }
rusqlite = { version = "0.31", features = ["bundled"] }
thiserror = "2"
miette = { version = "7", features = ["fancy"] }
pulldown-cmark = "0.11"
regex = "1"
once_cell = "1"
futures = "0.3"
tokio-stream = "0.1"
async-trait = "0.1"

[dev-dependencies]
wiremock = "0.6"
assert_cmd = "2"
predicates = "3"
tempfile = "3"
insta = { version = "1", features = ["yaml", "json"] }
rstest = "0.21"

[profile.release]
strip = true
lto = "fat"
codegen-units = 1
panic = "abort"
```

---

## 6. Authentication

### 6.1 Supported auth methods

| Method | Use case | Default? |
|---|---|---|
| **OAuth 2.0 (3LO) PKCE** | Interactive desktop use | ✅ for `jira auth login` |
| **Scoped API token** (Atlassian's new tokens with granular scopes) | CI/CD, agents, M2M | ✅ for `jira auth setup-token` |
| **Unscoped API token + email** (Basic auth) | Legacy support — flagged as deprecated, warning on use | ❌ allowed but warns |
| **Forge / Connect JWT** | Out-of-scope for v1 | — |

> Per [Atlassian's 2025 changes](https://confluence.atlassian.com/cloud/blog/2025/04/atlassian-cloud-changes-mar-31-to-apr-7-2025), unscoped tokens are deprecated and tokens now auto-expire. `jira auth status` shows expiry; `jira auth doctor` checks scope coverage.

### 6.2 Token storage

1. **OS keychain via `keyring` crate** (default). Service name: `jira-cli`, key: `<profile_name>`.
2. **Encrypted file fallback** (`~/.config/jira-cli/tokens.enc`) — AES-256-GCM with key derived from a per-user secret stored in `XDG_RUNTIME_DIR` or generated and persisted in keychain.
3. **`JIRA_TOKEN`** / **`JIRA_TOKEN_<PROFILE>`** env vars — highest priority, never persisted.
4. **`--token-file <path>`** — for ephemeral tokens (e.g. systemd `LoadCredential`).

Plain-text tokens in config files are **rejected at parse time** with a migration command (`jira auth migrate`).

### 6.3 OAuth scopes — Granular by default

`jira auth login` requests the minimum scopes needed for a chosen role. Roles:

| Role | Scopes (granular) |
|---|---|
| `read` | `read:jira-work`, `read:jira-user` |
| `write` | `read:jira-work`, `read:jira-user`, `write:jira-work` |
| `admin` | + `manage:jira-project`, `manage:jira-configuration`, `manage:jira-webhook` |
| `agent` (custom — used by Claude Code/Codex) | `read:jira-work`, `write:jira-work`, `read:jira-user`, `read:sprint:jira-software`, `write:sprint:jira-software` |

`jira auth doctor` parses the most recent 401/403 and tells the user the **exact** missing scope to add.

### 6.4 Auth subcommands

```
jira auth login [--site mycompany.atlassian.net] [--role agent] [--port 8080]
jira auth logout [--profile work]
jira auth status [--json]
jira auth doctor                          # diagnose scope/permission issues
jira auth setup-token --token $T --email me@x.com --site mycompany.atlassian.net
jira auth migrate                         # move plaintext tokens → keychain
jira auth list                            # list configured sites/profiles
jira auth refresh                         # force refresh
```

---

## 7. Configuration

### 7.1 Config file location

- Linux: `$XDG_CONFIG_HOME/jira-cli/config.toml` → `~/.config/jira-cli/config.toml`
- macOS: `~/Library/Application Support/jira-cli/config.toml`
- Windows: `%APPDATA%\jira-cli\config.toml`
- Override: `--config <path>` or `JIRA_CONFIG=<path>`

### 7.2 Schema (TOML)

```toml
[default]
active_profile = "work"
output_format  = "auto"    # auto | table | json | jsonl | csv | tsv | yaml | plain
page_size      = 50
max_results    = 1000      # soft cap, --all overrides
editor         = "$EDITOR" # for body editing
color          = "auto"    # auto | always | never
no_input       = false
log_level      = "warn"

[rate_limit]
calls_per_minute = 300
max_concurrent   = 8
retry_max        = 5
retry_initial_ms = 200

[cache]
enabled        = true
ttl_fields_s   = 86400      # custom field IDs change rarely
ttl_projects_s = 3600
ttl_users_s    = 600

[profiles.work]
site            = "acme.atlassian.net"
auth_method     = "oauth"     # oauth | token | basic
email           = "sion@example.com"
default_project = "ENG"
default_board   = 42
default_assignee = "@me"
scopes          = ["read:jira-work", "write:jira-work", "read:jira-user"]

[profiles.oss]
site            = "osodevops.atlassian.net"
auth_method     = "token"
default_project = "K2I"
```

### 7.3 Profile selection precedence

1. `--profile <name>` flag
2. `JIRA_PROFILE` env var
3. `[default].active_profile`
4. First profile in file

### 7.4 Per-repo overrides

A `.jira.toml` (or `.jira/config.toml`) discovered by walking up from `cwd` overrides any field. Enables per-project defaults checked into the repo:

```toml
default_project = "KAFKA"
default_board   = 17
```

---

## 8. CLI Surface

### 8.1 Global flags

```
--profile <name>          -p     Use named profile
--site <hostname>                Override site for this call
--output <fmt>           -o      auto|table|json|jsonl|csv|tsv|yaml|plain|template=<str>
--fields <list>          -F      Comma-separated field projection (key,summary,status,assignee)
--jq <expr>                      Pipe JSON output through jq-like expression (built-in)
--no-color                       Disable ANSI colour
--no-input                       Never read stdin, never prompt
--config <path>                  Override config file
--log <level>                    error|warn|info|debug|trace
--log-format <fmt>               text|json
--quiet                  -q      Suppress non-error output
--verbose                -v      Increase verbosity (repeatable)
--dry-run                        Print request without sending (mutations only)
--debug-curl                     Print equivalent curl
--help                   -h
--version                -V
```

### 8.2 Subcommand catalogue (v1)

```
jira auth         …  login, logout, status, doctor, setup-token, migrate, refresh, list
jira config       …  init, set, get, list, profile-add, profile-remove, profile-use, validate
jira issue        …  create, view, edit, delete, list, search, transition, assign, link,
                       unlink, watch, unwatch, vote, unvote, clone, move, history, body
jira comment      …  add, list, view, update, delete
jira worklog      …  add, list, update, delete, total
jira attachment   …  upload, download, list, delete
jira sprint       …  list, view, create, start, close, move, add-issues, remove-issues
jira board        …  list, view, config, backlog
jira epic         …  list, view, add-issues, remove-issues, rank
jira project      …  list, view, components, versions, roles
jira version      …  list, create, release, unrelease, archive, delete
jira user         …  search, view, current
jira group        …  list, members, add-user, remove-user
jira field        …  list, view, customfields, schema
jira filter       …  list, view, save, delete, share, run
jira webhook      …  list, create, delete
jira bulk         …  transition, edit, assign, comment, link, delete
jira open         …  KEY-1                          # open in browser
jira me           …  issues, sprint, mentions, watched
jira completions  …  bash|zsh|fish|powershell|nushell
jira mcp          …  serve                           # expose CLI as MCP server
jira version-info …                                  # binary version
```

### 8.3 Canonical examples

```bash
# Quick reads
jira issue view ENG-123
jira issue view ENG-123 --fields summary,status,assignee
jira issue body ENG-123                          # description only (markdown), no chrome
jira me issues                                   # mine, open, by updated desc
jira me sprint                                   # issues in my current sprint

# Search (JQL)
jira issue list --jql 'project = ENG AND assignee = @me AND status != Done'
jira search '@open AND @current-sprint AND component = api'   # macros
jira issue list -F key,summary -o csv > sprint.csv
jira issue list --jql 'project=ENG' --all -o jsonl | jq -c '...'

# Create
jira issue create -p ENG -t Bug -s "Login fails on Safari" \
    --description-file ./bug.md --label safari --priority High \
    --assignee @me --component frontend

# Edit description with $EDITOR (markdown ↔ ADF)
jira issue edit ENG-123 --description-edit

# Transition with payload
jira issue transition ENG-123 "In Review" --comment "Ready for code review" \
    --resolution Fixed

# Comments with visibility
jira comment add ENG-123 --body "Internal note" --visibility role:Developers
jira comment update ENG-123 12345 --body-file ./note.md
jira comment delete ENG-123 12345

# Bulk
jira bulk transition --jql 'status = "To Do" AND label = "stale"' --to "Closed" \
    --resolution "Won't Do" --concurrency 4 --progress

# Attachments
jira attachment upload ENG-123 ./screenshot.png
jira attachment download ENG-123 --all --to ./attachments/

# Sprints / boards
jira sprint list --board 42 --state active
jira sprint create --board 42 --name "Sprint 87" --goal "Ship v3 API"
jira sprint add-issues 412 ENG-123 ENG-124

# Agent-friendly
jira issue view ENG-123 --output json | jq '.fields.status.name'
jira issue list --jql '...' --output jsonl --no-input

# MCP server (for Claude Desktop / Cursor)
jira mcp serve --stdio --profile work
```

### 8.4 Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | Generic error |
| 2 | Usage / invalid args |
| 3 | Auth error (missing/expired token, missing scope) |
| 4 | Permission denied (403) |
| 5 | Not found (404) |
| 6 | Conflict (409) |
| 7 | Rate limited (429) — after exhausting retries |
| 8 | Validation error (400 / JQL invalid) |
| 9 | Network / transport error |
| 10 | Cache / config corruption |

---

## 9. Atlassian Document Format (ADF) ↔ Markdown

**Why this matters:** every text field in v3 (`description`, `comment.body`, `environment`, multi-line custom fields) is ADF JSON. Users expect Markdown. Every existing CLI does this badly. This is our **single biggest differentiator**.

### 9.1 Markdown → ADF (input)

Supported source dialect: CommonMark + GFM (tables, task lists, strikethrough, autolinks) + Jira extensions:

| Markdown | ADF node |
|---|---|
| `# H1` … `###### H6` | `heading` (level 1–6) |
| `**bold**`, `*italic*`, `~~strike~~`, `` `code` `` | text marks |
| ` ```lang ` fenced code | `codeBlock` with `language` attr |
| Block quote `>` | `blockquote` |
| `- item` / `1. item` / `- [ ] item` | `bulletList`/`orderedList`/`taskList` |
| `|tbl|tbl|` | `table` with `tableRow`/`tableCell` |
| `![alt](url)` | `mediaSingle` with external `media` |
| `[text](url)` | `text` + `link` mark |
| `@username` / `@accountId:5b10ac…` | `mention` |
| `:emoji:` | `emoji` |
| `---` | `rule` |
| `{panel:info}…{panel}` | `panel` (info/warning/error/success/note) |
| `{status:color=green}Done{status}` | `status` lozenge |
| `{{KEY-1}}` | `inlineCard` (issue link) |

### 9.2 ADF → Markdown (output)

Lossless inverse of the above, plus:
- `mediaSingle` → image link with `(attachment: filename.png)` annotation.
- `inlineCard` → `[KEY-1](https://site/browse/KEY-1)`.
- Unknown nodes → `<!-- adf:unknown:nodeType -->` with raw JSON preserved in HTML comment so round-trip is loss-tolerant.

### 9.3 Implementation

- `adf::from_markdown(src: &str) -> Adf` — `pulldown-cmark` parser walker.
- `adf::to_markdown(adf: &Adf) -> String`.
- `adf::to_plain(adf: &Adf) -> String` — for `--output plain` / grep.
- Snapshot tests with `insta` against a corpus of ~100 real Jira ADF documents.
- Property-based round-trip test: `md → adf → md` must equal original (modulo whitespace).

### 9.4 Editor flow

```
jira issue edit ENG-123 --description-edit
```
1. Fetch issue, convert ADF description → Markdown.
2. Open `$EDITOR` (or `$VISUAL`, or `vi`) on a temp file with frontmatter:
   ```
   ---
   key: ENG-123
   summary: Login fails on Safari
   ---
   <markdown body>
   ```
3. User saves, exits.
4. Re-parse, convert Markdown → ADF, PUT update.
5. On parse failure, show error with miette source spans and offer to re-edit.

---

## 10. JQL & Search

### 10.1 Endpoint

- **`POST /rest/api/3/search/jql`** — new endpoint, cursor pagination (`nextPageToken`, `isLast`), bounded queries required.
- **`POST /rest/api/3/search/approximate-count`** — approximate counts.
- Do **not** use the deprecated `/search` endpoint.

### 10.2 Pagination

- Default `--page-size 50`, soft cap `--max 1000`.
- `--all` removes the cap; streams results as JSONL when piped.
- Auto-handles `nextPageToken`; emits a warning every 5 pages so agents see progress.

### 10.3 JQL macros (client-side expansion)

| Macro | Expansion |
|---|---|
| `@me` | `currentUser()` |
| `@open` | `statusCategory != Done` |
| `@current-sprint` | `sprint in openSprints()` |
| `@next-sprint` | `sprint in futureSprints()` |
| `@overdue` | `due < now() AND statusCategory != Done` |
| `@updated-today` | `updated >= startOfDay()` |
| `@mine` | `assignee = currentUser() OR reporter = currentUser()` |

### 10.4 JQL validator

A small hand-rolled lexer/parser in `src/jql/` validates queries client-side **before** sending. It:
- Detects unbounded queries → suggests adding `project =` or `ORDER BY`.
- Detects deprecated fields (`issuetype` → `type`, etc.).
- Highlights syntax errors with miette spans:
  ```
  × Unknown field 'asignee' — did you mean 'assignee'?
    ╭─[query:1:21]
  1 │ project = ENG AND asignee = @me
    ·                   ───┬───
    ·                      ╰── here
    ╰────
  ```

### 10.5 Saved filters

```
jira filter save my-bugs --jql 'project = ENG AND type = Bug AND @open'
jira filter run my-bugs -o csv
jira filter list
```

---

## 11. Bulk Operations

Bulk commands are first-class — none of the existing CLIs do this well.

```
jira bulk transition --jql '<query>' --to <status> [--resolution <r>] [--comment <c>]
jira bulk edit       --jql '<query>' --set assignee=@me --set priority=High
jira bulk assign     --jql '<query>' --to @me
jira bulk comment    --jql '<query>' --body-file ./note.md
jira bulk link       --jql '<query>' --to KEY-1 --type "is blocked by"
jira bulk delete     --jql '<query>' --yes
```

- Concurrency capped at `[rate_limit].max_concurrent`.
- Streaming progress bar (off on pipes; replaced by JSONL events).
- Partial failure: continues on errors, prints summary at end, exit code = max severity.
- `--dry-run` prints the affected set and the would-be request body for one sample.
- `--confirm` interactive prompt unless `--yes` or `--no-input`.

---

## 12. Caching

Local SQLite cache at `~/.cache/jira-cli/cache.db`:

| Table | Purpose | TTL |
|---|---|---|
| `fields` | `customfield_10001` → name + schema | 24h |
| `projects` | Project list, components, versions | 1h |
| `users` | account_id ↔ display_name | 10m |
| `transitions` | Workflow graph per issue type | 1h |
| `http_cache` | Optional response cache for read-only GETs (ETag/If-None-Match) | per response |

`jira cache clear` and `jira cache info` for inspection.

---

## 13. Rate Limiting & Retry

- Token bucket per `site` host (default 300/min, configurable).
- Honour `Retry-After` (seconds or HTTP-date).
- Honour `X-RateLimit-Reset` if present.
- Exponential backoff w/ full jitter, max 5 retries on 429/503.
- 5xx retried with backoff; 4xx (except 429) not retried.
- `jira issue list --debug-curl` prints the curl equivalent for any single request.

---

## 14. Output

### 14.1 Formats

| Format | Use case |
|---|---|
| `table` (default on TTY) | Human-readable; `comfy-table` |
| `json` | Pretty JSON |
| `jsonl` | One JSON object per line — ideal for streams & agents |
| `csv` / `tsv` | Spreadsheets, `xsv` |
| `yaml` | Config-friendly |
| `plain` | One column per line (default for `body`/`status`) |
| `template=<str>` | Handlebars-style: `--output 'template={{key}} {{fields.summary}}'` |

### 14.2 Field projection

`--fields key,summary,status,assignee.displayName` — supports dot paths.
Aliases:
- `--summary` → `--fields key,summary,status`
- `--triage` → `--fields key,priority,status,assignee.displayName,created`

### 14.3 JSON schema stability

All JSON output conforms to a versioned schema published under `docs/schema/`. Breaking schema changes bump the major version of the CLI. `--output json` is what AI agents consume — stability is a contract.

### 14.4 Stable issue object

```jsonc
{
  "key": "ENG-123",
  "id": "10042",
  "self": "https://acme.atlassian.net/rest/api/3/issue/10042",
  "url": "https://acme.atlassian.net/browse/ENG-123",
  "summary": "Login fails on Safari",
  "status": { "name": "In Progress", "category": "indeterminate" },
  "type": { "name": "Bug", "subtask": false },
  "priority": { "name": "High" },
  "assignee": { "accountId": "5b10ac...", "displayName": "Alice" },
  "reporter": { "accountId": "...", "displayName": "Bob" },
  "labels": ["safari","auth"],
  "components": ["frontend"],
  "fixVersions": ["3.2.0"],
  "created": "2026-05-20T10:14:00Z",
  "updated": "2026-05-26T19:00:00Z",
  "description_markdown": "…",   // ADF converted to Markdown
  "description_adf": { … },      // raw ADF (only if --raw)
  "custom": { … }                 // human-named custom fields
}
```

---

## 15. AI-Agent Integration

This is a **first-class** persona, not an afterthought.

### 15.1 Agent-friendly defaults

- Non-TTY → `--output json`, `--no-color`, `--no-input` automatically.
- Never reads stdin unless `-` is in the args or `--stdin` set.
- Deterministic exit codes (see §8.4).
- Errors always JSON when `--output json`:
  ```json
  {"error":{"code":"AUTH_SCOPE_MISSING","message":"...","hint":"add scope: write:jira-work","docs":"https://..."}}
  ```
- `--quiet` suppresses progress but never errors.

### 15.2 MCP server mode

```
jira mcp serve --stdio --profile work
```

Exposes a curated tool catalogue over Model Context Protocol (stdio transport):

| Tool | Description |
|---|---|
| `jira.search` | Run JQL, return issues |
| `jira.get_issue` | Fetch one issue by key |
| `jira.create_issue` | Create issue (markdown body) |
| `jira.transition_issue` | Move through workflow |
| `jira.add_comment` | Post comment (markdown) |
| `jira.assign_issue` | Reassign |
| `jira.list_transitions` | What can I move to? |
| `jira.add_worklog` | Log time |
| `jira.link_issues` | Add issue link |
| `jira.current_sprint` | Resolve current sprint for board/profile |

Each tool's JSON schema is auto-generated from the same `clap` definitions — no drift between CLI and MCP.

### 15.3 Agent recipe doc

`docs/agent-integration.md` ships with copy-pasteable snippets for:
- Claude Code custom command
- Codex `.codex/config.toml` MCP entry
- Cursor `.cursor/mcp.json`
- Claude Desktop `claude_desktop_config.json`
- GitHub Actions step (`actions/checkout` + `cargo binstall jira-cli`)

---

## 16. Testing Strategy

| Layer | Tooling | Coverage target |
|---|---|---|
| Unit (pure functions, ADF codec, JQL) | `cargo test` + `insta` snapshots | 90% |
| Integration (HTTP) | `wiremock` | All endpoints |
| CLI e2e | `assert_cmd` + `predicates` | All subcommands |
| ADF round-trip | property tests via `proptest` + corpus | 100 real samples |
| Auth flow | `wiremock` mocked OAuth | login/refresh/expiry |
| Pagination | wiremock multi-page | cursor + isLast + auto-all |
| Bulk | wiremock + mock 429s | concurrency, retry, partial failure |
| Snapshot | `insta review` workflow | table & json outputs |
| Performance | `criterion` micro-bench on ADF parse | cold-start < 30ms |
| Fuzz | `cargo-fuzz` on ADF parser | nightly job |

CI matrix: `macos-14`, `ubuntu-24.04`, `windows-2025` × stable + beta Rust.

---

## 17. Distribution & Versioning

### 17.1 Distribution

- **Homebrew tap**: `brew install osodevops/tap/jira-cli`
- **Cargo**: `cargo install jira-cli` and `cargo binstall jira-cli`
- **GitHub Releases**: pre-built binaries (macOS arm64+x86_64, Linux musl + glibc x86_64+arm64, Windows x86_64)
- **Container image**: `ghcr.io/osodevops/jira-cli:latest` for CI/CD use
- **Nix**: flake under `flake.nix`

### 17.2 Versioning

- SemVer.
- JSON output schema versioned independently under `meta.schema_version`.
- Breaking CLI flag changes trigger a major bump; never silently break agents.
- Deprecation cycle: at least one minor release with a warning before removal.

### 17.3 Release automation

- `cargo-release` + `cargo-dist` for cross-compile + checksum + sign with cosign.
- Auto-generated CHANGELOG via conventional commits.
- Homebrew tap PR opened automatically.

---

## 18. Security

- **No plain-text tokens** anywhere — keychain or encrypted file only.
- **TLS via rustls**, no openssl.
- **Strict host check** — `--site` must match a configured profile or pass `--allow-new-site`.
- **No third-party telemetry** — only optional, opt-in, anonymous crash reports.
- **CSRF-safe OAuth**: state parameter + PKCE.
- **Local callback server** binds to `127.0.0.1` only, exits on first request.
- **Secrets never logged**, even at trace level — redacted by `tracing` filter.
- **`SECURITY.md`** with PGP-signed reporting key.

---

## 19. Performance Targets

| Metric | Target |
|---|---|
| Cold start (no auth needed cmd, e.g. `--version`) | < 25 ms |
| `jira issue view KEY-1` (warm cache, hot HTTP) | < 250 ms |
| `jira issue list --all` 1k issues | < 8 s |
| Binary size (release, stripped) | < 12 MB |
| Memory peak (1k-issue stream) | < 60 MB |

---

## 20. Documentation

- `README.md` — install + 60-second quickstart.
- `docs/auth.md` — OAuth flows, scoped tokens, scope catalogue.
- `docs/adf-spec.md` — ADF ↔ Markdown mapping with examples.
- `docs/recipes.md` — 30+ shell recipes (CI/CD, agents, release notes, triage).
- `docs/jql-cookbook.md` — JQL macros, common queries.
- `docs/agent-integration.md` — Claude Code / Codex / Cursor / MCP setup.
- `docs/migrating-from-ankitpokhrel.md` — 1-to-1 command mapping.
- `man jira` — generated via `clap_mangen`.

---

## 21. Roadmap

### v1.0 (target: 8 weeks)

- Auth (OAuth 3LO + scoped tokens), config, profiles
- Issue CRUD + list/search on `/search/jql`
- Comments, worklogs, attachments
- Transitions, links, assignment
- ADF ↔ Markdown
- Pagination (cursor)
- Output formats + field projection
- Shell completions
- Homebrew tap + Cargo

### v1.1

- Sprints, boards, epics (Agile API)
- Bulk operations
- MCP server
- Saved filters
- Cache layer

### v1.2

- Webhooks
- Custom field schema editor
- TUI (`jira tui`) using `ratatui`
- JQL fuzzy auto-complete in dynamic shell completion

### v2.0

- Jira Server / Data Center compatibility layer
- Confluence sister CLI (`confl`) sharing core auth
- Forge integration

---

## 22. Open Questions

1. **Editor frontmatter** — should we surface every field in the YAML frontmatter, or just summary?
2. **MCP tool naming convention** — `jira.search` (dotted) vs `jira_search` (Anthropic style)?
3. **Default `--max`** — 1000 is generous; do we cap lower for safety?
4. **Sprint resolution without board** — error vs. auto-pick first board the user can see?
5. **Personal access tokens (PATs)** in Cloud — Atlassian rolling these out unevenly; do we add a `--pat` flag now or wait?
6. **Telemetry** — even opt-in crash reports might be too much; do we ship with zero telemetry forever?

---

## 23. Success Metrics

- ≥ 1k GitHub stars within 6 months.
- Listed in Atlassian's community marketplace.
- 3+ public examples of Claude Code / Codex configs using `jira-cli`.
- Migration guide adopted: ≥ 5 reports of "switched from ankitpokhrel/jira-cli" within 3 months.
- Cold start < 30ms on Apple Silicon.
- Zero open P0 bugs at v1.0.

---

## 24. Appendix A — Endpoint Coverage (v1)

Validated against the [Jira Cloud REST v3 OpenAPI spec](https://developer.atlassian.com/cloud/jira/platform/rest/v3/intro/).

| Resource | Endpoints | CLI surface |
|---|---|---|
| Issue Search | `POST /search/jql`, `POST /search/approximate-count` | `issue list`, `search` |
| Issue | `GET/POST/PUT/DELETE /issue/{key}` | `issue *` |
| Issue Bulk | `POST /issue/bulk`, `POST /bulk/issues/transition` | `bulk *` |
| Comment | `GET/POST/PUT/DELETE /issue/{key}/comment` | `comment *` |
| Worklog | `GET/POST/PUT/DELETE /issue/{key}/worklog` | `worklog *` |
| Attachment | `POST /issue/{key}/attachments`, `GET/DELETE /attachment/{id}` | `attachment *` |
| Transition | `GET/POST /issue/{key}/transitions` | `issue transition`, `issue list-transitions` |
| Link | `POST/DELETE /issueLink` | `issue link`, `issue unlink` |
| Project | `GET /project`, `GET /project/{key}` | `project *` |
| Component | `GET /project/{key}/components` | `project components` |
| Version | `GET/POST/PUT /version` | `version *` |
| Field | `GET /field`, `GET /field/{id}` | `field *` |
| User | `GET /user/search`, `GET /user` | `user *` |
| Myself | `GET /myself` | `me`, `user current` |
| Group | `GET /group`, `GET /group/member` | `group *` |
| Filter | `GET/POST/PUT/DELETE /filter` | `filter *` |
| Webhook | `POST /webhook`, `GET/DELETE /webhook/{id}` | `webhook *` |
| Board (Agile) | `GET /rest/agile/1.0/board` | `board *` |
| Sprint (Agile) | `GET/POST/PUT /rest/agile/1.0/sprint` | `sprint *` |
| Epic (Agile) | `GET /rest/agile/1.0/epic` | `epic *` |
| Server Info | `GET /serverInfo` | `version-info`, `auth status` |

---

## 25. Appendix B — Migration Map from `ankitpokhrel/jira-cli`

| Old | New |
|---|---|
| `jira init` | `jira config init` |
| `jira issue list --jql ...` | `jira issue list --jql ...` (same; pagination fixed) |
| `jira issue view KEY` | `jira issue view KEY` (default columns differ; use `--fields`) |
| `jira issue create -t Bug -s "..."` | identical |
| `jira issue assign KEY USER` | `jira issue assign KEY USER` |
| `jira sprint list --current` | `jira sprint list --state active --board <id>` |
| `jira issue list --plain --no-headers` | `jira issue list -o tsv` (recommended) or `-o plain` |
| `jira open KEY` | identical |
| `jira me` (none) | `jira me issues` |

---

## 26. Appendix C — Implementation Order (for the coding agent)

Phase the work like this; each phase is independently shippable.

1. **Skeleton** — workspace, `clap` shell, `--version`, completions, CI matrix.
2. **Config + profiles** — TOML, `--profile`, `JIRA_PROFILE`.
3. **Auth** — scoped API token first (faster path), then OAuth 3LO PKCE.
4. **API client** — reqwest + auth middleware + rate-limit middleware + retry.
5. **`issue view` + `issue list`** — `/search/jql` cursor pagination.
6. **Output formatters** — `table` / `json` / `jsonl` / `csv` / `tsv` / `yaml` / `plain` / `template`.
7. **ADF codec** — Markdown → ADF (input) first, then ADF → Markdown (output); snapshot tests.
8. **`issue create` / `edit` / `delete`**.
9. **Comments + worklogs + attachments**.
10. **Transitions + links + assignment**.
11. **Bulk operations**.
12. **Sprints / boards / epics**.
13. **Cache** (fields, projects, transitions).
14. **MCP server mode**.
15. **Distribution** (Homebrew tap, cargo-dist, GitHub Releases).
16. **Docs** (recipes, agent integration, JQL cookbook, migration guide).

---

*End of document.*
