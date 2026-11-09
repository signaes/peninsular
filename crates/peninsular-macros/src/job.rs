//! `#[derive(Job)]` proc macro implementation.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{DeriveInput, LitInt, LitStr};

/// Expand `#[derive(Job)]` into a `peninsular::Job` implementation.
pub fn expand(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = syn::parse_macro_input!(input as DeriveInput);

    match expand_inner(input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

fn expand_inner(input: DeriveInput) -> Result<TokenStream2, syn::Error> {
    let struct_name = &input.ident;
    let name = job_name(&input)?;
    let queue = job_queue(&input).unwrap_or_else(|| "default".to_string());
    let max_attempts = job_max_attempts(&input).unwrap_or(5);

    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    let expanded = quote! {
        #[automatically_derived]
        impl #impl_generics ::peninsular::Job for #struct_name #ty_generics #where_clause {
            const NAME: &'static str = #name;
            const QUEUE: &'static str = #queue;
            const MAX_ATTEMPTS: u32 = #max_attempts;
        }
    };

    Ok(expanded)
}

fn job_name(input: &DeriveInput) -> Result<String, syn::Error> {
    for attr in &input.attrs {
        if !attr.path().is_ident("job") {
            continue;
        }

        let mut name = None;
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("name") {
                let value = meta.value()?;
                let lit: LitStr = value.parse()?;
                name = Some(lit.value());
                Ok(())
            } else {
                consume_unknown_meta(&meta)?;
                Ok(())
            }
        })?;

        if let Some(name) = name {
            return Ok(name);
        }
    }

    Ok(input.ident.to_string())
}

fn job_queue(input: &DeriveInput) -> Option<String> {
    for attr in &input.attrs {
        if !attr.path().is_ident("job") {
            continue;
        }

        let mut queue = None;
        let _ = attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("queue")
                && let Ok(value) = meta.value()
                && let Ok(lit) = value.parse::<LitStr>()
            {
                queue = Some(lit.value());
            } else {
                let _ = consume_unknown_meta(&meta);
            }
            Ok(())
        });

        if queue.is_some() {
            return queue;
        }
    }

    None
}

fn job_max_attempts(input: &DeriveInput) -> Option<u32> {
    for attr in &input.attrs {
        if !attr.path().is_ident("job") {
            continue;
        }

        let mut max_attempts = None;
        let _ = attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("max_attempts")
                && let Ok(value) = meta.value()
                && let Ok(lit) = value.parse::<LitInt>()
                && let Ok(value) = lit.base10_parse::<u32>()
            {
                max_attempts = Some(value);
            } else {
                let _ = consume_unknown_meta(&meta);
            }
            Ok(())
        });

        if max_attempts.is_some() {
            return max_attempts;
        }
    }

    None
}

/// Consume a name-value or path-only meta item so `parse_nested_meta` can
/// continue parsing the attribute.
fn consume_unknown_meta(meta: &syn::meta::ParseNestedMeta) -> syn::Result<()> {
    if let Ok(value) = meta.value() {
        let _ = value.parse::<syn::Expr>()?;
    }
    Ok(())
}
