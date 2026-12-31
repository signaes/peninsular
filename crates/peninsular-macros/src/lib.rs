//! Proc macros for the `peninsular` web framework.

#![forbid(unsafe_code)]
// Unit tests assert outcomes with unwrap; production code must handle errors.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

mod embed_views;
mod job;

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

/// Embed application views so release binaries do not need `app/views` on disk.
///
/// In development this macro loads views from the given directory at runtime.
/// In release it embeds every UTF-8 file in that directory (skipping binary
/// assets such as fonts and images) and writes them to a temporary directory on
/// first use, then loads the view engine from there.
///
/// ```ignore
/// peninsular::embed_views!("app/views");
///
/// let view = view()?;
/// ```
#[proc_macro]
pub fn embed_views(input: TokenStream) -> TokenStream {
    embed_views::expand(input)
}

/// Derive macro implementing the `peninsular::Job` trait for a background job.
///
/// The struct must implement `serde::Serialize` and `serde::Deserialize`. The
/// job type name defaults to the struct name; use `#[job(name = "...")]` to
/// override it. `#[job(queue = "...")]` and `#[job(max_attempts = N)]` are
/// also supported.
///
/// ```ignore
/// #[derive(Debug, Clone, serde::Serialize, serde::Deserialize, peninsular::Job)]
/// #[job(queue = "default", max_attempts = 5)]
/// struct SendEmail { to: String }
/// ```
#[proc_macro_derive(Job, attributes(job))]
pub fn derive_job(input: TokenStream) -> TokenStream {
    job::expand(input)
}

/// Derive macro generating model metadata and SQLx bindings for a Peninsular
/// model.
#[proc_macro_derive(CrudModel, attributes(table, primary_key))]
pub fn derive_crud_model(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);

    match derive_crud_model_inner(input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

fn derive_crud_model_inner(input: syn::DeriveInput) -> Result<TokenStream2, syn::Error> {
    let struct_name = &input.ident;

    let syn::Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            input,
            "CrudModel can only be derived for structs",
        ));
    };

    let table_name = parse_table_attr(&input.attrs)?;
    let fields = parse_fields(data)?;
    let primary_key = parse_primary_key(&fields)?;
    let non_primary_fields: Vec<_> = fields
        .iter()
        .filter(|field| field.ident != primary_key.ident)
        .collect();

    let column_idents: Vec<_> = fields.iter().map(|field| &field.ident).collect();
    let non_pk_column_idents: Vec<_> = non_primary_fields
        .iter()
        .map(|field| &field.ident)
        .collect();

    let pk_ident = &primary_key.ident;
    let pk_type = &primary_key.ty;

    let bind_non_pk_for_insert = non_pk_column_idents.iter().map(|ident| {
        quote! { query = query.bind(&self.#ident); }
    });

    let bind_non_pk_for_update = non_pk_column_idents.iter().map(|ident| {
        quote! { query = query.bind(&self.#ident); }
    });

    let expanded = quote! {
        #[automatically_derived]
        impl peninsular::Model for #struct_name {
            const TABLE_NAME: &'static str = #table_name;
            const PRIMARY_KEY: &'static str = stringify!(#pk_ident);
            const COLUMNS: &'static [&'static str] = &[#(stringify!(#column_idents)),*];
            const NON_PK_COLUMNS: &'static [&'static str] = &[#(stringify!(#non_pk_column_idents)),*];
            type Id = #pk_type;

            fn id(&self) -> Self::Id {
                self.#pk_ident.clone()
            }

            fn set_id(&mut self, id: Self::Id) {
                self.#pk_ident = id;
            }
        }

        #[automatically_derived]
        impl peninsular::SqlxModel for #struct_name {
            fn bind_for_insert<'q, 's: 'q>(
                &'s self,
                mut query: sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments<'q>>,
            ) -> sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments<'q>> {
                #(#bind_non_pk_for_insert)*
                query
            }

            fn bind_for_update<'q, 's: 'q>(
                &'s self,
                mut query: sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments<'q>>,
            ) -> sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments<'q>> {
                #(#bind_non_pk_for_update)*
                query
            }

            fn set_generated_id(&mut self, id: Self::Id) {
                peninsular::Model::set_id(self, id);
            }
        }
    };

    Ok(expanded)
}

struct ParsedField {
    ident: syn::Ident,
    ty: syn::Type,
    is_primary_key: bool,
}

fn parse_table_attr(attrs: &[syn::Attribute]) -> Result<String, syn::Error> {
    for attr in attrs {
        if !attr.path().is_ident("table") {
            continue;
        }

        let syn::Meta::NameValue(meta) = &attr.meta else {
            return Err(syn::Error::new_spanned(
                attr,
                "#[table] must be in the form #[table = \"...\"]",
            ));
        };

        let syn::Expr::Lit(expr_lit) = &meta.value else {
            return Err(syn::Error::new_spanned(
                &meta.value,
                "#[table] value must be a string literal",
            ));
        };

        let syn::Lit::Str(lit_str) = &expr_lit.lit else {
            return Err(syn::Error::new_spanned(
                &expr_lit.lit,
                "#[table] value must be a string literal",
            ));
        };

        return Ok(lit_str.value());
    }

    Err(syn::Error::new(
        proc_macro2::Span::call_site(),
        "CrudModel requires a #[table = \"...\"] attribute on the struct",
    ))
}

fn parse_fields(data: &syn::DataStruct) -> Result<Vec<ParsedField>, syn::Error> {
    let mut fields = Vec::new();

    for field in data.fields.iter() {
        let Some(ident) = field.ident.clone() else {
            return Err(syn::Error::new_spanned(
                field,
                "CrudModel does not support tuple structs",
            ));
        };

        let is_primary_key = field
            .attrs
            .iter()
            .any(|attr| attr.path().is_ident("primary_key"));

        fields.push(ParsedField {
            ident,
            ty: field.ty.clone(),
            is_primary_key,
        });
    }

    Ok(fields)
}

fn parse_primary_key(fields: &[ParsedField]) -> Result<&ParsedField, syn::Error> {
    let primary_keys: Vec<_> = fields.iter().filter(|field| field.is_primary_key).collect();

    if primary_keys.len() != 1 {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "CrudModel requires exactly one #[primary_key] field",
        ));
    }

    Ok(primary_keys[0])
}

#[cfg(test)]
mod tests {
    use syn::parse_quote;

    use super::*;

    #[test]
    fn derives_model_and_sqlx_bindings() {
        let input: syn::DeriveInput = parse_quote! {
            #[table = "posts"]
            struct Post {
                #[primary_key]
                id: i64,
                title: String,
            }
        };

        let tokens = derive_crud_model_inner(input).unwrap().to_string();

        assert!(tokens.contains(r#"const TABLE_NAME : & 'static str = "posts""#));
        assert!(tokens.contains("const PRIMARY_KEY : & 'static str = stringify ! (id)"));
        assert!(tokens.contains("impl peninsular :: SqlxModel for Post"));
        assert!(tokens.contains("query = query . bind (& self . title)"));
        assert!(tokens.contains("fn set_generated_id (& mut self , id : Self :: Id)"));
    }

    #[test]
    fn rejects_non_structs() {
        let input: syn::DeriveInput = parse_quote! {
            enum Choice {
                One,
            }
        };

        let err = derive_crud_model_inner(input).unwrap_err();
        assert!(err.to_string().contains("only be derived for structs"));
    }

    #[test]
    fn rejects_missing_and_malformed_table_attribute() {
        let missing: syn::DeriveInput = parse_quote! {
            struct Post {
                #[primary_key]
                id: i64,
            }
        };
        assert!(
            derive_crud_model_inner(missing)
                .unwrap_err()
                .to_string()
                .contains("requires a #[table")
        );

        let path_only: syn::DeriveInput = parse_quote! {
            #[table]
            struct Post {
                #[primary_key]
                id: i64,
            }
        };
        assert!(
            derive_crud_model_inner(path_only)
                .unwrap_err()
                .to_string()
                .contains("must be in the form")
        );

        let non_literal: syn::DeriveInput = parse_quote! {
            #[table = 42]
            struct Post {
                #[primary_key]
                id: i64,
            }
        };
        assert!(
            derive_crud_model_inner(non_literal)
                .unwrap_err()
                .to_string()
                .contains("must be a string literal")
        );

        let non_string_literal: syn::DeriveInput = parse_quote! {
            #[table = 42u8]
            struct Post {
                #[primary_key]
                id: i64,
            }
        };
        assert!(
            derive_crud_model_inner(non_string_literal)
                .unwrap_err()
                .to_string()
                .contains("must be a string literal")
        );
    }

    #[test]
    fn rejects_tuple_structs_and_invalid_primary_keys() {
        let tuple: syn::DeriveInput = parse_quote! {
            #[table = "posts"]
            struct Post(i64, String);
        };
        assert!(
            derive_crud_model_inner(tuple)
                .unwrap_err()
                .to_string()
                .contains("does not support tuple structs")
        );

        let no_key: syn::DeriveInput = parse_quote! {
            #[table = "posts"]
            struct Post {
                id: i64,
            }
        };
        assert!(
            derive_crud_model_inner(no_key)
                .unwrap_err()
                .to_string()
                .contains("exactly one #[primary_key]")
        );

        let two_keys: syn::DeriveInput = parse_quote! {
            #[table = "posts"]
            struct Post {
                #[primary_key]
                id: i64,
                #[primary_key]
                other: i64,
            }
        };
        assert!(
            derive_crud_model_inner(two_keys)
                .unwrap_err()
                .to_string()
                .contains("exactly one #[primary_key]")
        );
    }
}
