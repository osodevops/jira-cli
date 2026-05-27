# Bulk Operations

Bulk commands provide dry-run previews, bounded concurrency, and per-issue success/failure results.

## Input Sources

Every bulk command accepts:

```bash
jira bulk comment ENG-123 ENG-124 --body 'Queued'
jira bulk comment --keys ENG-123,ENG-124 --body 'Queued'
jira bulk comment --file issue-keys.txt --body 'Queued'
jira bulk comment --jsonl issues.jsonl --body 'Queued'
jira bulk comment --jql 'project = ENG AND @open' --body 'Queued'
```

JSONL rows must include `key` or `issue`.

## Commands

```bash
jira bulk transition --keys ENG-123,ENG-124 --to Done --comment 'Released'
jira bulk edit --file issue-keys.txt --set 'Customer Tier=Gold'
jira bulk assign --jql 'project = ENG AND @open' --account-id 712020:abc123
jira bulk assign --keys ENG-123 --unassign
jira bulk comment --keys ENG-123,ENG-124 --body-file ./note.md
jira bulk link --keys ENG-123,ENG-124 --type Blocks --to ENG-999
jira bulk delete --jql 'project = ENG AND labels = stale' --yes --no-input
```

The same implementation is exposed as issue aliases: `jira issue bulk-transition`, `bulk-edit`, `bulk-assign`, `bulk-comment`, `bulk-link`, and `bulk-delete`.

## Safety

Use `--dry-run` to inspect planned requests. Destructive bulk delete requires `--yes` outside dry-run. Concurrency defaults to `[bulk].concurrency`; use `--concurrency N` to override. By default the CLI collects partial failures and continues; pass `--stop-on-error` for fail-fast execution.

For agent logs, `--progress-jsonl` writes per-issue result events and a final summary event.
