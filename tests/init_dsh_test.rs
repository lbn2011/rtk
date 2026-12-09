//! DSH init stages a bundle; DSH owns installation, activation and execution.

mod common;

use std::path::Path;
use std::process::{Command, Output, Stdio};

fn rtk(project: &Path) -> Command {
    let mut cmd = common::rtk_command();
    cmd.current_dir(project)
        .env("HOME", project)
        .env("XDG_CONFIG_HOME", project.join(".config"))
        .env("DSH_HOME", project.join("dsh-profile"))
        .stdin(Stdio::null());
    cmd
}

fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("UTF-8 output")
}

#[test]
fn dsh_cli_dry_run_and_show_do_not_write() {
    let project = common::tempdir();
    let stdout = success(
        rtk(project.path())
            .args(["init", "--agent", "dsh", "--dry-run"])
            .output()
            .expect("dry run"),
    );
    assert!(stdout.contains("[dry-run] Would write"));
    assert!(stdout.contains(&project.path().join(".rtk/dsh").display().to_string()));
    assert!(stdout.contains("DSH Plugin Manager"));
    assert!(stdout.contains("activation are separate"));
    let shown = success(
        rtk(project.path())
            .args(["init", "--agent", "dsh", "--show"])
            .output()
            .expect("show"),
    );
    assert!(shown.contains("No RTK-managed DSH bundle"));
    assert!(!project.path().join(".rtk").exists());
    assert!(!project.path().join(".claude").exists());
    assert!(!project.path().join("dsh-profile").exists());
}

#[test]
fn dsh_cli_materializes_shows_and_uninstalls_without_profile_changes() {
    let project = common::tempdir();
    success(
        rtk(project.path())
            .args(["init", "--agent", "dsh"])
            .output()
            .expect("init"),
    );
    let dir = project.path().join(".rtk/dsh");
    assert_eq!(
        std::fs::read_to_string(dir.join("index.js")).expect("plugin"),
        include_str!("../hooks/dsh/index.js")
    );
    assert!(dir.join("locale/zh.json").exists());
    let shown = success(
        rtk(project.path())
            .args(["init", "--agent", "dsh", "--show"])
            .output()
            .expect("show"),
    );
    assert!(shown.contains("index.js: unchanged"));
    assert!(shown.contains("activation must be checked separately"));
    success(
        rtk(project.path())
            .args(["init", "--agent", "dsh", "--uninstall"])
            .output()
            .expect("uninstall"),
    );
    assert!(!dir.exists());
    assert!(!project.path().join(".claude").exists());
    assert!(!project.path().join("dsh-profile").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn dsh_global_cli_uses_rtk_config_directory() {
    let project = common::tempdir();
    let stdout = success(
        rtk(project.path())
            .args(["init", "--agent", "dsh", "-g"])
            .output()
            .expect("global init"),
    );
    let dir = project.path().join(".config/rtk/dsh");
    assert!(dir.join("package.json").exists(), "{stdout}");
    assert!(stdout.contains(&dir.display().to_string()));
    assert!(!project.path().join(".rtk").exists());
    assert!(!project.path().join("dsh-profile").exists());
    success(
        rtk(project.path())
            .args(["init", "--agent", "dsh", "-g", "--uninstall"])
            .output()
            .expect("global uninstall"),
    );
    assert!(!dir.exists());
}

#[test]
fn dsh_hook_check_describes_output_filter_without_rewrite() {
    let project = common::tempdir();
    let out = rtk(project.path())
        .args(["hook", "check", "--agent", "dsh", "cargo", "test"])
        .output()
        .expect("hook diagnostic");
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let diagnostic = String::from_utf8_lossy(&out.stderr);
    assert!(
        diagnostic.contains("POST-EXEC OUTPUT FILTER"),
        "{diagnostic}"
    );
    assert!(diagnostic.contains("no command rewrite"));
}
