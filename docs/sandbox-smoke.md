# Jira Cloud Sandbox Smoke Test

The repository includes a manual GitHub Actions workflow, `Jira Cloud Smoke`, for validating the CLI against a real Jira Cloud sandbox. It is intentionally separate from normal CI because it creates, edits, comments on, logs work against, attaches a file to, and deletes a real issue.

## Required Sandbox

Use a dedicated Jira Cloud sandbox project. The token should belong to an automation user with permission to:

- browse the project
- create issues
- edit issues
- delete issues
- add, update, and delete comments
- add worklogs
- upload and list attachments
- read users, fields, and project metadata

Do not point this workflow at a production Jira project.

## GitHub Secrets And Variables

Configure these repository secrets:

| Name | Description |
|---|---|
| `JIRA_SMOKE_SITE` | Jira Cloud site, for example `example.atlassian.net` |
| `JIRA_SMOKE_EMAIL` | Automation user's Atlassian account email |
| `JIRA_SMOKE_TOKEN` | Jira API token for the automation user |
| `JIRA_SMOKE_PROJECT` | Sandbox project key |

Optional repository variable:

| Name | Default | Description |
|---|---|---|
| `JIRA_SMOKE_ISSUE_TYPE` | `Task` | Issue type to create during the smoke run |
| `JIRA_SMOKE_BOARD_ID` | unset | Optional Scrum/Kanban board ID for Agile and sprint smoke checks |

## What The Workflow Tests

The smoke workflow builds the release binary and then runs:

```bash
jira config init
jira auth setup-token
jira auth doctor
jira user current
jira project view
jira field list
jira cache refresh projects
jira cache refresh fields
jira completions dynamic project
jira issue create
jira issue view
jira issue edit
jira issue list
jira bulk comment --dry-run
jira bulk comment
jira comment add
jira comment view
jira comment update
jira worklog add
jira worklog total
jira attachment upload
jira attachment list
jira board view                  # only when JIRA_SMOKE_BOARD_ID is set
jira cache refresh boards        # only when JIRA_SMOKE_BOARD_ID is set
jira cache refresh sprints       # only when JIRA_SMOKE_BOARD_ID is set
jira sprint list                 # only when JIRA_SMOKE_BOARD_ID is set
jira issue list @current-sprint  # only when JIRA_SMOKE_BOARD_ID is set
jira issue delete --yes --no-input
```

The issue delete runs in a cleanup trap, so it is attempted even if a later smoke step fails after issue creation.

## OAuth Manual Smoke

OAuth 3LO needs a one-time browser authorization code, so keep it as a manual local smoke before release:

```bash
CONFIG=$(mktemp -t jira-oauth-smoke.XXXXXX.toml)
jira --config "$CONFIG" config init \
  --site "$JIRA_SMOKE_SITE" \
  --email "$JIRA_SMOKE_EMAIL" \
  --default-project "$JIRA_SMOKE_PROJECT" \
  --force

jira --config "$CONFIG" auth login \
  --client-id "$JIRA_OAUTH_CLIENT_ID" \
  --client-secret "$JIRA_OAUTH_CLIENT_SECRET"

jira --config "$CONFIG" auth doctor --output json
jira --config "$CONFIG" issue list --jql "project = $JIRA_SMOKE_PROJECT" --max 1
jira --config "$CONFIG" auth refresh --output json
```

Use a dedicated Atlassian OAuth 3LO app and sandbox site. Do not paste OAuth authorization codes into CI logs.

## Running It

1. Confirm the secrets point at a sandbox project.
2. Open GitHub Actions.
3. Select `Jira Cloud Smoke`.
4. Run the workflow manually.
5. If the workflow fails after creating an issue, inspect the run logs for `ISSUE_KEY` output or search for summaries matching `jira-cli smoke <run id>`.

## Scheduling

Keep the workflow manual until the sandbox project and token are stable. After that, add a schedule such as:

```yaml
on:
  workflow_dispatch:
  schedule:
    - cron: "17 7 * * 1"
```

Scheduled runs should use a token dedicated to this smoke workflow and should be monitored for cleanup failures.
