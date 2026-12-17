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

/// SPEC-046 D1: `-SimThread` (with the frame log) asks for the simulation thread and says so.
#[test]
fn play_sim_thread_is_passed_with_the_frame_log() {
    let out = dry_run("play.ps1", &["-Log", "-SimThread"]);
    assert!(command_line(&out).contains("--sim-thread"), "{out}");
    assert!(out.contains("ticks=simulation thread"), "{out}");
    assert!(out.contains("RUSTIBITES_LOG_FRAMES=1"), "{out}");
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

/// Runs a launcher WITHOUT `-DryRun` (only for paths that never open the window).
fn run_real(script: &str, extra: &[&str], viewer_exe: Option<&std::path::Path>) -> (i32, String) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(root.join("scripts").join(script))
        .args(extra);
    if let Some(exe) = viewer_exe {
        cmd.env("RUSTIBITES_LAUNCHER_EXE", exe);
    }
    let out = cmd.output().expect("powershell must be available");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().expect("exit code"), text)
}

#[test]
fn missing_save_fails_clearly_before_building() {
    let started = std::time::Instant::now();
    let (code, out) = run_real("play.ps1", &["-Save", "no\\such\\dir\\Missing.zip"], None);
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("no\\such\\dir\\Missing.zip"), "{out}");
    assert!(out.contains("without -Save"), "{out}");
    assert!(
        !out.contains("Compiling") && !out.contains("Finished"),
        "{out}"
    );
    assert!(started.elapsed().as_secs() < 30, "should not compile");
}

#[test]
fn viewer_failure_shows_its_stderr_and_propagates_exit_code() {
    let dir = std::env::temp_dir().join(format!("rustibites-launcher-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("fake-viewer.cmd");
    std::fs::write(
        &fake,
        "@echo off\r\necho error: synthetic startup failure 1>&2\r\nexit /b 1\r\n",
    )
    .unwrap();
    for script in ["play.ps1", "debug.ps1"] {
        let (code, out) = run_real(script, &[], Some(&fake));
        assert_eq!(code, 1, "{script}: {out}");
        assert!(out.contains("synthetic startup failure"), "{script}: {out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn viewer_success_returns_zero_without_noise() {
    let dir = std::env::temp_dir().join(format!("rustibites-launcher-ok-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("fake-viewer.cmd");
    std::fs::write(&fake, "@echo off\r\nexit /b 0\r\n").unwrap();
    let (code, out) = run_real("play.ps1", &[], Some(&fake));
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("error:"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
