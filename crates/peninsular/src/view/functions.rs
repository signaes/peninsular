//! Template expression functions for runtime views.

use std::sync::Arc;

use insular::Value;
use insular::insular_core::expr::ExprFunctions;

use super::assets::AssetManifest;

/// Expression functions available while rendering runtime views.
#[derive(Debug, Clone)]
pub struct ViewFunctions {
    manifest: Arc<AssetManifest>,
    csrf_token: Option<String>,
}

impl ViewFunctions {
    /// Build a function registry carrying the current request's CSRF token.
    pub fn with_csrf_token(manifest: Arc<AssetManifest>, csrf_token: Option<String>) -> Self {
        Self {
            manifest,
            csrf_token,
        }
    }
}

impl ExprFunctions for ViewFunctions {
    fn call(&self, name: &str, args: &[Value]) -> Option<Value> {
        match name {
            "static" => static_url(&self.manifest, args),
            "csrf_token" => csrf_token(self.csrf_token.as_deref(), args),
            _ => None,
        }
    }
}

fn static_url(manifest: &AssetManifest, args: &[Value]) -> Option<Value> {
    let name = args.first().and_then(single_string)?;
    Some(Value::from(manifest.resolve_static(name)))
}

fn csrf_token(token: Option<&str>, args: &[Value]) -> Option<Value> {
    if !args.is_empty() {
        return None;
    }

    match token {
        Some(token) if !token.is_empty() => Some(Value::from(token.to_string())),
        _ => Some(Value::Null),
    }
}

fn single_string(value: &Value) -> Option<&str> {
    match value {
        Value::Str(text) => Some(text.as_ref()),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
