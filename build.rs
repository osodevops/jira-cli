fn main() {
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/packed-refs");

    if let Ok(head) = std::fs::read_to_string(".git/HEAD") {
        if let Some(ref_name) = head.strip_prefix("ref: ") {
            println!("cargo:rerun-if-changed=.git/{}", ref_name.trim());
        }
    }

    let git_hash = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .and_then(|output| {
            if output.status.success() {
                String::from_utf8(output.stdout).ok()
            } else {
                None
            }
        })
        .filter(|hash| !hash.trim().is_empty())
        .unwrap_or_else(|| "unknown".to_string());

    println!("cargo:rustc-env=JIRA_GIT_HASH={}", git_hash.trim());
}
