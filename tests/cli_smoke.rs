use assert_cmd::Command;
use predicates::prelude::*;

#[test]
fn help_works() {
    Command::cargo_bin("jira")
        .unwrap()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("A fast, agent-friendly CLI"));
}

#[test]
fn version_works() {
    Command::cargo_bin("jira")
        .unwrap()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains("jira"));
}

#[test]
fn no_args_shows_help() {
    Command::cargo_bin("jira")
        .unwrap()
        .assert()
        .success()
        .stdout(predicate::str::contains("Usage:"));
}

#[test]
fn config_init_creates_file() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = dir.path().join("config.toml");

    Command::cargo_bin("jira")
        .unwrap()
        .args([
            "config",
            "init",
            "--config",
            config_path.to_str().unwrap(),
            "--site",
            "example.atlassian.net",
            "--email",
            "me@example.com",
        ])
        .assert()
        .success();

    assert!(config_path.exists());
}

#[test]
fn comment_add_no_input_blocks_stdin() {
    Command::cargo_bin("jira")
        .unwrap()
        .args([
            "--no-input",
            "--output",
            "json",
            "comment",
            "add",
            "ENG-1",
            "--body",
            "-",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("validation_error"));
}
