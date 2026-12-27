//! SPEC-046 D4: `scripts/tick_cost_runs.ps1` — the summary of synthetic frame logs (`-Analyze`) and the command line (`-DryRun`).
//! Never opens the viewer.

#![cfg(windows)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn script(args: &[&str]) -> Output {
    Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(root().join("scripts").join("tick_cost_runs.ps1"))
        .args(args)
        .output()
        .expect("powershell must be available")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// One per-second line in the format the viewer prints, with the given ticker cost.
fn line(ms_per_tick: f64, cpu: &str, tuner: &str) -> String {
    format!(
        "frame log: 60.0 fps over 60 frames | ms/frame: advance 1.00 | 10 primitives (0 atlas switches) + 0 dots, 40 pellets, 500 bibites | time panel: 60 fps / 600 tps | route sim-thread: longest frame 3.0 ms (10 ticks) | ticker: 600 ticks, {ms_per_tick:.3} ms/tick, cpu {cpu}, 4200/4700 MHz | window: cpu 3 (P), 4200/4700 MHz | tuner: now {tuner}, ms/tick by way [inline 0.100, pool0 0.090], probes 2 (aborted 0), switches 1 | phases ms/tick: clock 0.001, body {:.3}, physics {:.3}, sensing 0.010",
        ms_per_tick * 0.6,
        ms_per_tick * 0.3,
    )
}

fn write_log(dir: &Path, name: &str, ms_per_tick: f64, cpu: &str) -> String {
    let mut text = String::from("some startup noise\n");
    for _ in 0..5 {
        writeln!(text, "{}", line(ms_per_tick, cpu, "pool0")).unwrap();
    }
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "rustibites-tick-cost-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run_lines(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.starts_with("run ")).collect()
}

#[test]
fn a_run_at_1_6x_the_median_is_marked_high_level_and_one_at_1_2x_is_not() {
    let dir = scratch("levels");
    // Medians of the others are 1.0 ms/tick; run 4 is 1.6x, run 5 is 1.2x.
    let logs = [
        write_log(&dir, "a.log", 1.0, "6 (P)"),
        write_log(&dir, "b.log", 1.0, "6 (P)"),
        write_log(&dir, "c.log", 1.0, "6 (P)"),
        write_log(&dir, "d.log", 1.6, "14 (E)"),
    ];
    let args: Vec<&str> = ["-Analyze"]
        .into_iter()
        .chain(logs.iter().map(String::as_str))
        .collect();
    let out = script(&[args[0], &args[1..].join(",")]);
    assert!(out.status.success(), "{out:?}");
    let text = stdout(&out);
    let lines = run_lines(&text);
    assert_eq!(lines.len(), 4, "{text}");
    assert!(!lines[0].contains("HIGH LEVEL"), "{text}");
    assert!(lines[3].contains("HIGH LEVEL"), "{text}");
    assert!(lines[3].contains("cpu 14 (E) [E 100%]"), "{text}");
    assert!(lines[3].contains("1600.0 us/tick"), "{text}");
    assert!(lines[3].contains("tuner pool0"), "{text}");
    assert!(
        lines[3].contains("top phases ms/tick: body 0.960"),
        "{text}"
    );

    let logs = [
        write_log(&dir, "a.log", 1.0, "6 (P)"),
        write_log(&dir, "b.log", 1.0, "6 (P)"),
        write_log(&dir, "c.log", 1.2, "6 (P)"),
    ];
    let out = script(&["-Analyze", &logs.join(",")]);
    let text = stdout(&out);
    assert!(
        out.status.success() && !text.contains("HIGH LEVEL"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn logs_without_the_ticker_line_or_empty_do_not_break_the_summary() {
    let dir = scratch("broken");
    let empty = dir.join("empty.log");
    std::fs::write(&empty, "").unwrap();
    let old = dir.join("old.log");
    std::fs::write(&old, "frame log: 60.0 fps over 60 frames | 500 bibites\n").unwrap();
    let good = write_log(&dir, "good.log", 1.0, "6 (P)");
    let missing = dir.join("missing.log");
    let list = [
        empty.to_string_lossy(),
        old.to_string_lossy(),
        good.into(),
        missing.to_string_lossy(),
    ]
    .join(",");
    let out = script(&["-Analyze", &list]);
    assert!(out.status.success(), "{out:?}");
    let text = stdout(&out);
    let lines = run_lines(&text);
    assert_eq!(lines.len(), 4, "{text}");
    assert!(
        lines[0].contains("n/a") && lines[0].contains("no ticker line"),
        "{text}"
    );
    assert!(lines[1].contains("no ticker line"), "{text}");
    assert!(
        lines[2].contains("1000.0 us/tick") && !lines[2].contains("HIGH LEVEL"),
        "{text}"
    );
    assert!(lines[3].contains("log missing"), "{text}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_single_run_is_never_marked() {
    let dir = scratch("single");
    let log = write_log(&dir, "a.log", 2.0, "6 (P)");
    let out = script(&["-Analyze", &log]);
    let text = stdout(&out);
    assert!(
        out.status.success() && !text.contains("HIGH LEVEL"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn run_counts_outside_1_to_16_are_rejected() {
    for runs in ["0", "17", "-3"] {
        let out = script(&["-Runs", runs, "-DryRun"]);
        assert_eq!(out.status.code(), Some(2), "-Runs {runs}: {out:?}");
        assert!(stdout(&out).contains("between 1 and 16"), "-Runs {runs}");
    }
    for runs in ["1", "16"] {
        let out = script(&["-Runs", runs, "-DryRun"]);
        assert!(out.status.success(), "-Runs {runs}: {out:?}");
    }
}

#[test]
fn dry_run_prints_one_command_per_run_with_the_chosen_mode() {
    let out = script(&["-DryRun"]);
    let text = stdout(&out);
    assert!(out.status.success(), "{out:?}");
    let commands: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("dry-run: cargo "))
        .collect();
    assert_eq!(commands.len(), 4, "default is 4 runs: {text}");
    assert!(
        commands.iter().all(|c| !c.contains("--sim-thread")),
        "{text}"
    );
    for (i, c) in commands.iter().enumerate() {
        assert!(c.contains(&format!("run-{:02}.log", i + 1)), "{c}");
    }

    let out = script(&["-Runs", "2", "-SimThread", "-DryRun"]);
    let text = stdout(&out);
    let commands: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("dry-run: cargo "))
        .collect();
    assert_eq!(commands.len(), 2, "{text}");
    assert!(
        commands.iter().all(|c| c.contains("--sim-thread")),
        "{text}"
    );
    assert!(text.contains("RUSTIBITES_LOG_FRAMES=1"), "{text}");
}

#[test]
fn an_unquoted_path_with_spaces_is_an_error_and_not_a_silent_analysis() {
    // `-Save C:\a b\c.zip` reaches the script as `-Save C:\a` plus the stray `b\c.zip`: it must fail, not become an `-Analyze` list.
    let out = script(&[
        "-Runs", "1", "-Seconds", "60", "-DryRun", "-Save", "C:\\a", "b\\c.zip",
    ]);
    assert!(
        !out.status.success(),
        "a stray argument is refused: {out:?}"
    );
    assert!(
        !stdout(&out).contains("log missing"),
        "it is not taken for logs to analyse: {}",
        stdout(&out)
    );
}

#[test]
fn speed_reaches_the_viewer_command_only_when_given() {
    let with = stdout(&script(&["-Runs", "2", "-Speed", "5", "-DryRun"]));
    let commands: Vec<&str> = with
        .lines()
        .filter(|l| l.starts_with("dry-run: cargo "))
        .collect();
    assert_eq!(commands.len(), 2, "{with}");
    assert!(commands.iter().all(|c| c.contains("--speed 5")), "{with}");
    let without = stdout(&script(&["-Runs", "1", "-DryRun"]));
    assert!(!without.contains("--speed"), "{without}");
}

#[test]
fn the_debug_controls_reach_the_viewer_environment_only_when_given() {
    let on = stdout(&script(&[
        "-Runs",
        "1",
        "-SimThread",
        "-NoPublish",
        "-PinCpu",
        "6",
        "-DryRun",
    ]));
    assert!(on.contains("RUSTIBITES_DEBUG_NO_PUBLISH=1"), "{on}");
    assert!(on.contains("RUSTIBITES_DEBUG_PIN_CPU=6"), "{on}");
    let off = stdout(&script(&["-Runs", "1", "-SimThread", "-DryRun"]));
    assert!(off.contains("RUSTIBITES_DEBUG_NO_PUBLISH=<unset>"), "{off}");
    assert!(off.contains("RUSTIBITES_DEBUG_PIN_CPU=<unset>"), "{off}");
}
