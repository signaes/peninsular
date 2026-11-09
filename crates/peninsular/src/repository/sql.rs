//! SQL query builders for SQLite repositories.

use crate::model::Model;

pub fn select_sql<T: Model>() -> String {
    format!(
        "SELECT {} FROM {} WHERE {} = ?1",
        T::COLUMNS.join(", "),
        T::TABLE_NAME,
        T::PRIMARY_KEY
    )
}

pub fn select_all_sql<T: Model>() -> String {
    format!("SELECT {} FROM {}", T::COLUMNS.join(", "), T::TABLE_NAME)
}

pub fn select_all_paginated_sql<T: Model>() -> String {
    format!(
        "SELECT {} FROM {} LIMIT ?1 OFFSET ?2",
        T::COLUMNS.join(", "),
        T::TABLE_NAME
    )
}

pub fn insert_sql<T: Model>() -> String {
    let columns = T::NON_PK_COLUMNS.join(", ");
    let placeholders = (1..=T::NON_PK_COLUMNS.len())
        .map(|n| format!("?{n}"))
        .collect::<Vec<_>>()
        .join(", ");

    format!(
        "INSERT INTO {} ({columns}) VALUES ({placeholders})",
        T::TABLE_NAME
    )
}

pub fn update_sql<T: Model>() -> String {
    let assignments = T::NON_PK_COLUMNS
        .iter()
        .enumerate()
        .map(|(index, column)| format!("{column} = ?{}", index + 1))
        .collect::<Vec<_>>()
        .join(", ");

    format!(
        "UPDATE {} SET {assignments} WHERE {} = ?{}",
        T::TABLE_NAME,
        T::PRIMARY_KEY,
        T::NON_PK_COLUMNS.len() + 1
    )
}

pub fn delete_sql<T: Model>() -> String {
    format!(
        "DELETE FROM {} WHERE {} = ?1",
        T::TABLE_NAME,
        T::PRIMARY_KEY
    )
}

pub fn count_sql<T: Model>() -> String {
    format!("SELECT COUNT(*) FROM {}", T::TABLE_NAME)
}
