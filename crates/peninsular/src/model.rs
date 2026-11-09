//! Model trait and metadata helpers.

/// A Peninsular model backed by a database table.
///
/// The `#[derive(CrudModel)]` macro from `peninsular-macros` generates this
/// trait for structs annotated with `#[table = "..."]` and a
/// `#[primary_key]` field.
pub trait Model: Sized + Send + Sync {
    /// The name of the database table.
    const TABLE_NAME: &'static str;

    /// The primary key column name.
    const PRIMARY_KEY: &'static str;

    /// All column names, in declaration order.
    const COLUMNS: &'static [&'static str];

    /// Non-primary-key column names, in declaration order.
    const NON_PK_COLUMNS: &'static [&'static str];

    /// Primary key type.
    type Id: Send + Sync + Clone;

    /// Return the model's primary key.
    fn id(&self) -> Self::Id;

    /// Set the model's primary key, used after insertion.
    fn set_id(&mut self, id: Self::Id);
}

/// Errors specific to model operations.
#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    /// The requested record was not found.
    #[error("record not found")]
    NotFound,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow, peninsular_macros::CrudModel)]
    #[table = "users"]
    struct User {
        #[primary_key]
        id: i64,
        name: String,
        email: String,
    }

    #[test]
    fn crud_model_generates_metadata() {
        assert_eq!(User::TABLE_NAME, "users");
        assert_eq!(User::PRIMARY_KEY, "id");
        assert_eq!(User::COLUMNS, &["id", "name", "email"]);
        assert_eq!(User::NON_PK_COLUMNS, &["name", "email"]);
    }

    #[test]
    fn crud_model_generates_id_accessor_and_mutator() {
        let mut user = User {
            id: 1,
            name: "Ada".to_string(),
            email: "ada@example.com".to_string(),
        };

        assert_eq!(user.id(), 1);
        user.set_id(42);
        assert_eq!(user.id(), 42);
    }
}
