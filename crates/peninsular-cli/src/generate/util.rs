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
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };

        if key.trim() != "name" {
            continue;
        }

        let name = value
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .to_string();

        if !name.is_empty() {
            return Ok(name);
        }
    }

    anyhow::bail!("could not find package name in {}", path.display())
}

/// Convert a camel/Pascal-case string to `snake_case`.
pub fn to_snake_case(name: &str) -> String {
    let mut result = String::new();

    for (i, ch) in name.chars().enumerate() {
        if !ch.is_uppercase() {
            result.push(ch);
            continue;
        }

        if i > 0 {
            result.push('_');
        }

        result.extend(ch.to_lowercase());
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
        return word.to_string();
    }

    if ends_with_consonant_y(word) {
        return format!("{}ies", &word[..word.len() - 1]);
    }

    format!("{word}s")
}

fn ends_with_consonant_y(word: &str) -> bool {
    if !word.ends_with('y') {
        return false;
    }

    let Some(previous) = word.chars().rev().nth(1) else {
        return false;
    };

    !is_vowel(previous)
}

fn is_vowel(ch: char) -> bool {
    matches!(ch.to_ascii_lowercase(), 'a' | 'e' | 'i' | 'o' | 'u')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pluralize_handles_ascii_and_unicode_words() {
        let cases = [
            ("post", "posts"),
            ("category", "categories"),
            ("day", "days"),
            ("posts", "posts"),
            ("y", "ys"),
            ("ééy", "ééies"),
        ];

        for (word, expected) in cases {
            assert_eq!(pluralize(word), expected, "word {word:?}");
        }
    }

    #[test]
    fn case_helpers_convert_identifiers() {
        let cases = [
            ("BlogPost", "blog_post"),
            ("post", "post"),
            ("HTMLPage", "h_t_m_l_page"),
        ];

        for (input, expected) in cases {
            assert_eq!(to_snake_case(input), expected, "input {input:?}");
        }

        assert_eq!(to_pascal_case("blog_post"), "BlogPost");
        assert_eq!(to_pascal_case("blog-post"), "BlogPost");
    }

    #[test]
    fn crate_name_reads_only_the_package_name_key() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("Cargo.toml"),
            "[package]\nname = \"my_app\"\n\n[dependencies]\nname = \"wrong\"\n",
        )
        .unwrap();

        assert_eq!(crate_name(root.path()).unwrap(), "my_app");
    }

    #[test]
    fn crate_name_ignores_comments_and_missing_name() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("Cargo.toml"),
            "# name = \"comment\"\n[package]\nversion = \"0.1.0\"\n",
        )
        .unwrap();

        let err = crate_name(root.path()).unwrap_err();

        assert!(err.to_string().contains("could not find package name"));
    }

    #[test]
    fn update_module_index_creates_file_and_avoids_duplicates() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("src")).unwrap();

        update_module_index(root.path(), "src/controllers", "posts").unwrap();
        update_module_index(root.path(), "src/controllers", "posts").unwrap();

        let contents = std::fs::read_to_string(root.path().join("src/controllers.rs")).unwrap();
        assert!(contents.starts_with("//! Application src/controllers."));
        assert_eq!(contents.matches("pub mod posts;").count(), 1);
    }
}
