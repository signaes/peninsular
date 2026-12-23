//! Query builder for repository searches.
//!
//! `Query` collects filters, ordering, and pagination and is passed to
//! [`Repository::find_all`](super::Repository::find_all) instead of the raw
//! `Option<Pagination>` used in earlier milestones.

use std::fmt;

/// A search query for a repository.
///
/// Construct with [`Query::all`] or [`Query::paginated`], then chain filters
/// and ordering:
///
/// ```ignore
/// let page = repo
///     .find_all(
///         Query::paginated(1, 25)
///             .filter(Filter::eq("status", "published"))
///             .order_by("created_at", Direction::Desc),
///     )
///     .await?;
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    /// WHERE conditions applied to the query.
    pub filters: Vec<Filter>,

    /// ORDER BY clauses applied to the query.
    pub order: Vec<Order>,

    /// Pagination window, if any.
    pub pagination: Option<Pagination>,
}

impl Query {
    /// Return every record with no `LIMIT` clause.
    pub fn all() -> Self {
        Self {
            filters: Vec::new(),
            order: Vec::new(),
            pagination: None,
        }
    }

    /// Return a single page of records.
    pub fn paginated(page: u32, per_page: u32) -> Self {
        Self {
            filters: Vec::new(),
            order: Vec::new(),
            pagination: Some(Pagination { page, per_page }),
        }
    }

    /// Add a filter condition.
    pub fn filter(mut self, filter: Filter) -> Self {
        self.filters.push(filter);
        self
    }

    /// Add an ordering clause.
    pub fn order_by(mut self, column: impl Into<String>, direction: Direction) -> Self {
        self.order.push(Order {
            column: column.into(),
            direction,
        });
        self
    }

    /// Replace the pagination window.
    pub fn paginate(mut self, page: u32, per_page: u32) -> Self {
        self.pagination = Some(Pagination { page, per_page });
        self
    }
}

/// Pagination window for a query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pagination {
    /// Page number, starting at 1.
    pub page: u32,

    /// Number of records per page.
    pub per_page: u32,
}

/// Sort direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Ascending (`ASC`).
    Asc,

    /// Descending (`DESC`).
    Desc,
}

impl Direction {
    pub(crate) fn as_sql(&self) -> &'static str {
        match self {
            Direction::Asc => "ASC",
            Direction::Desc => "DESC",
        }
    }
}

/// A single ORDER BY clause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    /// Column to sort by.
    pub column: String,

    /// Sort direction.
    pub direction: Direction,
}

/// A filter condition on a single column.
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    /// `column = value`
    Eq {
        /// Column name.
        column: String,
        /// Value to compare.
        value: FilterValue,
    },

    /// `column != value`
    NotEq {
        /// Column name.
        column: String,
        /// Value to compare.
        value: FilterValue,
    },

    /// `column < value`
    Lt {
        /// Column name.
        column: String,
        /// Value to compare.
        value: FilterValue,
    },

    /// `column <= value`
    Lte {
        /// Column name.
        column: String,
        /// Value to compare.
        value: FilterValue,
    },

    /// `column > value`
    Gt {
        /// Column name.
        column: String,
        /// Value to compare.
        value: FilterValue,
    },

    /// `column >= value`
    Gte {
        /// Column name.
        column: String,
        /// Value to compare.
        value: FilterValue,
    },

    /// `column LIKE pattern`
    Like {
        /// Column name.
        column: String,
        /// SQL `LIKE` pattern.
        pattern: String,
    },
}

impl Filter {
    /// `column = value`
    pub fn eq(column: impl Into<String>, value: impl Into<FilterValue>) -> Self {
        Self::Eq {
            column: column.into(),
            value: value.into(),
        }
    }

    /// `column != value`
    pub fn not_eq(column: impl Into<String>, value: impl Into<FilterValue>) -> Self {
        Self::NotEq {
            column: column.into(),
            value: value.into(),
        }
    }

    /// `column < value`
    pub fn lt(column: impl Into<String>, value: impl Into<FilterValue>) -> Self {
        Self::Lt {
            column: column.into(),
            value: value.into(),
        }
    }

    /// `column <= value`
    pub fn lte(column: impl Into<String>, value: impl Into<FilterValue>) -> Self {
        Self::Lte {
            column: column.into(),
            value: value.into(),
        }
    }

    /// `column > value`
    pub fn gt(column: impl Into<String>, value: impl Into<FilterValue>) -> Self {
        Self::Gt {
            column: column.into(),
            value: value.into(),
        }
    }

    /// `column >= value`
    pub fn gte(column: impl Into<String>, value: impl Into<FilterValue>) -> Self {
        Self::Gte {
            column: column.into(),
            value: value.into(),
        }
    }

    /// `column LIKE pattern`
    pub fn like(column: impl Into<String>, pattern: impl Into<String>) -> Self {
        Self::Like {
            column: column.into(),
            pattern: pattern.into(),
        }
    }

    pub(crate) fn sql(&self) -> String {
        match self {
            Filter::Eq { column, value } if value.is_null() => {
                format!("\"{}\" IS NULL", escape_identifier(column))
            }
            Filter::Eq { column, .. } => {
                format!("\"{}\" = ?", escape_identifier(column))
            }
            Filter::NotEq { column, value } if value.is_null() => {
                format!("\"{}\" IS NOT NULL", escape_identifier(column))
            }
            Filter::NotEq { column, .. } => {
                format!("\"{}\" != ?", escape_identifier(column))
            }
            Filter::Lt { column, .. } => format!("\"{}\" < ?", escape_identifier(column)),
            Filter::Lte { column, .. } => format!("\"{}\" <= ?", escape_identifier(column)),
            Filter::Gt { column, .. } => format!("\"{}\" > ?", escape_identifier(column)),
            Filter::Gte { column, .. } => format!("\"{}\" >= ?", escape_identifier(column)),
            Filter::Like { column, .. } => {
                format!("\"{}\" LIKE ?", escape_identifier(column))
            }
        }
    }

    pub(crate) fn bind_value(&self) -> Option<FilterValue> {
        match self {
            Filter::Eq { value, .. } | Filter::NotEq { value, .. } => {
                if value.is_null() {
                    None
                } else {
                    Some(value.clone())
                }
            }
            Filter::Lt { value, .. }
            | Filter::Lte { value, .. }
            | Filter::Gt { value, .. }
            | Filter::Gte { value, .. } => Some(value.clone()),
            Filter::Like { pattern, .. } => Some(FilterValue::String(pattern.clone())),
        }
    }
}

/// A value used in a [`Filter`].
#[derive(Debug, Clone, PartialEq)]
pub enum FilterValue {
    /// A text value.
    String(String),

    /// A 64-bit signed integer.
    Integer(i64),

    /// A 64-bit floating point number.
    Float(f64),

    /// A boolean.
    Bool(bool),

    /// SQL `NULL`.
    Null,
}

impl FilterValue {
    fn is_null(&self) -> bool {
        matches!(self, FilterValue::Null)
    }
}

impl From<String> for FilterValue {
    fn from(value: String) -> Self {
        FilterValue::String(value)
    }
}

impl From<&str> for FilterValue {
    fn from(value: &str) -> Self {
        FilterValue::String(value.to_string())
    }
}

impl From<i64> for FilterValue {
    fn from(value: i64) -> Self {
        FilterValue::Integer(value)
    }
}

impl From<i32> for FilterValue {
    fn from(value: i32) -> Self {
        FilterValue::Integer(value as i64)
    }
}

impl From<bool> for FilterValue {
    fn from(value: bool) -> Self {
        FilterValue::Bool(value)
    }
}

impl fmt::Display for FilterValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FilterValue::String(s) => write!(f, "{s}"),
            FilterValue::Integer(i) => write!(f, "{i}"),
            FilterValue::Float(n) => write!(f, "{n}"),
            FilterValue::Bool(b) => write!(f, "{b}"),
            FilterValue::Null => write!(f, "NULL"),
        }
    }
}

fn escape_identifier(name: &str) -> String {
    name.replace('"', "\"\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_builders_chain() {
        let query = Query::paginated(2, 10)
            .filter(Filter::eq("status", "published"))
            .order_by("created_at", Direction::Desc);

        assert_eq!(
            query.pagination,
            Some(Pagination {
                page: 2,
                per_page: 10
            })
        );
        assert_eq!(query.filters.len(), 1);
        assert_eq!(query.order.len(), 1);
        assert_eq!(query.order[0].column, "created_at");
        assert_eq!(query.order[0].direction, Direction::Desc);
    }

    #[test]
    fn filter_sql_escapes_identifiers() {
        let filter = Filter::eq(r#"weird"column"#, "x");
        assert_eq!(filter.sql(), r#""weird""column" = ?"#);
    }

    #[test]
    fn null_filter_emits_is_null() {
        let filter = Filter::eq("deleted_at", FilterValue::Null);
        assert_eq!(filter.sql(), "\"deleted_at\" IS NULL");
        assert!(filter.bind_value().is_none());
    }

    #[test]
    fn query_all_and_paginate_build_expected_state() {
        let all = Query::all();
        assert!(all.filters.is_empty());
        assert!(all.order.is_empty());
        assert!(all.pagination.is_none());

        let query = all
            .filter(Filter::eq("status", "draft"))
            .order_by("name", Direction::Asc)
            .paginate(3, 15);
        assert_eq!(query.filters.len(), 1);
        assert_eq!(query.order.len(), 1);
        assert_eq!(
            query.pagination,
            Some(Pagination {
                page: 3,
                per_page: 15
            })
        );
        assert_eq!(Direction::Asc.as_sql(), "ASC");
        assert_eq!(Direction::Desc.as_sql(), "DESC");
    }

    #[test]
    fn every_filter_constructor_emits_sql_and_bind_value() {
        let cases = [
            (
                Filter::eq("a", "x"),
                "\"a\" = ?",
                Some(FilterValue::String("x".into())),
            ),
            (
                Filter::not_eq("a", "x"),
                "\"a\" != ?",
                Some(FilterValue::String("x".into())),
            ),
            (
                Filter::lt("a", 1i64),
                "\"a\" < ?",
                Some(FilterValue::Integer(1)),
            ),
            (
                Filter::lte("a", 1i64),
                "\"a\" <= ?",
                Some(FilterValue::Integer(1)),
            ),
            (
                Filter::gt("a", 1i64),
                "\"a\" > ?",
                Some(FilterValue::Integer(1)),
            ),
            (
                Filter::gte("a", 1i64),
                "\"a\" >= ?",
                Some(FilterValue::Integer(1)),
            ),
            (
                Filter::like("a", "%x%"),
                "\"a\" LIKE ?",
                Some(FilterValue::String("%x%".into())),
            ),
        ];

        for (filter, expected_sql, expected_value) in cases {
            assert_eq!(filter.sql(), expected_sql);
            assert_eq!(filter.bind_value(), expected_value);
        }

        let not_null = Filter::not_eq("a", FilterValue::Null);
        assert_eq!(not_null.sql(), "\"a\" IS NOT NULL");
        assert!(not_null.bind_value().is_none());
    }

    #[test]
    fn filter_value_conversions_and_display_cover_all_variants() {
        assert_eq!(
            FilterValue::from("text".to_string()),
            FilterValue::String("text".into())
        );
        assert_eq!(
            FilterValue::from("text"),
            FilterValue::String("text".into())
        );
        assert_eq!(FilterValue::from(7i64), FilterValue::Integer(7));
        assert_eq!(FilterValue::from(7i32), FilterValue::Integer(7));
        assert_eq!(FilterValue::from(true), FilterValue::Bool(true));

        let values = [
            (FilterValue::String("x".into()), "x"),
            (FilterValue::Integer(42), "42"),
            (FilterValue::Float(1.5), "1.5"),
            (FilterValue::Bool(false), "false"),
            (FilterValue::Null, "NULL"),
        ];

        for (value, expected) in values {
            assert_eq!(value.to_string(), expected);
        }
    }
}
