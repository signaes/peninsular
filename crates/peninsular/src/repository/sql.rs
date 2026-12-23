//! SQL query builders for SQLite repositories.

use sqlx::Arguments;

use crate::model::Model;
use crate::repository::query::{FilterValue, Query};

pub fn select_sql<T: Model>() -> String {
    format!(
        "SELECT {} FROM {} WHERE {} = ?1",
        T::COLUMNS.join(", "),
        T::TABLE_NAME,
        T::PRIMARY_KEY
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

/// Build a `SELECT COUNT(*)` statement and the bound arguments for a [`Query`].
pub fn count_sql_with_query<T: Model>(
    query: &Query,
) -> (String, sqlx::sqlite::SqliteArguments<'static>) {
    let mut sql = format!("SELECT COUNT(*) FROM {}", T::TABLE_NAME);
    let mut args = sqlx::sqlite::SqliteArguments::default();

    if !query.filters.is_empty() {
        let conditions: Vec<String> = query.filters.iter().map(|f| f.sql()).collect();
        sql.push_str(" WHERE ");
        sql.push_str(&conditions.join(" AND "));

        for filter in &query.filters {
            if let Some(value) = filter.bind_value() {
                bind_value(value, &mut args);
            }
        }
    }

    (sql, args)
}

/// Build a `SELECT` statement and the bound arguments for a [`Query`].
pub fn build_select_sql<T: Model>(
    query: &Query,
) -> (String, sqlx::sqlite::SqliteArguments<'static>) {
    let mut sql = format!("SELECT {} FROM {}", T::COLUMNS.join(", "), T::TABLE_NAME);
    let mut args = sqlx::sqlite::SqliteArguments::default();

    if !query.filters.is_empty() {
        let conditions: Vec<String> = query.filters.iter().map(|f| f.sql()).collect();
        sql.push_str(" WHERE ");
        sql.push_str(&conditions.join(" AND "));

        for filter in &query.filters {
            if let Some(value) = filter.bind_value() {
                bind_value(value, &mut args);
            }
        }
    }

    if !query.order.is_empty() {
        let clauses: Vec<String> = query
            .order
            .iter()
            .map(|o| {
                format!(
                    "\"{}\" {}",
                    escape_identifier(&o.column),
                    o.direction.as_sql()
                )
            })
            .collect();
        sql.push_str(" ORDER BY ");
        sql.push_str(&clauses.join(", "));
    }

    if let Some(pagination) = query.pagination {
        sql.push_str(" LIMIT ? OFFSET ?");
        let offset = (pagination.page.saturating_sub(1)) * pagination.per_page;
        args.add(pagination.per_page as i64)
            .expect("i64 is encodable for SQLite");
        args.add(offset as i64)
            .expect("i64 is encodable for SQLite");
    }

    (sql, args)
}

fn bind_value(value: FilterValue, args: &mut sqlx::sqlite::SqliteArguments<'_>) {
    match value {
        FilterValue::String(s) => args.add(s).expect("string is encodable for SQLite"),
        FilterValue::Integer(i) => args.add(i).expect("i64 is encodable for SQLite"),
        FilterValue::Float(f) => args.add(f).expect("f64 is encodable for SQLite"),
        FilterValue::Bool(b) => args.add(b).expect("bool is encodable for SQLite"),
        FilterValue::Null => args
            .add::<Option<String>>(None)
            .expect("null is encodable for SQLite"),
    };
}

fn escape_identifier(name: &str) -> String {
    name.replace('"', "\"\"")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository::{Direction, Filter, FilterValue};
    use peninsular_macros::CrudModel;

    #[derive(Debug, Clone, PartialEq, sqlx::FromRow, CrudModel)]
    #[table = "items"]
    struct Item {
        #[primary_key]
        id: i64,
        name: String,
        score: f64,
        active: bool,
    }

    #[test]
    fn statement_builders_cover_all_query_shapes() {
        assert_eq!(
            select_sql::<Item>(),
            "SELECT id, name, score, active FROM items WHERE id = ?1"
        );
        assert_eq!(
            insert_sql::<Item>(),
            "INSERT INTO items (name, score, active) VALUES (?1, ?2, ?3)"
        );
        assert_eq!(
            update_sql::<Item>(),
            "UPDATE items SET name = ?1, score = ?2, active = ?3 WHERE id = ?4"
        );
        assert_eq!(delete_sql::<Item>(), "DELETE FROM items WHERE id = ?1");
        assert_eq!(count_sql::<Item>(), "SELECT COUNT(*) FROM items");

        let query = Query::all()
            .filter(Filter::eq("name", "Ada"))
            .filter(Filter::eq("deleted_at", FilterValue::Null))
            .filter(Filter::gt("score", FilterValue::Float(1.5)))
            .filter(Filter::eq("active", true))
            .order_by("name", Direction::Desc)
            .paginate(2, 5);

        let (sql, args) = build_select_sql::<Item>(&query);
        assert_eq!(
            sql,
            "SELECT id, name, score, active FROM items WHERE \"name\" = ? AND \"deleted_at\" IS NULL AND \"score\" > ? AND \"active\" = ? ORDER BY \"name\" DESC LIMIT ? OFFSET ?"
        );
        assert_eq!(args.len(), 5);

        let (count_sql, count_args) = count_sql_with_query::<Item>(&query);
        assert_eq!(
            count_sql,
            "SELECT COUNT(*) FROM items WHERE \"name\" = ? AND \"deleted_at\" IS NULL AND \"score\" > ? AND \"active\" = ?"
        );
        assert_eq!(count_args.len(), 3);
    }

    #[test]
    fn bind_value_covers_integer_and_null_arguments() {
        let query = Query::all()
            .filter(Filter::gte("id", 1i64))
            .filter(Filter::lt("name", FilterValue::Null));

        let (sql, args) = build_select_sql::<Item>(&query);

        assert_eq!(
            sql,
            "SELECT id, name, score, active FROM items WHERE \"id\" >= ? AND \"name\" < ?"
        );
        assert_eq!(args.len(), 2);
    }

    #[test]
    fn page_zero_uses_offset_zero_and_escaped_identifiers() {
        let query = Query::paginated(0, 10).order_by(r#"weird"name"#, Direction::Asc);
        let (sql, args) = build_select_sql::<Item>(&query);

        assert!(sql.contains(r#"ORDER BY "weird""name" ASC"#));
        assert!(sql.ends_with("LIMIT ? OFFSET ?"));
        assert_eq!(args.len(), 2);
    }
}
