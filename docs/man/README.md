# Generated Man Pages

This directory contains roff man pages generated from the clap command tree.

Regenerate them after changing CLI arguments or command help:

```bash
cargo build
./target/debug/jira completions man --dir docs/man
```

Useful pages:

```bash
man docs/man/jira.1
man docs/man/jira-issue-create.1
man docs/man/jira-comment-add.1
man docs/man/jira-worklog-add.1
```
