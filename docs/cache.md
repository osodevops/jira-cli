# SQLite Cache And Dynamic Completions

The cache stores Jira metadata in SQLite, namespaced by profile and site. By default it lives at the platform cache directory, for example `~/.cache/jira-cli/cache.db`; `--config /tmp/config.toml` keeps test cache data beside that config, and `JIRA_CACHE_PATH` overrides the path.

## Commands

```bash
jira cache path
jira cache info --output json
jira cache refresh projects
jira cache refresh fields
jira cache refresh users --user-query Ada
jira cache refresh boards --project ENG
jira cache refresh sprints --board 42
jira cache clear --yes
```

`jira cache refresh` with no resource refreshes projects, fields, users, boards, sprints, and epics. If `[cache].enabled = false`, pass `--force` to refresh anyway.

## Dynamic Completion Candidates

```bash
jira completions dynamic project EN
jira completions dynamic field Customer
jira completions dynamic user Ada
jira completions dynamic board Eng
jira completions dynamic sprint Sprint
```

Dynamic completion commands never call Jira. Missing or empty cache data returns no candidates and exits successfully.

## Field Name Resolution

After `jira cache refresh fields`, issue create/edit and bulk edit can resolve human field names:

```bash
jira issue edit ENG-123 --set 'Customer Tier={"value":"Gold"}'
jira bulk edit --keys ENG-123 --set 'Customer Tier=Gold'
```

Ambiguous field names fail with candidate field IDs. Explicit `customfield_*` IDs always work.
