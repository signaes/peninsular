use super::*;

fn write_manifest(root: &std::path::Path, body: &str) {
    let dist = root.join("dist");
    std::fs::create_dir_all(&dist).unwrap();
    std::fs::write(dist.join("assets.json"), body).unwrap();
}

#[test]
fn missing_manifest_keeps_logical_static_paths() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = AssetManifest::load(dir.path()).unwrap();

    assert_eq!(manifest.resolve_static("style.css"), "/static/style.css");
    assert_eq!(
        manifest.resolve_static("fonts/Inter.ttf"),
        "/static/fonts/Inter.ttf"
    );
    assert_eq!(manifest.tokens_url(), None);
}

#[test]
fn manifest_resolves_hashed_urls_and_keeps_unknown_entries_logical() {
    let dir = tempfile::tempdir().unwrap();
    write_manifest(
        dir.path(),
        r#"{
            "/static/style.css": "/static/style.a0182bec.css",
            "/static/fonts/Inter.ttf": "/static/fonts/Inter.29160a80.ttf",
            "/insular-tokens.css": "/insular-tokens.deadbeef.css",
            "/static/empty.css": ""
        }"#,
    );

    let manifest = AssetManifest::load(dir.path()).unwrap();

    assert_eq!(
        manifest.resolve_static("style.css"),
        "/static/style.a0182bec.css"
    );
    assert_eq!(
        manifest.resolve_static("/fonts/Inter.ttf"),
        "/static/fonts/Inter.29160a80.ttf"
    );
    assert_eq!(
        manifest.resolve_static("fonts/Inter.ttf"),
        "/static/fonts/Inter.29160a80.ttf"
    );
    assert_eq!(
        manifest.resolve_static("fonts\\Inter.ttf"),
        "/static/fonts/Inter.29160a80.ttf"
    );
    assert_eq!(
        manifest.resolve_static("missing.css"),
        "/static/missing.css"
    );
    assert_eq!(manifest.resolve_static("empty.css"), "/static/empty.css");
    assert_eq!(manifest.tokens_url(), Some("/insular-tokens.deadbeef.css"));
}

#[test]
fn tokens_file_on_disk_is_used_when_manifest_does_not_list_it() {
    let dir = tempfile::tempdir().unwrap();
    write_manifest(
        dir.path(),
        r#"{"/static/style.css": "/static/style.a0182bec.css"}"#,
    );
    std::fs::write(dir.path().join("dist/insular-tokens.css"), ":root {}").unwrap();

    let manifest = AssetManifest::load(dir.path()).unwrap();

    assert_eq!(manifest.tokens_url(), Some("/insular-tokens.css"));
}

#[test]
fn empty_tokens_entry_ignored_without_tokens_file() {
    let dir = tempfile::tempdir().unwrap();
    write_manifest(dir.path(), r#"{"/insular-tokens.css": ""}"#);

    let manifest = AssetManifest::load(dir.path()).unwrap();

    assert_eq!(manifest.tokens_url(), None);
}

#[test]
fn malformed_manifest_reports_error_instead_of_panicking() {
    let dir = tempfile::tempdir().unwrap();
    write_manifest(dir.path(), "{not json");

    let err = AssetManifest::load(dir.path()).unwrap_err();

    assert!(matches!(err, ViewError::Manifest { .. }));
    assert!(err.to_string().contains("asset manifest error"));
}

#[test]
fn non_object_manifest_reports_error() {
    let dir = tempfile::tempdir().unwrap();
    write_manifest(dir.path(), r#"["/static/style.css"]"#);

    let err = AssetManifest::load(dir.path()).unwrap_err();

    assert!(matches!(err, ViewError::Manifest { .. }));
}

#[test]
fn unreadable_manifest_reports_error() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("dist/assets.json")).unwrap();

    let err = AssetManifest::load(dir.path()).unwrap_err();

    assert!(matches!(err, ViewError::Manifest { .. }));
}

#[test]
fn resolve_request_path_maps_logical_built_and_tokens_paths() {
    let dir = tempfile::tempdir().unwrap();
    write_manifest(
        dir.path(),
        r#"{
            "/static/style.css": "/static/style.a0182bec.css",
            "/insular-tokens.css": "/insular-tokens.deadbeef.css"
        }"#,
    );

    let manifest = AssetManifest::load(dir.path()).unwrap();

    assert_eq!(
        manifest.resolve_request_path("/static/style.css"),
        Some("static/style.a0182bec.css".to_string())
    );
    assert_eq!(
        manifest.resolve_request_path("/static/style.a0182bec.css"),
        Some("static/style.a0182bec.css".to_string())
    );
    assert_eq!(
        manifest.resolve_request_path("/static/missing.css"),
        Some("static/missing.css".to_string())
    );
    assert_eq!(
        manifest.resolve_request_path("/insular-tokens.css"),
        Some("insular-tokens.deadbeef.css".to_string())
    );
    assert_eq!(
        manifest.resolve_request_path("/insular-tokens.deadbeef.css"),
        Some("insular-tokens.deadbeef.css".to_string())
    );
    assert_eq!(manifest.resolve_request_path("/other"), None);
}

#[test]
fn resolve_request_path_without_manifest_keeps_logical_static_paths_only() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = AssetManifest::load(dir.path()).unwrap();

    assert_eq!(
        manifest.resolve_request_path("/static/style.css"),
        Some("static/style.css".to_string())
    );
    assert_eq!(manifest.resolve_request_path("/insular-tokens.css"), None);
}

#[test]
fn manifest_resolves_component_logical_urls_and_keeps_unknown_logical() {
    let dir = tempfile::tempdir().unwrap();
    write_manifest(
        dir.path(),
        r#"{
            "/components/counter.js": "/components/counter.a1b2c3d4.js",
            "/components/nested/team.css": "/components/nested/team.55667788.css",
            "/components/empty.js": "",
            "/components/empty.css": ""
        }"#,
    );

    let manifest = AssetManifest::load(dir.path()).unwrap();

    assert_eq!(
        manifest.resolve_component("/components/counter.js"),
        "/components/counter.a1b2c3d4.js"
    );
    assert_eq!(
        manifest.resolve_component("components/nested/team.css"),
        "/components/nested/team.55667788.css"
    );
    assert_eq!(
        manifest.resolve_component("/components/missing.js"),
        "/components/missing.js"
    );
    assert_eq!(
        manifest.resolve_component("/components/empty.js"),
        "/components/empty.js"
    );
    assert_eq!(
        manifest.resolve_component("/components/empty.css"),
        "/components/empty.css"
    );
}

#[test]
fn resolve_request_path_maps_component_logical_hashed_and_rejects_unsafe_paths() {
    let dir = tempfile::tempdir().unwrap();
    write_manifest(
        dir.path(),
        r#"{
            "/components/counter.js": "/components/counter.a1b2c3d4.js",
            "/components/counter.css": "/components/counter.55667788.css",
            "/components/escape.js": "/components/../assets.json",
            "/components/outside.js": "/static/style.css"
        }"#,
    );

    let manifest = AssetManifest::load(dir.path()).unwrap();

    assert_eq!(
        manifest.resolve_request_path("/components/counter.js"),
        Some("components/counter.a1b2c3d4.js".to_string())
    );
    assert_eq!(
        manifest.resolve_request_path("/components/counter.a1b2c3d4.js"),
        Some("components/counter.a1b2c3d4.js".to_string())
    );
    assert_eq!(
        manifest.resolve_request_path("/components/counter.css"),
        Some("components/counter.55667788.css".to_string())
    );
    assert_eq!(
        manifest.resolve_request_path("/components/missing.js"),
        Some("components/missing.js".to_string())
    );
    assert_eq!(manifest.resolve_request_path("/components/"), None);
    assert_eq!(manifest.resolve_request_path("/components/../secret"), None);
    assert_eq!(
        manifest.resolve_request_path("/components/..\\secret"),
        None
    );
    assert_eq!(manifest.resolve_request_path("/components/escape.js"), None);
    assert_eq!(
        manifest.resolve_request_path("/components/outside.js"),
        None
    );
}

#[test]
fn resolve_request_path_serves_top_level_salt_bundles_only() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = AssetManifest::load(dir.path()).unwrap();

    assert_eq!(
        manifest.resolve_request_path("/salt-0123456789abcdef.js"),
        Some("salt-0123456789abcdef.js".to_string())
    );
    assert_eq!(
        manifest.resolve_request_path("/salt-abc.js"),
        Some("salt-abc.js".to_string())
    );
    assert_eq!(manifest.resolve_request_path("/salt-.js"), None);
    assert_eq!(manifest.resolve_request_path("/salt-nothex.js"), None);
    assert_eq!(manifest.resolve_request_path("/salt-abc.css"), None);
    assert_eq!(manifest.resolve_request_path("/salt-abc.js/extra"), None);
    assert_eq!(
        manifest.resolve_request_path("/salt-abc.js/../secret"),
        None
    );
    assert_eq!(
        manifest.resolve_request_path("/static/salt-abc.js"),
        Some("static/salt-abc.js".to_string())
    );
}

#[test]
fn resolve_request_path_serves_top_level_motion_bundles_only() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = AssetManifest::load(dir.path()).unwrap();

    assert_eq!(
        manifest.resolve_request_path("/motion-0123456789abcdef.js"),
        Some("motion-0123456789abcdef.js".to_string())
    );
    assert_eq!(
        manifest.resolve_request_path("/motion-abc.js"),
        Some("motion-abc.js".to_string())
    );
    assert_eq!(manifest.resolve_request_path("/motion-.js"), None);
    assert_eq!(manifest.resolve_request_path("/motion-nothex.js"), None);
    assert_eq!(manifest.resolve_request_path("/motion-abc.css"), None);
    assert_eq!(manifest.resolve_request_path("/motion-abc.js/extra"), None);
    assert_eq!(
        manifest.resolve_request_path("/motion-abc.js/../secret"),
        None
    );
    assert_eq!(
        manifest.resolve_request_path("/static/motion-abc.js"),
        Some("static/motion-abc.js".to_string())
    );
}
