//! Post model.

/// A blog post.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow, peninsular::CrudModel)]
#[table = "posts"]
pub struct Post {
    /// Unique identifier.
    #[primary_key]
    pub id: i64,

    /// Post title.
    pub title: String,

    /// Post body.
    pub body: String,
}
