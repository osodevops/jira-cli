# Authentication

`jira-cli` supports scoped API tokens for automation and Atlassian OAuth 2.0 3LO for interactive use.

## API Tokens

```bash
jira config init --site example.atlassian.net --email you@example.com
jira auth setup-token --token "$JIRA_TOKEN"
jira auth doctor --output json
```

Resolution order is environment token, stored token, then profile metadata. `JIRA_TOKEN_<PROFILE>` overrides a single profile, and `JIRA_TOKEN` overrides the active profile.

## OAuth 3LO

Create an Atlassian OAuth 2.0 3LO app, add `http://127.0.0.1:8080/callback` as a callback URL, and grant the Jira scopes your workflows need.

```bash
jira auth login \
  --client-id "$JIRA_OAUTH_CLIENT_ID" \
  --client-secret "$JIRA_OAUTH_CLIENT_SECRET"
```

Useful non-interactive/test form:

```bash
jira auth login \
  --client-id "$JIRA_OAUTH_CLIENT_ID" \
  --client-secret "$JIRA_OAUTH_CLIENT_SECRET" \
  --code "$AUTHORIZATION_CODE" \
  --redirect-uri http://127.0.0.1:8080/callback \
  --cloud-id "$ATLASSIAN_CLOUD_ID"
```

OAuth profiles store `auth_method = "oauth"`, `cloud_id`, `site_url`, and scopes in config. Access and refresh tokens are stored in the OS keychain when available, with encrypted file fallback.

The CLI uses Atlassian's gateway base URL for OAuth profiles: `https://api.atlassian.com/ex/jira/{cloud_id}`.

## Secret Handling

Secrets are redacted from `auth status`, `auth doctor`, JSON output, and `--debug-curl`. Set `JIRA_DISABLE_KEYRING=1` only for CI/tests where keychain access is unavailable and encrypted file storage is preferred.
