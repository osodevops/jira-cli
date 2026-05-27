# Command Reference

The generated roff man pages in [man](man) are the canonical command-line reference. This file is a readable index with common forms and notes.

## Global Options

```text
jira [--profile NAME] [--site SITE] [--output FORMAT] [--compact]
     [--fields a,b,c] [--no-input] [--quiet] [-v...]
     [--dry-run] [--debug-curl] [--config PATH]
     [--page-size N] [--max N] [--all]
```

Global options can be placed before or after subcommands because they are clap global arguments.

## Auth

| Command | Purpose |
|---|---|
| `jira auth setup-token` | Store a Jira API token for the active profile |
| `jira auth login` | Complete Atlassian OAuth 3LO login for the active profile |
| `jira auth refresh` | Refresh the stored OAuth token |
| `jira auth status` | Show auth state without secrets |
| `jira auth doctor` | Validate profile, credentials, and Jira API access |
| `jira auth logout` | Remove the stored token for the active profile |
| `jira auth list` | List profiles with stored fallback tokens |
| `jira auth migrate` | No-op placeholder for plaintext-token migration |

## Config

| Command | Purpose |
|---|---|
| `jira config init` | Create `config.toml` with a profile |
| `jira config show` | Print resolved config with secrets omitted |

## Issues

| Command | Purpose |
|---|---|
| `jira issue view KEY` | Fetch and normalize one issue |
| `jira issue body KEY` | Print the issue description as Markdown/plain/ADF |
| `jira issue list --jql JQL` | Search issues through `/rest/api/3/search/jql` |
| `jira search --jql JQL` | Alias for `jira issue list` |
| `jira issue create` | Create an issue |
| `jira issue edit KEY` | Update issue fields |
| `jira issue delete KEY` | Delete an issue |
| `jira issue assign KEY` | Assign or unassign an issue |
| `jira issue transitions KEY` | List available transitions |
| `jira issue transition KEY TRANSITION` | Run a transition by ID or name |
| `jira issue link` | Create an issue link |
| `jira issue unlink LINK_ID` | Delete an issue link |
| `jira issue bulk-transition` | Transition many issues |
| `jira issue bulk-edit` | Edit fields on many issues |
| `jira issue bulk-assign` | Assign many issues |
| `jira issue bulk-comment` | Comment on many issues |
| `jira issue bulk-link` | Link many issues to one target |
| `jira issue bulk-delete` | Delete many issues |

Mutation commands support `--dry-run` unless the command has no network payload. Destructive commands require `--yes` when `--no-input` is active.

## Comments

| Command | Purpose |
|---|---|
| `jira comment list KEY` | List comments |
| `jira comment view KEY ID` | Fetch one comment |
| `jira comment add KEY` | Add a Markdown comment |
| `jira comment update KEY ID` | Replace a comment body |
| `jira comment delete KEY ID` | Delete a comment |

Comment visibility accepts `role:<name>` or `group:<name>`.

## Worklogs

| Command | Purpose |
|---|---|
| `jira worklog list KEY` | List issue worklogs |
| `jira worklog view KEY ID` | Fetch one worklog |
| `jira worklog add KEY` | Add a worklog |
| `jira worklog update KEY ID` | Update a worklog |
| `jira worklog delete KEY ID` | Delete a worklog |
| `jira worklog total KEY` | Sum logged seconds on an issue |

Durations accept compact or spaced values such as `45m`, `1h30m`, or `1d 2h`.

## Attachments

| Command | Purpose |
|---|---|
| `jira attachment list KEY` | List issue attachments |
| `jira attachment upload KEY FILE...` | Upload one or more files |
| `jira attachment download` | Download by content URL and filename |
| `jira attachment delete ID` | Delete an attachment |

Downloads validate filenames to avoid path traversal.

## Metadata

| Command | Purpose |
|---|---|
| `jira project list` | List visible projects |
| `jira project view KEY` | Fetch project metadata |
| `jira project components KEY` | List project components |
| `jira project versions KEY` | List project versions |
| `jira field list` | List Jira fields |
| `jira field view ID` | Fetch one field |
| `jira user current` | Fetch the current Jira user |
| `jira user search QUERY` | Search users |
| `jira user view ACCOUNT_ID` | Fetch a user by account ID |

## Cache

| Command | Purpose |
|---|---|
| `jira cache path` | Print the SQLite cache path |
| `jira cache info` | Show schema version, row counts, and refresh state |
| `jira cache refresh [RESOURCE]` | Refresh projects, fields, users, boards, sprints, epics, or all |
| `jira cache clear --yes` | Clear local cached metadata |

## Agile

| Command | Purpose |
|---|---|
| `jira board list` | List Jira Software boards |
| `jira board view BOARD_ID` | Fetch one board |
| `jira board config BOARD_ID` | Fetch board configuration |
| `jira board backlog BOARD_ID` | List backlog issues for a board |
| `jira sprint list --board BOARD_ID` | List board sprints |
| `jira sprint current --board BOARD_ID` | Resolve active sprint |
| `jira sprint previous --board BOARD_ID` | Resolve most recently closed sprint |
| `jira sprint create` | Create a sprint |
| `jira sprint start SPRINT_ID` | Start a future sprint |
| `jira sprint close SPRINT_ID` | Close an active sprint |
| `jira sprint add-issues SPRINT_ID KEY...` | Move issues into a sprint |
| `jira sprint remove-issues SPRINT_ID KEY...` | Move issues back to backlog |
| `jira epic list --board BOARD_ID` | List board epics |
| `jira epic view EPIC` | Fetch one epic |
| `jira epic add-issues EPIC KEY...` | Add issues to an epic |
| `jira epic remove-issues EPIC KEY...` | Remove issues from their epic |

## Bulk

Top-level `jira bulk ...` commands and `jira issue bulk-*` aliases share the same implementation.

| Command | Purpose |
|---|---|
| `jira bulk transition` | Transition many issues by transition name or ID |
| `jira bulk edit` | Apply `--set field=value` updates |
| `jira bulk assign` | Assign or unassign issues |
| `jira bulk comment` | Add the same comment to each issue |
| `jira bulk link` | Link each issue to one target |
| `jira bulk delete` | Delete issues; requires `--yes` outside dry-run |

Bulk input can come from positional keys, `--keys`, `--file`, `--jsonl`, or `--jql`.

## Completions And Man Pages

| Command | Purpose |
|---|---|
| `jira completions shell SHELL` | Generate shell completions |
| `jira completions dynamic KIND [PREFIX]` | Print cache-backed candidates without network access |
| `jira completions man --dir DIR` | Generate all man pages |

Supported shells: `bash`, `zsh`, `fish`, `powershell`, `nushell`.
