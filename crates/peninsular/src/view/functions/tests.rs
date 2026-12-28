use insular::insular_core::expr::ExprFunctions;

use super::*;

#[test]
fn functions_expose_static_and_ignore_unknown_calls() {
    let manifest = AssetManifest::default();
    let functions = ViewFunctions::new(manifest);

    assert_eq!(
        functions.call("static", &[Value::from("style.css")]),
        Some(Value::from("/static/style.css"))
    );
    assert_eq!(functions.call("static", &[]), None);
    assert_eq!(functions.call("static", &[Value::Int(1)]), None);
    assert_eq!(functions.call("root", &[Value::from("/about")]), None);
}
