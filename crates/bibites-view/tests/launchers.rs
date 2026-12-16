//! SPEC-042 D4: `scripts/play.ps1` and `scripts/debug.ps1` in `-DryRun` mode
//! (prints the command and environment, never opens the window).

#![cfg(windows)]

use std::path::PathBuf;
use std::process::Command;

fn dry_run(script: &str, extra: &[&str]) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(root.join("scripts").join(script))
        .args(extra)
        .arg("-DryRun")
        .output()
        .expect("powershell must be available");
    assert!(out.status.success(), "{script} {extra:?} failed: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn command_line(out: &str) -> &str {
    out.lines()
        .find(|l| l.starts_with("dry-run: cargo "))
        .expect("dry-run command line")
}

#[test]
fn play_defaults_to_release_all_cores_default_ticks() {
    let out = dry_run("play.ps1", &[]);
    let cmd = command_line(&out);
    assert!(cmd.contains("cargo run --release -p bibites-view"), "{cmd}");
    assert!(cmd.contains("--threads 0"), "{cmd}");
    assert!(
        !cmd.contains("--sim-thread") && !cmd.contains("--fast-math"),
        "{cmd}"
    );
    assert!(out.contains("RUSTIBITES_LOG_FRAMES=<unset>"), "{out}");
}

#[test]
fn play_perf_switches_profile() {
    let out = dry_run("play.ps1", &["-Perf"]);
    let cmd = command_line(&out);
    assert!(
        cmd.contains("--profile perf") && !cmd.contains("--release"),
        "{cmd}"
    );
}

#[test]
fn play_fast_math_is_passed_and_announced() {
    let out = dry_run("play.ps1", &["-FastMath"]);
    assert!(command_line(&out).contains("--fast-math"), "{out}");
    assert!(out.contains("breaks bit-exact"), "{out}");
}

#[test]
fn play_log_sets_frame_log_variable() {
    let out = dry_run("play.ps1", &["-Log"]);
    assert!(out.contains("RUSTIBITES_LOG_FRAMES=1"), "{out}");
    assert!(command_line(&out).contains("2>>"), "{out}");
}

#[test]
fn play_save_path_is_forwarded() {
    let out = dry_run("play.ps1", &["-Save", "C:\\some dir\\a.zip"]);
    assert!(
        command_line(&out).contains("\"C:\\some dir\\a.zip\""),
        "{out}"
    );
}

#[test]
fn debug_uses_dev_profile_and_warns() {
    let out = dry_run("debug.ps1", &[]);
    let cmd = command_line(&out);
    assert!(
        cmd.starts_with("dry-run: cargo run -p bibites-view"),
        "{cmd}"
    );
    assert!(
        !cmd.contains("--release") && !cmd.contains("--profile"),
        "{cmd}"
    );
    assert!(out.contains("DEBUG BUILD"), "{out}");
}
