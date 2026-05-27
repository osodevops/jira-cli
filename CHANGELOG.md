# Changelog

## [0.1.0] - 2026-05-27

Initial production-candidate release.

### Added

- API-token auth with OS keychain storage and encrypted file fallback.
- Atlassian OAuth 2.0 3LO login and refresh using user-provided client credentials.
- Profile config for multiple Jira Cloud sites, default projects, default boards, and OAuth cloud IDs.
- Jira REST API v3 client with retry/rate-limit handling and redacted debug curl output.
- `/rest/api/3/search/jql` cursor pagination.
- Issue read/create/edit/delete, transitions, assignment, and issue links.
- Comment, worklog, and attachment CRUD workflows.
- Project, field, and user metadata commands.
- SQLite metadata cache with projects, fields, users, boards, sprints, and epics.
- Cache-backed dynamic completion candidates.
- Human field-name resolution for issue create/edit and bulk edit after field cache refresh.
- Jira Software board, sprint, and epic commands.
- Sprint JQL macros: `@current-sprint`, `@next-sprint`, and `@previous-sprint`.
- Bulk operations for transition, edit, assign, comment, link, and delete.
- JSON, JSONL, table, CSV, TSV, YAML, and plain output modes.
- Generated man pages and shell completions for bash, zsh, fish, PowerShell, and Nushell.
- GitHub Actions for CI, release builds, cargo audit, workflow linting, and Jira Cloud sandbox smoke.

### Security

- Tokens and OAuth secrets are redacted from status output, diagnostics, debug curl, and config files.
- Plaintext tokens in config are rejected.
