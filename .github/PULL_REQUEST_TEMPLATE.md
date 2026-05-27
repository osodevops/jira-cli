## Summary

Explain the change, motivation, and user impact.

## Changes

- 

## Verification

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --all-targets --all-features -- -D warnings`
- [ ] `cargo test --all-targets --all-features`
- [ ] `cargo audit`
- [ ] `cargo build --release`
- [ ] `./target/release/jira --help >/dev/null`
- [ ] `./target/release/jira completions man --dir /tmp/jira-man`

## Release impact

- [ ] No release impact
- [ ] User-facing behavior changed
- [ ] New command, flag, output field, or exit code
- [ ] Docs, README, examples, completions, or man pages updated
- [ ] Packaging, Homebrew, Scoop, or GitHub Actions changed

## Safety

- [ ] No secrets, tokens, private Jira data, or debug credentials are committed.
- [ ] Mutating commands support confirmation, `--no-input`, or `--dry-run` where appropriate.
- [ ] Machine-readable output remains stable or the change is documented.
