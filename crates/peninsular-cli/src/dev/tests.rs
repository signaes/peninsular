use std::fs;
use std::path::Path;

use insular::dev::{BuildEvent, DevError, DevOptions};

use super::stamp::{RELOAD_STAMP, touch_reload};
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

fn write_broken_views(views: &Path) {
    write_views(views);
    fs::write(views.join("pages/index.html"), "<div :if=\"\">broken</div>").unwrap();
}

#[test]
fn app_command_runs_cargo_in_the_project_root() {
    let root = tempfile::tempdir().unwrap();
    let command = app_command(root.path());

    assert_eq!(command.get_program(), "cargo");
    assert_eq!(command.get_args().collect::<Vec<_>>(), vec!["run"]);
    assert_eq!(command.get_current_dir(), Some(root.path()));
}

#[test]
fn touch_reload_starts_at_one_and_increments_deterministically() {
    let root = tempfile::tempdir().unwrap();
    let views = root.path().join("app/views");
    let stamp = views.join("dist").join(RELOAD_STAMP);
    let mut counter = 0;

    assert_eq!(touch_reload(&views, &mut counter).unwrap(), 1);
    assert_eq!(fs::read_to_string(&stamp).unwrap(), "1\n");

    assert_eq!(touch_reload(&views, &mut counter).unwrap(), 2);
    assert_eq!(fs::read_to_string(&stamp).unwrap(), "2\n");
}

#[test]
fn touch_reload_keeps_incrementing_after_a_clean_build_removes_dist() {
    let root = tempfile::tempdir().unwrap();
    let views = root.path().join("app/views");
    let mut counter = 0;

    assert_eq!(touch_reload(&views, &mut counter).unwrap(), 1);
    fs::remove_dir_all(views.join("dist")).unwrap();

    assert_eq!(touch_reload(&views, &mut counter).unwrap(), 2);
    assert_eq!(
        fs::read_to_string(views.join("dist").join(RELOAD_STAMP)).unwrap(),
        "2\n"
    );
}

#[test]
fn touch_reload_continues_an_existing_stamp_from_disk() {
    let root = tempfile::tempdir().unwrap();
    let views = root.path().join("app/views");
    fs::create_dir_all(views.join("dist")).unwrap();
    fs::write(views.join("dist").join(RELOAD_STAMP), "5\n").unwrap();
    let mut counter = 0;

    assert_eq!(touch_reload(&views, &mut counter).unwrap(), 6);
    assert_eq!(
        fs::read_to_string(views.join("dist").join(RELOAD_STAMP)).unwrap(),
        "6\n"
    );
}

#[test]
fn touch_reload_restarts_when_the_stamp_is_unreadable() {
    let root = tempfile::tempdir().unwrap();
    let views = root.path().join("app/views");
    fs::create_dir_all(views.join("dist")).unwrap();
    fs::write(views.join("dist").join(RELOAD_STAMP), "not a number").unwrap();
    let mut counter = 0;

    assert_eq!(touch_reload(&views, &mut counter).unwrap(), 1);
    assert_eq!(
        fs::read_to_string(views.join("dist").join(RELOAD_STAMP)).unwrap(),
        "1\n"
    );
}

#[test]
fn built_event_touches_the_reload_stamp() {
    let root = tempfile::tempdir().unwrap();
    let views = root.path().join("app/views");
    let report = BuildReport {
        pages: 1,
        assets: 2,
        islands: 0,
        out: views.join("dist"),
    };
    let mut counter = 0;

    record_event(BuildEvent::Built(report), &views, &mut counter);

    let stamp = views.join("dist").join(RELOAD_STAMP);
    assert_eq!(fs::read_to_string(stamp).unwrap(), "1\n");
}

#[tokio::test]
async fn broken_initial_build_fails_fast_with_diagnostics() {
    let root = tempfile::tempdir().unwrap();
    let views = root.path().join("app/views");
    write_broken_views(&views);

    let result = insular::dev::watch(&views, DevOptions::default()).await;

    let failure = match result {
        Err(DevError::Build(failure)) => failure,
        Ok(_) => panic!("broken views must fail the initial build"),
        Err(other) => panic!("expected a build failure, got {other}"),
    };
    assert!(
        failure.error().to_string().contains("index.html"),
        "{}",
        failure.error()
    );

    let mut counter = 0;
    record_event(BuildEvent::Failed(failure), &views, &mut counter);
    let stamp = views.join("dist").join(RELOAD_STAMP);
    assert_eq!(fs::read_to_string(stamp).unwrap(), "1\n");
}

#[tokio::test]
async fn valid_views_build_and_watch_starts() {
    let root = tempfile::tempdir().unwrap();
    let views = root.path().join("app/views");
    write_views(&views);

    let mut watch = insular::dev::watch(&views, DevOptions::default())
        .await
        .unwrap();

    assert_eq!(watch.initial_report().pages, 1);
    assert_eq!(watch.initial_report().out, views.join("dist"));
    watch.shutdown().await;
}
