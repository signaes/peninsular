use std::fs;
use std::path::Path;

use super::*;

fn app_root(bind: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("Cargo.toml"),
        "[package]\nname = \"app\"\n",
    )
    .unwrap();
    fs::write(
        root.path().join("Peninsular.toml"),
        format!("[application]\nname = \"app\"\n\n[server]\nbind = \"{bind}\"\n"),
    )
    .unwrap();
    root
}

#[test]
fn load_config_requires_a_peninsular_app() {
    let root = tempfile::tempdir().unwrap();
    let err = load_config(root.path()).unwrap_err().to_string();

    assert!(err.contains("Peninsular.toml"), "{err}");
}

#[test]
fn load_config_requires_a_cargo_manifest() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("Peninsular.toml"), "[application]\n").unwrap();
    let err = load_config(root.path()).unwrap_err().to_string();

    assert!(err.contains("Cargo.toml"), "{err}");
}

#[test]
fn load_config_reads_the_bind_address() {
    let root = app_root("127.0.0.1:4567");
    let config = load_config(root.path()).unwrap();

    assert_eq!(config.bind, "127.0.0.1:4567");
}

#[test]
fn release_command_runs_cargo_in_release_mode_without_a_binary() {
    let root = app_root("127.0.0.1:4567");
    let target = root.path().join("target");
    let command = release_command_in(root.path(), &target);

    assert_eq!(command.get_program(), "cargo");
    assert_eq!(
        command.get_args().collect::<Vec<_>>(),
        vec!["run", "--release"]
    );
    assert_eq!(command.get_current_dir(), Some(root.path()));
}

#[test]
fn release_command_prefers_the_built_release_binary() {
    let root = app_root("127.0.0.1:4567");
    let target = root.path().join("target");
    let binary = target.join("release/app");
    fs::create_dir_all(binary.parent().unwrap()).unwrap();
    fs::write(&binary, "#!/bin/sh\n").unwrap();

    let command = release_command_in(root.path(), &target);

    assert_eq!(command.get_program(), binary.as_os_str());
    assert_eq!(command.get_args().count(), 0);
    assert_eq!(command.get_current_dir(), Some(root.path()));
}

#[test]
fn package_name_reads_the_manifest() {
    let root = app_root("127.0.0.1:4567");

    assert_eq!(package_name(root.path()).as_deref(), Some("app"));
    assert_eq!(package_name(Path::new("/missing")), None);
}
