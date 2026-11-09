//! Internal helpers shared by the code generators.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

/// Ensure the parent directory of `path` exists.
pub fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }

    Ok(())
}

/// Add `pub mod <new_module>;` to the module index at `<module_dir>.rs`.
pub fn update_module_index(root: &Path, module_dir: &str, new_module: &str) -> Result<()> {
    let index_path = root.join(module_dir).with_extension("rs");

    let mut contents = if index_path.exists() {
        fs::read_to_string(&index_path)
            .with_context(|| format!("failed to read {}", index_path.display()))?
    } else {
        format!("//! Application {}.\n\n", module_dir)
    };

    let declaration = format!("pub mod {new_module};");
    if !contents.contains(&declaration) {
        if !contents.ends_with('\n') {
            contents.push('\n');
        }
        contents.push_str(&declaration);
        contents.push('\n');
    }

    fs::write(&index_path, contents)
        .with_context(|| format!("failed to write {}", index_path.display()))?;

    Ok(())
}

/// Read the package name from the project's `Cargo.toml`.
pub fn crate_name(root: &Path) -> Result<String> {
    let path = root.join("Cargo.toml");
    let contents =
        fs::read_to_string(&path).with_context(|| format!("failed to read {}", path.display()))?;

    for line in contents.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let rest = rest.trim_start();
            if let Some(value) = rest.strip_prefix('=') {
                let name = value
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .to_string();

                if !name.is_empty() {
                    return Ok(name);
                }
            }
        }
    }

    anyhow::bail!("could not find package name in {}", path.display())
}

/// Convert a camel/Pascal-case string to `snake_case`.
pub fn to_snake_case(name: &str) -> String {
    let mut result = String::new();

    for (i, ch) in name.chars().enumerate() {
        if ch.is_uppercase() {
            if i > 0 {
                result.push('_');
            }
            result.extend(ch.to_lowercase());
        } else {
            result.push(ch);
        }
    }

    result
}

/// Convert a `snake_case` or `kebab-case` string to PascalCase.
pub fn to_pascal_case(name: &str) -> String {
    let mut result = String::new();
    let mut capitalize = true;

    for ch in name.chars() {
        if ch == '_' || ch == '-' {
            capitalize = true;
        } else if capitalize {
            result.extend(ch.to_uppercase());
            capitalize = false;
        } else {
            result.push(ch);
        }
    }

    result
}

/// Naively pluralize a lowercase English word.
pub fn pluralize(word: &str) -> String {
    if word.ends_with('s') {
        word.to_string()
    } else if word.ends_with('y')
        && word.len() > 1
        && !word.chars().nth(word.len() - 2).unwrap().is_vocalic()
    {
        format!("{}ies", &word[..word.len() - 1])
    } else {
        format!("{word}s")
    }
}

trait CharExt {
    fn is_vocalic(&self) -> bool;
}

impl CharExt for char {
    fn is_vocalic(&self) -> bool {
        matches!(self.to_ascii_lowercase(), 'a' | 'e' | 'i' | 'o' | 'u')
    }
}
