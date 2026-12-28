//! Template expression functions for runtime views.

use insular::Value;
use insular::insular_core::expr::ExprFunctions;

use super::assets::AssetManifest;

/// Expression functions available while rendering runtime views.
#[derive(Debug, Clone)]
pub struct ViewFunctions {
    manifest: AssetManifest,
}

impl ViewFunctions {
    /// Build a function registry backed by the runtime asset manifest.
    pub fn new(manifest: AssetManifest) -> Self {
        Self { manifest }
    }
}

impl ExprFunctions for ViewFunctions {
    fn call(&self, name: &str, args: &[Value]) -> Option<Value> {
        match name {
            "static" => static_url(&self.manifest, args),
            _ => None,
        }
    }
}

fn static_url(manifest: &AssetManifest, args: &[Value]) -> Option<Value> {
    let name = args.first().and_then(single_string)?;
    Some(Value::from(manifest.resolve_static(name)))
}

fn single_string(value: &Value) -> Option<&str> {
    match value {
        Value::Str(text) => Some(text.as_ref()),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
