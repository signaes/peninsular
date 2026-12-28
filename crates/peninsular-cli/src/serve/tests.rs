use std::fs;
use std::path::{Path, PathBuf};

use super::watch::{FileStamp, Snapshot, changed_paths, should_rebuild, snapshot};
use super::*;

fn write_views(views: &Path) {
    fs::create_dir_all(views.join("layouts")).unwrap();
    fs::create_dir_all(views.join("pages")).unwrap();
    fs::write(views.join("insular.json"), r#"{"layout": "application"}"#).unwrap();
    fs::write(
        views.join("layouts/application.html"),
        "<html><body><slot></slot></body></html>",
    )
    .unwrap();
    fs::write(views.join("pages/index.html"), "<h1>Home</h1>").unwrap();
}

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
    assert_eq!(serve_url(&config.bind), "http://127.0.0.1:4567");
}

#[test]
fn build_views_writes_dist_html_and_assets_manifest() {
    let root = tempfile::tempdir().unwrap();
    let views = root.path().join("app/views");
    write_views(&views);

    let report = build_views(&views).unwrap();

    assert_eq!(report.pages, 1);
    assert_eq!(report.out, views.join("dist"));
    assert!(views.join("dist/index.html").is_file());
    assert!(views.join("dist/assets.json").is_file());
}

#[test]
fn build_views_propagates_a_broken_template_error() {
    let root = tempfile::tempdir().unwrap();
    let views = root.path().join("app/views");
    write_views(&views);
    fs::write(views.join("pages/index.html"), "<div :if=\"\">broken</div>").unwrap();

    let err = build_views(&views).unwrap_err();
    let message = err.to_string();

    assert!(!message.is_empty());
    assert!(message.contains("index.html"), "{message}");
}

#[test]
fn should_rebuild_follows_changed_paths() {
    let absolute_root = Path::new("/app/views");
    let relative_root = Path::new("app/views");
    let cases: &[(&str, &Path, Vec<PathBuf>, bool)] = &[
        ("no changes", absolute_root, vec![], false),
        (
            "page template",
            absolute_root,
            vec![PathBuf::from("/app/views/pages/index.html")],
            true,
        ),
        (
            "design system",
            absolute_root,
            vec![PathBuf::from("/app/views/DESIGN.md")],
            true,
        ),
        (
            "static source",
            absolute_root,
            vec![PathBuf::from("/app/views/static/site.css")],
            true,
        ),
        (
            "component source",
            absolute_root,
            vec![PathBuf::from("/app/views/components/card.html")],
            true,
        ),
        (
            "insular config",
            absolute_root,
            vec![PathBuf::from("/app/views/insular.json")],
            true,
        ),
        (
            "relative page",
            absolute_root,
            vec![PathBuf::from("pages/index.html")],
            true,
        ),
        (
            "relative prefixed page",
            relative_root,
            vec![PathBuf::from("app/views/pages/index.html")],
            true,
        ),
        (
            "dist asset ignored",
            absolute_root,
            vec![PathBuf::from("/app/views/dist/static/style.css")],
            false,
        ),
        (
            "dist manifest ignored",
            absolute_root,
            vec![PathBuf::from("/app/views/dist/assets.json")],
            false,
        ),
        (
            "relative dist ignored",
            absolute_root,
            vec![PathBuf::from("dist/assets.json")],
            false,
        ),
        (
            "outside views root ignored",
            absolute_root,
            vec![PathBuf::from("/app/src/main.rs")],
            false,
        ),
        (
            "views root itself ignored",
            absolute_root,
            vec![PathBuf::from("/app/views")],
            false,
        ),
        (
            "parent traversal ignored",
            absolute_root,
            vec![PathBuf::from("../secret.html")],
            false,
        ),
        (
            "dist change with page change",
            absolute_root,
            vec![
                PathBuf::from("/app/views/dist/assets.json"),
                PathBuf::from("/app/views/pages/index.html"),
            ],
            true,
        ),
    ];

    for (name, views_root, changed, expected) in cases {
        assert_eq!(
            should_rebuild(changed, views_root),
            *expected,
            "case `{name}`"
        );
    }
}

fn stamp(size: u64) -> FileStamp {
    FileStamp {
        modified: None,
        size,
    }
}

#[test]
fn changed_paths_reports_added_removed_and_modified_in_order() {
    let mut previous = Snapshot::new();
    previous.insert(PathBuf::from("pages/old.html"), stamp(1));
    previous.insert(PathBuf::from("pages/index.html"), stamp(1));
    previous.insert(PathBuf::from("layouts/application.html"), stamp(1));

    let mut current = Snapshot::new();
    current.insert(PathBuf::from("pages/index.html"), stamp(2));
    current.insert(PathBuf::from("layouts/application.html"), stamp(1));
    current.insert(PathBuf::from("DESIGN.md"), stamp(3));

    let changed = changed_paths(&previous, &current);

    assert_eq!(
        changed,
        vec![
            PathBuf::from("DESIGN.md"),
            PathBuf::from("pages/index.html"),
            PathBuf::from("pages/old.html"),
        ]
    );
}

#[test]
fn snapshot_ignores_dist_and_detects_page_changes() {
    let root = tempfile::tempdir().unwrap();
    let views = root.path().join("app/views");
    write_views(&views);
    fs::create_dir_all(views.join("dist")).unwrap();
    fs::write(views.join("dist/assets.json"), "{}").unwrap();

    let first = snapshot(&views);

    assert!(first.contains_key(Path::new("pages/index.html")));
    assert!(!first.contains_key(Path::new("dist/assets.json")));

    fs::write(views.join("pages/index.html"), "<h1>Home, again</h1>").unwrap();
    let second = snapshot(&views);
    let changed = changed_paths(&first, &second);

    assert_eq!(changed, vec![PathBuf::from("pages/index.html")]);
    assert!(should_rebuild(&changed, &views));
}

#[test]
fn snapshot_of_missing_directory_is_empty() {
    let root = tempfile::tempdir().unwrap();

    assert!(snapshot(&root.path().join("missing")).is_empty());
}

#[test]
fn app_command_runs_cargo_in_the_project_root() {
    let root = tempfile::tempdir().unwrap();
    let command = app_command(root.path());

    assert_eq!(command.get_program(), "cargo");
    assert_eq!(command.get_args().collect::<Vec<_>>(), vec!["run"]);
    assert_eq!(command.get_current_dir(), Some(root.path()));
}
