use super::*;

#[test]
fn inject_salt_script_reports_error_when_dist_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("views");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("layouts")).unwrap();
    std::fs::write(root.join("insular.json"), r#"{"layout": "application"}"#).unwrap();
    std::fs::write(
        root.join("layouts/application.html"),
        "<html><body><slot></slot></body></html>",
    )
    .unwrap();
    std::fs::write(
        root.join("pages/salt.html"),
        r#"<button @click="toggle('.menu', 'open')">Toggle</button>"#,
    )
    .unwrap();
    std::fs::write(root.join("dist"), "not a directory").unwrap();

    let view = View::load(&root).unwrap();
    let err = view.render_page("salt", serde_json::json!({})).unwrap_err();

    assert!(matches!(err, ViewError::AssetWrite { .. }));
    assert!(err.to_string().contains("asset write error"));
}
