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
    let attrs = parse_job_attrs(&input)?;
    let name = attrs.name.unwrap_or_else(|| struct_name.to_string());
    let queue = attrs.queue.unwrap_or_else(|| "default".to_string());
    let max_attempts = attrs.max_attempts.unwrap_or(5);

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

#[derive(Default)]
struct JobAttrs {
    name: Option<String>,
    queue: Option<String>,
    max_attempts: Option<u32>,
}

fn parse_job_attrs(input: &DeriveInput) -> Result<JobAttrs, syn::Error> {
    let mut attrs = JobAttrs::default();

    for attr in &input.attrs {
        if !attr.path().is_ident("job") {
            continue;
        }

        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("name") {
                let value: LitStr = meta.value()?.parse()?;
                set_once(&mut attrs.name, value.value(), &meta, "name")?;
                return Ok(());
            }

            if meta.path.is_ident("queue") {
                let value: LitStr = meta.value()?.parse()?;
                set_once(&mut attrs.queue, value.value(), &meta, "queue")?;
                return Ok(());
            }

            if meta.path.is_ident("max_attempts") {
                let value: LitInt = meta.value()?.parse()?;
                let parsed = value.base10_parse::<u32>()?;
                set_once(&mut attrs.max_attempts, parsed, &meta, "max_attempts")?;
                return Ok(());
            }

            Err(meta.error("unknown job attribute; expected `name`, `queue`, or `max_attempts`"))
        })?;
    }

    Ok(attrs)
}

fn set_once<T>(
    slot: &mut Option<T>,
    value: T,
    meta: &syn::meta::ParseNestedMeta,
    key: &str,
) -> Result<(), syn::Error> {
    if slot.is_some() {
        return Err(meta.error(format!("duplicate job attribute `{key}`")));
    }

    *slot = Some(value);
    Ok(())
}

#[cfg(test)]
mod tests {
    use syn::parse_quote;

    use super::*;

    #[test]
    fn defaults_to_struct_name_queue_and_attempts() {
        let input: DeriveInput = parse_quote! {
            struct SendEmail {
                to: String,
            }
        };

        let tokens = expand_inner(input).unwrap().to_string();

        assert!(tokens.contains(r#"const NAME : & 'static str = "SendEmail""#));
        assert!(tokens.contains(r#"const QUEUE : & 'static str = "default""#));
        assert!(tokens.contains("const MAX_ATTEMPTS : u32 = 5u32"));
    }

    #[test]
    fn overrides_name_queue_and_attempts() {
        let input: DeriveInput = parse_quote! {
            #[job(name = "SendEmailV2", queue = "mail", max_attempts = 7)]
            struct SendEmail {
                to: String,
            }
        };

        let tokens = expand_inner(input).unwrap().to_string();

        assert!(tokens.contains(r#"const NAME : & 'static str = "SendEmailV2""#));
        assert!(tokens.contains(r#"const QUEUE : & 'static str = "mail""#));
        assert!(tokens.contains("const MAX_ATTEMPTS : u32 = 7u32"));
    }

    #[test]
    fn unknown_job_attribute_is_an_error() {
        let input: DeriveInput = parse_quote! {
            #[job(priority = 1)]
            struct SendEmail;
        };

        let err = expand_inner(input).unwrap_err();

        assert!(err.to_string().contains("unknown job attribute"));
    }

    #[test]
    fn invalid_queue_value_is_an_error() {
        let input: DeriveInput = parse_quote! {
            #[job(queue = 123)]
            struct SendEmail;
        };

        assert!(expand_inner(input).is_err());
    }

    #[test]
    fn invalid_max_attempts_value_is_an_error() {
        let input: DeriveInput = parse_quote! {
            #[job(max_attempts = "five")]
            struct SendEmail;
        };

        assert!(expand_inner(input).is_err());
    }

    #[test]
    fn duplicate_job_attribute_is_an_error() {
        let input: DeriveInput = parse_quote! {
            #[job(queue = "default", queue = "mail")]
            struct SendEmail;
        };

        let err = expand_inner(input).unwrap_err();

        assert!(err.to_string().contains("duplicate job attribute `queue`"));
    }
}
