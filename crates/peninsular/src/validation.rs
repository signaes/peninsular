//! Validation helpers for forms and model input.
//!
//! Use a [`Validation`] bag to collect errors per field and convert it to an
//! [`Error::Validation`](crate::Error::Validation) when invalid.
//!
//! ```ignore
//! let mut validation = Validation::new();
//! validation.required("title", &post.title);
//! validation.email("email", &user.email);
//! validation.min_length("password", &user.password, 8);
//!
//! if let Err(err) = validation.into_result() {
//!     return Err(err);
//! }
//! ```

use std::collections::BTreeMap;

/// A single field-level validation error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    /// Field name.
    pub field: String,

    /// Human-readable error message.
    pub message: String,
}

/// A collection of validation errors.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Validation {
    errors: BTreeMap<String, Vec<String>>,
}

impl Validation {
    /// Create an empty validation bag.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add an error for a field.
    pub fn add_error(&mut self, field: impl Into<String>, message: impl Into<String>) {
        self.errors
            .entry(field.into())
            .or_default()
            .push(message.into());
    }

    /// Return true if no errors have been collected.
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }

    /// Return all collected errors as a flat list.
    pub fn errors(&self) -> Vec<ValidationError> {
        self.errors
            .iter()
            .flat_map(|(field, messages)| {
                messages.iter().map(|message| ValidationError {
                    field: field.clone(),
                    message: message.clone(),
                })
            })
            .collect()
    }

    /// Return the errors grouped by field.
    pub fn errors_by_field(&self) -> &BTreeMap<String, Vec<String>> {
        &self.errors
    }

    /// Return Ok(()) if valid, otherwise Err(Error::Validation).
    pub fn into_result(self) -> Result<(), crate::Error> {
        if self.is_valid() {
            Ok(())
        } else {
            let message = self
                .errors()
                .iter()
                .map(|e| format!("{}: {}", e.field, e.message))
                .collect::<Vec<_>>()
                .join("; ");

            Err(crate::Error::Validation(message))
        }
    }

    /// Validate that a string is not empty.
    pub fn required(&mut self, field: impl Into<String>, value: &str) {
        if value.trim().is_empty() {
            self.add_error(field, "is required");
        }
    }

    /// Validate that an optional string is either absent or not empty.
    pub fn required_option(&mut self, field: impl Into<String>, value: Option<&str>) {
        if value.map(|v| v.trim().is_empty()).unwrap_or(true) {
            self.add_error(field, "is required");
        }
    }

    /// Validate a minimum string length.
    pub fn min_length(&mut self, field: impl Into<String>, value: &str, min: usize) {
        if value.chars().count() < min {
            self.add_error(field, format!("must be at least {min} characters"));
        }
    }

    /// Validate a maximum string length.
    pub fn max_length(&mut self, field: impl Into<String>, value: &str, max: usize) {
        if value.chars().count() > max {
            self.add_error(field, format!("must be at most {max} characters"));
        }
    }

    /// Validate that a string looks like an email address.
    pub fn email(&mut self, field: impl Into<String>, value: &str) {
        if !value.contains('@') || !value.contains('.') {
            self.add_error(field, "must be a valid email address");
        }
    }

    /// Validate that two strings match.
    pub fn matches(
        &mut self,
        field: impl Into<String>,
        value: &str,
        confirmation: &str,
        confirmation_field: impl Into<String>,
    ) {
        if value != confirmation {
            self.add_error(
                field,
                format!("does not match {}", confirmation_field.into()),
            );
        }
    }

    /// Validate that an integer is at least `min`.
    pub fn min<T: PartialOrd + std::fmt::Display>(
        &mut self,
        field: impl Into<String>,
        value: T,
        min: T,
    ) {
        if value < min {
            self.add_error(field, format!("must be at least {min}"));
        }
    }

    /// Validate that an integer is at most `max`.
    pub fn max<T: PartialOrd + std::fmt::Display>(
        &mut self,
        field: impl Into<String>,
        value: T,
        max: T,
    ) {
        if value > max {
            self.add_error(field, format!("must be at most {max}"));
        }
    }

    /// Run a custom validation rule.
    pub fn custom<F>(&mut self, field: impl Into<String>, rule: F)
    where
        F: FnOnce() -> Option<String>,
    {
        if let Some(message) = rule() {
            self.add_error(field, message);
        }
    }
}

/// A trait for model types that can validate themselves.
pub trait Validate {
    /// Validate the model and return a [`Validation`] bag.
    fn validate(&self) -> Validation;

    /// Validate and return Ok(()) or Error::Validation.
    fn validate_or_error(&self) -> Result<(), crate::Error> {
        self.validate().into_result()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_validation_is_valid() {
        let validation = Validation::new();
        assert!(validation.is_valid());
        assert!(validation.into_result().is_ok());
    }

    #[test]
    fn required_rejects_empty_strings() {
        let mut validation = Validation::new();
        validation.required("title", "");
        validation.required("body", "   ");
        validation.required("name", "Ada");

        assert!(!validation.is_valid());
        assert_eq!(validation.errors().len(), 2);
    }

    #[test]
    fn email_rejects_invalid_addresses() {
        let mut validation = Validation::new();
        validation.email("email", "not-an-email");
        validation.email("email2", "ada@example.com");

        assert_eq!(validation.errors().len(), 1);
    }

    #[test]
    fn length_validations_work() {
        let mut validation = Validation::new();
        validation.min_length("password", "abc", 8);
        validation.max_length("bio", &"a".repeat(200), 100);

        assert_eq!(validation.errors().len(), 2);
    }

    #[test]
    fn matches_validates_confirmations() {
        let mut validation = Validation::new();
        validation.matches("password", "secret", "different", "password_confirmation");

        assert_eq!(validation.errors().len(), 1);
    }

    #[test]
    fn custom_rule_adds_error_on_some() {
        let mut validation = Validation::new();
        validation.custom("code", || Some("already taken".to_string()));
        validation.custom("slug", || None);

        assert_eq!(validation.errors().len(), 1);
    }

    #[test]
    fn required_option_handles_missing_blank_and_present_values() {
        let mut validation = Validation::new();
        validation.required_option("a", None);
        validation.required_option("b", Some("   "));
        validation.required_option("c", Some("value"));

        assert_eq!(validation.errors().len(), 2);
    }

    #[test]
    fn numeric_min_and_max_rules() {
        let mut validation = Validation::new();
        validation.min("age", 17, 18);
        validation.max("age", 120, 100);
        validation.min("ok", 18, 18);
        validation.max("ok", 100, 100);

        assert_eq!(validation.errors().len(), 2);
    }

    #[test]
    fn errors_are_grouped_and_rendered_deterministically() {
        let mut validation = Validation::new();
        validation.add_error("title", "is required");
        validation.add_error("body", "too short");
        validation.add_error("title", "is too short");

        let by_field = validation.errors_by_field();
        assert_eq!(by_field.keys().collect::<Vec<_>>(), vec!["body", "title"]);
        assert_eq!(validation.errors().len(), 3);

        let err = validation.into_result().unwrap_err();
        let message = err.to_string();
        assert!(message.contains("body: too short"));
        assert!(message.contains("title: is required"));
        assert!(message.contains("title: is too short"));
    }

    #[test]
    fn validate_trait_reports_errors() {
        struct Form {
            name: String,
        }

        impl Validate for Form {
            fn validate(&self) -> Validation {
                let mut validation = Validation::new();
                validation.required("name", &self.name);
                validation
            }
        }

        assert!(Form { name: "Ada".into() }.validate_or_error().is_ok());
        assert!(Form { name: "".into() }.validate_or_error().is_err());
    }
}
