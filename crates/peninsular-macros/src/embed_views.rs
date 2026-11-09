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
    let path_lit = syn::parse2::<LitStr>(input)?;
    let rel_root = path_lit.value();

    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .map_err(|err| syn::Error::new(Span::call_site(), err.to_string()))?;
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
        } else if path.is_file() {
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

fn ident_for(relative: &str) -> syn::Ident {
    let sanitized: String = relative
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { '_' })
        .collect();
    syn::Ident::new(&format!("__PENINSULAR_VIEW_{sanitized}"), Span::call_site())
}
