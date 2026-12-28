use super::*;

#[test]
fn full_document_detects_doctype_and_html_roots() {
    let doctype = Template::parse("<!DOCTYPE html><p>hi</p>", Path::new("x.html")).unwrap();
    let html = Template::parse("<html><body></body></html>", Path::new("x.html")).unwrap();
    let fragment = Template::parse("<p>hi</p>", Path::new("x.html")).unwrap();

    assert!(is_full_document(&doctype));
    assert!(is_full_document(&html));
    assert!(!is_full_document(&fragment));
}
