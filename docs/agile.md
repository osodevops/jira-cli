# Agile Boards, Sprints, And Epics

Agile commands use the Jira Software Cloud Agile REST API under `/rest/agile/1.0`.

## Boards

```bash
jira board list --project ENG
jira board view 42
jira board config 42
jira board backlog 42 --output json
```

## Sprints

```bash
jira sprint list --board 42 --state active
jira sprint current --board 42
jira sprint previous --board 42
jira sprint create --board 42 --name 'Sprint 87' --goal 'Ship CLI'
jira sprint start 412 --start '2026-06-01T09:00:00.000+0000' --end '2026-06-14T17:00:00.000+0000'
jira sprint close 412
jira sprint add-issues 412 ENG-123 ENG-124
jira sprint remove-issues 412 ENG-123
```

If `--board` is omitted, the CLI uses `default_board`. If only `default_project` is configured, it resolves a single matching cached board. Multiple matching boards fail with candidates.

## Epics

```bash
jira epic list --board 42
jira epic view ENG-100
jira epic add-issues ENG-100 ENG-123
jira epic remove-issues ENG-100 ENG-123
```

## JQL Sprint Macros

```bash
jira issue list --jql 'project = ENG AND @current-sprint' --board 42
jira issue list --jql 'project = ENG AND @next-sprint' --board 42
jira issue list --jql 'project = ENG AND @previous-sprint' --board 42
```

The macros resolve to concrete `sprint = <id>` clauses.
