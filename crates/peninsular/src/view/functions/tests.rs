use std::sync::Arc;

use insular::insular_core::expr::ExprFunctions;

use super::*;

#[test]
fn functions_expose_static_and_ignore_unknown_calls() {
    let manifest = Arc::new(AssetManifest::default());
    let functions = ViewFunctions::with_csrf_token(manifest, None);

    assert_eq!(
        functions.call("static", &[Value::from("style.css")]),
        Some(Value::from("/static/style.css"))
    );
    assert_eq!(functions.call("static", &[]), None);
    assert_eq!(functions.call("static", &[Value::Int(1)]), None);
    assert_eq!(functions.call("root", &[Value::from("/about")]), None);
}

#[test]
fn functions_expose_csrf_token_from_request_context() {
    let manifest = Arc::new(AssetManifest::default());

    let with_token = ViewFunctions::with_csrf_token(manifest.clone(), Some("abc".to_string()));
    assert_eq!(with_token.call("csrf_token", &[]), Some(Value::from("abc")));
    assert_eq!(with_token.call("csrf_token", &[Value::from("extra")]), None);

    let without_token = ViewFunctions::with_csrf_token(manifest.clone(), None);
    assert_eq!(without_token.call("csrf_token", &[]), Some(Value::Null));

    let empty_token = ViewFunctions::with_csrf_token(manifest, Some(String::new()));
    assert_eq!(empty_token.call("csrf_token", &[]), Some(Value::Null));
}
