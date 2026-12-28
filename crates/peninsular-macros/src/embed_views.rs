//! `embed_views!` proc macro implementation.

use std::path::{Path, PathBuf};

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::quote;
use syn::LitStr;

/// Generate a `view()` function that loads views from disk in development and
/// from embedded source strings in release.
pub fn expand(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    match expand_inner(input.into()) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

fn expand_inner(input: TokenStream2) -> Result<TokenStream2, syn::Error> {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .map_err(|err| syn::Error::new(Span::call_site(), err.to_string()))?;

    expand_with_root(input, &manifest_dir)
}

fn expand_with_root(input: TokenStream2, manifest_dir: &Path) -> Result<TokenStream2, syn::Error> {
    let path_lit = syn::parse2::<LitStr>(input)?;
    let rel_root = path_lit.value();
    let root = manifest_dir.join(&rel_root);

    if !root.exists() {
        return Err(syn::Error::new(
            Span::call_site(),
            format!("view root does not exist: {}", root.display()),
        ));
    }

    let files = collect_files(&root)?;

    let idents = files.iter().map(|(_, ident)| ident).collect::<Vec<_>>();
    let relatives = files
        .iter()
        .map(|(relative, _)| relative)
        .collect::<Vec<_>>();

    let statics = files.iter().map(|(relative, ident)| {
        let absolute = root.join(relative);
        let absolute = absolute.to_string_lossy();
        quote! {
            static #ident: &str = ::std::include_str!(#absolute);
        }
    });

    let tokens = quote! {
        #(#statics)*
        /// Load the Peninsular view engine for this application.
        ///
        /// In development this reads `app/views` from disk so templates can be
        /// edited without recompiling. In release builds the views are embedded
        /// in the binary and unpacked to a temporary directory on first call.
        #[cfg(debug_assertions)]
        pub fn view() -> ::std::result::Result<::peninsular::View, ::peninsular::ViewError> {
            ::peninsular::View::load(::std::path::Path::new(#rel_root))
        }

        /// Load the Peninsular view engine for this application.
        ///
        /// Release builds embed the views in the binary and unpack them to a
        /// temporary directory on first call.
        #[cfg(not(debug_assertions))]
        pub fn view() -> ::std::result::Result<::peninsular::View, ::peninsular::ViewError> {
            use ::std::path::PathBuf;
            use ::std::sync::OnceLock;

            static ROOT: OnceLock<PathBuf> = OnceLock::new();

            let root = ROOT
                .get_or_init(|| {
                    let temp = ::std::env::temp_dir().join(format!(
                        "peninsular_views_{}",
                        env!("CARGO_PKG_NAME")
                    ));

                    #(
                        {
                            let path = temp.join(#relatives);
                            if let Some(parent) = path.parent() {
                                let _ = ::std::fs::create_dir_all(parent);
                            }
                            let _ = ::std::fs::write(&path, #idents);
                        }
                    )*

                    temp
                })
                .clone();

            ::peninsular::View::load(&root)
        }
    };

    Ok(tokens)
}

fn collect_files(root: &Path) -> Result<Vec<(String, syn::Ident)>, syn::Error> {
    let mut files = Vec::new();
    walk(root, root, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

fn walk(root: &Path, dir: &Path, files: &mut Vec<(String, syn::Ident)>) -> Result<(), syn::Error> {
    for entry in std::fs::read_dir(dir)
        .map_err(|err| syn::Error::new(Span::call_site(), format!("{err}")))?
    {
        let entry = entry.map_err(|err| syn::Error::new(Span::call_site(), format!("{err}")))?;
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();

        if name.starts_with('.') {
            continue;
        }

        if path.is_dir() {
            walk(root, &path, files)?;
        } else if path.is_file() && is_utf8_text(&path)? {
            let relative = path
                .strip_prefix(root)
                .map_err(|err| syn::Error::new(Span::call_site(), format!("{err}")))?;
            let relative = relative.to_string_lossy().replace('\\', "/");
            let ident = ident_for(&relative);
            files.push((relative, ident));
        }
    }

    Ok(())
}

/// `include_str!` rejects non-UTF-8 input, and binary assets (fonts, images)
/// belong in `dist`, so only UTF-8 view sources are embedded.
fn is_utf8_text(path: &Path) -> Result<bool, syn::Error> {
    let bytes = std::fs::read(path)
        .map_err(|err| syn::Error::new(Span::call_site(), format!("{}: {err}", path.display())))?;

    Ok(std::str::from_utf8(&bytes).is_ok())
}

fn ident_for(relative: &str) -> syn::Ident {
    let sanitized: String = relative
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { '_' })
        .collect();
    syn::Ident::new(&format!("__PENINSULAR_VIEW_{sanitized}"), Span::call_site())
}

#[cfg(test)]
mod tests {
    use quote::quote;

    use super::*;

    fn temp_views(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "peninsular_embed_views_{label}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("views/pages")).unwrap();
        std::fs::create_dir_all(dir.join("views/.hidden")).unwrap();
        std::fs::create_dir_all(dir.join("views/static/fonts")).unwrap();
        std::fs::write(dir.join("views/pages/index.html"), "<h1>Hi</h1>").unwrap();
        std::fs::write(dir.join("views/pages/about.html"), "<h1>About</h1>").unwrap();
        std::fs::write(dir.join("views/pages/notes.txt"), "plain text").unwrap();
        std::fs::write(dir.join("views/.hidden/file.html"), "hidden").unwrap();
        std::fs::write(
            dir.join("views/static/fonts/Inter.ttf"),
            [0x00, 0x01, 0x00, 0x00, 0xFF, 0xFE, 0xFD],
        )
        .unwrap();
        dir
    }

    #[test]
    fn collects_files_sorted_and_skips_hidden_and_binary_files() {
        let dir = temp_views("collect");
        let files = collect_files(&dir.join("views")).unwrap();
        let relative: Vec<_> = files.iter().map(|(path, _)| path.as_str()).collect();

        assert_eq!(
            relative,
            vec!["pages/about.html", "pages/index.html", "pages/notes.txt"]
        );
        assert_eq!(
            ident_for("pages/index.html").to_string(),
            "__PENINSULAR_VIEW_pages_index_html"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn expands_embedded_views_for_manifest_root() {
        let dir = temp_views("expand");
        let input: TokenStream2 = quote!("views");

        let tokens = expand_with_root(input, &dir).unwrap().to_string();

        assert!(tokens.contains("include_str"));
        assert!(tokens.contains("pub fn view"));
        assert!(tokens.contains("View :: load"));
        assert!(tokens.contains("pages_index_html"));
        assert!(!tokens.contains("Inter"));
        assert!(!tokens.contains("fonts"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reports_missing_view_root_and_non_literal_input() {
        let dir = std::env::temp_dir().join(format!(
            "peninsular_embed_views_missing_{}",
            std::process::id()
        ));
        let missing = expand_with_root(quote!("views"), &dir).unwrap_err();
        assert!(missing.to_string().contains("view root does not exist"));

        let not_literal: TokenStream2 = quote!(42);
        let err = expand_with_root(not_literal, &dir).unwrap_err();
        assert!(!err.to_string().is_empty());
    }
}
