use super::*;

#[test]
fn page_url_matches_pretty_and_file_styles() {
    assert_eq!(page_url(Path::new("pages/index.html"), false), "/");
    assert_eq!(page_url(Path::new("pages/about.html"), false), "/about/");
    assert_eq!(
        page_url(Path::new("pages/blog/post.html"), false),
        "/blog/post/"
    );
    assert_eq!(page_url(Path::new("pages/404.html"), false), "/404.html");
    assert_eq!(page_url(Path::new("pages/readme.md"), false), "/readme/");
    assert_eq!(page_url(Path::new("pages/other.txt"), false), "/other.txt/");
    assert_eq!(page_url(Path::new("content/post.md"), false), "/post/");
    assert_eq!(page_url(Path::new("pages/index.html"), true), "/");
    assert_eq!(page_url(Path::new("pages/about.html"), true), "/about.html");
    assert_eq!(page_url(Path::new("pages/readme.md"), true), "/readme.html");
    assert_eq!(page_url(Path::new("pages/404.html"), true), "/404.html");
}
