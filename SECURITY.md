# Security Policy

Please report vulnerabilities privately to the repository owner.

The CLI must not store Jira tokens in plaintext config files. Tokens are stored
in the operating-system keyring when available, with an encrypted fallback file.
