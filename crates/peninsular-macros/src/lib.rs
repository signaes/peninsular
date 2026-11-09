//! Proc macros for the `peninsular` web framework.

use proc_macro::TokenStream;
use quote::quote;

/// Derive macro generating CRUD helpers for a Peninsular model.
#[proc_macro_derive(CrudModel, attributes(table, primary_key))]
pub fn derive_crud_model(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);

    match derive_crud_model_inner(input) {
        Ok(tokens) => tokens,
        Err(err) => err.to_compile_error().into(),
    }
}

fn derive_crud_model_inner(input: syn::DeriveInput) -> Result<TokenStream, syn::Error> {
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

    let column_strings: Vec<_> = fields.iter().map(|field| field.ident.to_string()).collect();
    let non_pk_column_names: Vec<_> = non_primary_fields
        .iter()
        .map(|field| &field.ident)
        .collect();
    let non_pk_column_strings: Vec<_> = non_primary_fields
        .iter()
        .map(|field| field.ident.to_string())
        .collect();

    let pk_ident = &primary_key.ident;
    let pk_type = &primary_key.ty;

    let column_list = column_strings.join(", ");
    let non_pk_column_list = non_pk_column_strings.join(", ");
    let placeholders = (1..=non_primary_fields.len())
        .map(|n| format!("?{n}"))
        .collect::<Vec<_>>()
        .join(", ");
    let update_assignments = non_primary_fields
        .iter()
        .enumerate()
        .map(|(index, field)| format!("{} = ?{}", field.ident, index + 1))
        .collect::<Vec<_>>()
        .join(", ");

    let select_sql = format!("SELECT {column_list} FROM {table_name} WHERE {pk_ident} = ?1");
    let select_all_sql = format!("SELECT {column_list} FROM {table_name}");
    let insert_sql =
        format!("INSERT INTO {table_name} ({non_pk_column_list}) VALUES ({placeholders})");
    let update_sql = format!(
        "UPDATE {table_name} SET {update_assignments} WHERE {pk_ident} = ?{}",
        non_primary_fields.len() + 1
    );
    let delete_sql = format!("DELETE FROM {table_name} WHERE {pk_ident} = ?1");

    let bind_non_pk_for_insert = non_pk_column_names.iter().map(|ident| {
        quote! { query = query.bind(&self.#ident); }
    });

    let bind_non_pk_for_update = non_pk_column_names.iter().map(|ident| {
        quote! { query = query.bind(&self.#ident); }
    });

    let expanded = quote! {
        #[automatically_derived]
        impl peninsular::Model for #struct_name {
            const TABLE_NAME: &'static str = #table_name;
            const PRIMARY_KEY: &'static str = stringify!(#pk_ident);
            type Id = #pk_type;

            fn id(&self) -> Self::Id {
                self.#pk_ident
            }

            fn set_id(&mut self, id: Self::Id) {
                self.#pk_ident = id;
            }

            async fn find_by_id(
                db: &peninsular::Database,
                id: Self::Id,
            ) -> Result<Option<Self>, peninsular::DbError> {
                match db {
                    peninsular::Database::Sqlite(pool) => {
                        let row = sqlx::query_as::<_, Self>(#select_sql)
                            .bind(id)
                            .fetch_optional(pool)
                            .await?;
                        Ok(row)
                    }
                    _ => Err(peninsular::DbError::UnsupportedOperation),
                }
            }

            async fn find_all(db: &peninsular::Database) -> Result<Vec<Self>, peninsular::DbError> {
                match db {
                    peninsular::Database::Sqlite(pool) => {
                        let rows = sqlx::query_as::<_, Self>(#select_all_sql)
                            .fetch_all(pool)
                            .await?;
                        Ok(rows)
                    }
                    _ => Err(peninsular::DbError::UnsupportedOperation),
                }
            }

            async fn insert(&mut self, db: &peninsular::Database) -> Result<(), peninsular::DbError> {
                match db {
                    peninsular::Database::Sqlite(pool) => {
                        let mut query = sqlx::query(#insert_sql);
                        #(#bind_non_pk_for_insert)*
                        let result = query.execute(pool).await?;
                        let id = result.last_insert_rowid();
                        self.set_id(id as Self::Id);
                        Ok(())
                    }
                    _ => Err(peninsular::DbError::UnsupportedOperation),
                }
            }

            async fn update(&self, db: &peninsular::Database) -> Result<(), peninsular::DbError> {
                match db {
                    peninsular::Database::Sqlite(pool) => {
                        let mut query = sqlx::query(#update_sql);
                        #(#bind_non_pk_for_update)*
                        query = query.bind(self.id());
                        query.execute(pool).await?;
                        Ok(())
                    }
                    _ => Err(peninsular::DbError::UnsupportedOperation),
                }
            }

            async fn delete(&self, db: &peninsular::Database) -> Result<(), peninsular::DbError> {
                match db {
                    peninsular::Database::Sqlite(pool) => {
                        sqlx::query(#delete_sql)
                            .bind(self.id())
                            .execute(pool)
                            .await?;
                        Ok(())
                    }
                    _ => Err(peninsular::DbError::UnsupportedOperation),
                }
            }
        }
    };

    Ok(expanded.into())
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
