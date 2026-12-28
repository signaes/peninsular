use std::time::Duration;

use super::*;

fn stamp(secs: u64, size: u64) -> FileFingerprint {
    FileFingerprint {
        modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs)),
        size,
    }
}

fn assets(
    manifest: Option<FileFingerprint>,
    tokens: Option<FileFingerprint>,
    reload: Option<FileFingerprint>,
) -> AssetsFingerprint {
    AssetsFingerprint {
        manifest,
        tokens,
        reload,
    }
}

#[test]
fn unchanged_mtime_and_size_do_not_signal_a_reload() {
    let previous = assets(Some(stamp(10, 100)), Some(stamp(20, 50)), Some(stamp(5, 2)));
    let current = assets(Some(stamp(10, 100)), Some(stamp(20, 50)), Some(stamp(5, 2)));

    assert!(!file_changed(Some(stamp(10, 100)), Some(stamp(10, 100))));
    assert!(!assets_changed(&previous, &current));
}

#[test]
fn changed_mtime_or_size_signals_a_reload() {
    assert!(file_changed(Some(stamp(10, 100)), Some(stamp(11, 100))));
    assert!(file_changed(Some(stamp(10, 100)), Some(stamp(10, 101))));

    let previous = assets(Some(stamp(10, 100)), None, None);
    let changed_manifest = assets(Some(stamp(10, 101)), None, None);
    let changed_tokens = assets(Some(stamp(10, 100)), Some(stamp(30, 10)), None);

    assert!(assets_changed(&previous, &changed_manifest));
    assert!(assets_changed(&previous, &changed_tokens));
}

#[test]
fn changed_reload_stamp_signals_a_reload_even_when_assets_are_unchanged() {
    let previous = assets(
        Some(stamp(10, 100)),
        Some(stamp(20, 50)),
        Some(stamp(30, 2)),
    );
    let bumped = assets(
        Some(stamp(10, 100)),
        Some(stamp(20, 50)),
        Some(stamp(31, 2)),
    );
    let without_stamp = assets(Some(stamp(10, 100)), Some(stamp(20, 50)), None);
    let with_stamp = assets(
        Some(stamp(10, 100)),
        Some(stamp(20, 50)),
        Some(stamp(30, 2)),
    );

    assert!(assets_changed(&previous, &bumped));
    assert!(assets_changed(&without_stamp, &with_stamp));
}

#[test]
fn missing_files_appear_and_disappear_as_changes() {
    assert!(!file_changed(None, None));
    assert!(file_changed(None, Some(stamp(10, 100))));
    assert!(file_changed(Some(stamp(10, 100)), None));

    let absent = assets(None, None, None);
    let built = assets(Some(stamp(10, 100)), None, None);

    assert!(!assets_changed(&absent, &absent));
    assert!(assets_changed(&absent, &built));
    assert!(assets_changed(&built, &absent));
}

#[test]
fn reading_a_missing_dist_produces_an_absent_fingerprint() {
    let dir = tempfile::tempdir().unwrap();

    assert_eq!(
        AssetsFingerprint::read(dir.path()),
        assets(None, None, None)
    );
}

#[test]
fn reading_built_files_tracks_manifest_tokens_and_reload_stamp() {
    let dir = tempfile::tempdir().unwrap();
    let dist = dir.path().join("dist");
    std::fs::create_dir_all(&dist).unwrap();
    std::fs::write(dist.join("assets.json"), "{}").unwrap();
    std::fs::write(dist.join("insular-tokens.css"), ":root {}").unwrap();
    std::fs::write(dist.join(RELOAD_STAMP), "1\n").unwrap();

    let before = AssetsFingerprint::read(dir.path());
    assert!(before.manifest.is_some());
    assert!(before.tokens.is_some());
    assert!(before.reload.is_some());

    std::fs::write(
        dist.join("assets.json"),
        r#"{"/static/a.css":"/static/a.1.css"}"#,
    )
    .unwrap();
    let after = AssetsFingerprint::read(dir.path());

    assert!(assets_changed(&before, &after));
}

#[test]
fn bumping_only_the_reload_stamp_triggers_a_reload() {
    let dir = tempfile::tempdir().unwrap();
    let dist = dir.path().join("dist");
    std::fs::create_dir_all(&dist).unwrap();
    std::fs::write(dist.join("assets.json"), "{}").unwrap();
    std::fs::write(dist.join("insular-tokens.css"), ":root {}").unwrap();
    std::fs::write(dist.join(RELOAD_STAMP), "1\n").unwrap();

    let before = AssetsFingerprint::read(dir.path());
    std::fs::write(dist.join(RELOAD_STAMP), "2\n").unwrap();
    let after = AssetsFingerprint::read(dir.path());

    assert!(assets_changed(&before, &after));
}

mod integration {
    use std::time::Duration;

    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use axum::response::{IntoResponse, Response};
    use axum::routing::get;
    use tokio_stream::StreamExt;

    use super::super::*;
    use crate::config::Environment;
    use crate::testing::TestApp;
    use crate::view::Fragment;

    fn project_fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let views = dir.path().join("app/views");
        std::fs::create_dir_all(views.join("layouts")).unwrap();
        std::fs::create_dir_all(views.join("pages")).unwrap();
        std::fs::create_dir_all(views.join("components")).unwrap();
        std::fs::write(views.join("insular.json"), r#"{"layout": "application"}"#).unwrap();
        std::fs::write(
            views.join("layouts/application.html"),
            "<html><head><title>App</title></head><body><main><slot></slot></main></body></html>",
        )
        .unwrap();
        std::fs::write(views.join("pages/home.html"), "<h1>Home</h1>").unwrap();
        std::fs::write(views.join("components/badge.html"), "<span>Badge</span>").unwrap();
        dir
    }

    async fn home(State(state): State<AppState>) -> Response {
        state
            .view
            .render_page("home", serde_json::json!({}))
            .unwrap()
            .into_response()
    }

    async fn component(State(state): State<AppState>) -> Response {
        state
            .view
            .render_component("badge", serde_json::json!({}))
            .unwrap()
            .into_response()
    }

    async fn partial(State(state): State<AppState>) -> Response {
        Fragment::from_template(&state.view, "home", serde_json::json!({}))
            .unwrap()
            .into_response()
    }

    async fn app_with(root: &std::path::Path, env: Environment) -> TestApp {
        TestApp::new_in_with_env(root, env)
            .await
            .unwrap()
            .route("/", get(home))
            .route("/component", get(component))
            .route("/partial", get(partial))
    }

    #[tokio::test]
    async fn development_pages_carry_the_reload_script_and_production_pages_do_not() {
        let dir = project_fixture();
        let dev = app_with(dir.path(), Environment::Development).await;
        let page = dev.get("/").await.unwrap();
        page.assert_ok()
            .assert_contains(RELOAD_ENDPOINT)
            .assert_contains("data-peninsular-reload")
            .assert_contains("location.reload()");

        let prod = app_with(dir.path(), Environment::Production).await;
        let page = prod.get("/").await.unwrap();
        page.assert_ok()
            .assert_contains("Home")
            .assert_does_not_contain(RELOAD_ENDPOINT)
            .assert_does_not_contain("data-peninsular-reload");
    }

    #[tokio::test]
    async fn fragments_and_partials_never_carry_the_reload_script() {
        let dir = project_fixture();
        let dev = app_with(dir.path(), Environment::Development).await;

        for path in ["/component", "/partial"] {
            let response = dev.get(path).await.unwrap();
            response
                .assert_ok()
                .assert_does_not_contain(RELOAD_ENDPOINT)
                .assert_does_not_contain("data-peninsular-reload");
        }
    }

    #[tokio::test]
    async fn development_events_endpoint_streams_sse_and_reloads_on_build_output() {
        let dir = project_fixture();
        let dev = app_with(dir.path(), Environment::Development).await;
        let request = Request::builder()
            .uri(EVENTS_PATH)
            .body(Body::empty())
            .unwrap();

        let response = dev.request(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(
            content_type.starts_with("text/event-stream"),
            "{content_type}"
        );
        assert_eq!(
            response.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-cache"
        );

        let mut body = response.into_body().into_data_stream();
        let dist = dir.path().join("app/views/dist");
        std::fs::create_dir_all(&dist).unwrap();
        std::fs::write(dist.join("assets.json"), "{}").unwrap();

        let chunk = tokio::time::timeout(Duration::from_secs(2), body.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let text = String::from_utf8_lossy(&chunk);
        assert!(text.contains("data: reload"), "{text:?}");
    }

    #[tokio::test]
    async fn reload_stamp_change_triggers_the_sse_event() {
        let dir = project_fixture();
        let dev = app_with(dir.path(), Environment::Development).await;
        let request = Request::builder()
            .uri(EVENTS_PATH)
            .body(Body::empty())
            .unwrap();

        let response = dev.request(request).await.unwrap();
        let mut body = response.into_body().into_data_stream();
        let dist = dir.path().join("app/views/dist");
        std::fs::create_dir_all(&dist).unwrap();
        std::fs::write(dist.join(RELOAD_STAMP), "1\n").unwrap();

        let chunk = tokio::time::timeout(Duration::from_secs(2), body.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let text = String::from_utf8_lossy(&chunk);
        assert!(text.contains("data: reload"), "{text:?}");
    }

    #[tokio::test]
    async fn production_does_not_mount_the_dev_events_endpoint() {
        let dir = project_fixture();
        let prod = app_with(dir.path(), Environment::Production).await;

        prod.get(EVENTS_PATH).await.unwrap().assert_not_found();
    }
}
