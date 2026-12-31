//! Embedded agent skills: listing, installing, and drift checks.

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use anyhow::{Context, Result};

use crate::cli::SkillsAction;

/// An agent skill embedded from the repository's `skills/` directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Skill {
    /// Directory name and front-matter name of the skill.
    pub(crate) name: &'static str,
    /// Markdown source, embedded at compile time.
    pub(crate) source: &'static str,
}

pub(crate) const SKILLS: [Skill; 2] = [
    Skill {
        name: "peninsular-architecture",
        source: include_str!("../../skills/peninsular-architecture/SKILL.md"),
    },
    Skill {
        name: "peninsular-rust",
        source: include_str!("../../skills/peninsular-rust/SKILL.md"),
    },
];

/// Destination of a skill relative to the application root.
pub(crate) fn destination(skill: &Skill) -> String {
    format!(".agents/skills/{}/SKILL.md", skill.name)
}

/// A skill that is out of sync with the CLI's embedded copy.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Finding {
    Missing(Skill),
    Drifted(Skill),
}

impl fmt::Display for Finding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(skill) => write!(formatter, "missing {}", destination(skill)),
            Self::Drifted(skill) => write!(formatter, "drifted {}", destination(skill)),
        }
    }
}

/// Run `peninsular skills`.
pub(crate) fn run(root: &Path, action: &SkillsAction) -> Result<i32> {
    match action {
        SkillsAction::List => {
            list()?;
            Ok(0)
        }
        SkillsAction::Install { check } => {
            if *check {
                check_installed(root)
            } else {
                install(root)?;
                Ok(0)
            }
        }
    }
}

fn list() -> Result<()> {
    for skill in SKILLS {
        let description = description(skill.source).with_context(|| {
            format!(
                "skill `{}` has no description in its front matter",
                skill.name
            )
        })?;
        println!("{} - {}", skill.name, description);
        println!("  destination: {}", destination(&skill));
    }

    Ok(())
}

fn require_app(root: &Path) -> Result<()> {
    if root.join("Peninsular.toml").is_file() {
        return Ok(());
    }

    anyhow::bail!(
        "`{}` is not a Peninsular app (Peninsular.toml not found)",
        root.display()
    )
}

fn install(root: &Path) -> Result<()> {
    require_app(root)?;

    for skill in SKILLS {
        write_skill(root, &skill)?;
        println!("wrote {}", destination(&skill));
    }

    Ok(())
}

fn write_skill(root: &Path, skill: &Skill) -> Result<()> {
    let path = root.join(destination(skill));

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }

    fs::write(&path, skill.source)
        .with_context(|| format!("failed to write {}", path.display()))?;

    Ok(())
}

fn check_installed(root: &Path) -> Result<i32> {
    require_app(root)?;

    let findings = collect_findings(root)?;

    if findings.is_empty() {
        println!("skills are up to date");
        return Ok(0);
    }

    for finding in &findings {
        println!("{finding}");
    }

    Ok(1)
}

fn collect_findings(root: &Path) -> Result<Vec<Finding>> {
    let mut findings = Vec::new();

    for skill in SKILLS {
        if let Some(finding) = compare_skill(root, &skill)? {
            findings.push(finding);
        }
    }

    Ok(findings)
}

fn compare_skill(root: &Path, skill: &Skill) -> Result<Option<Finding>> {
    let path = root.join(destination(skill));
    let existing = match fs::read_to_string(&path) {
        Ok(content) => Some(content),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => {
            return Err(error).with_context(|| format!("failed to read {}", path.display()));
        }
    };

    match existing {
        None => Ok(Some(Finding::Missing(*skill))),
        Some(content) if content == skill.source => Ok(None),
        Some(_) => Ok(Some(Finding::Drifted(*skill))),
    }
}

/// Read the `description` field from a skill's YAML front matter.
fn description(source: &str) -> Option<&str> {
    let mut lines = source.lines();

    if lines.next() != Some("---") {
        return None;
    }

    for line in lines {
        if line.trim_end() == "---" {
            break;
        }

        if let Some(value) = line.strip_prefix("description:") {
            return Some(strip_quotes(value.trim()));
        }
    }

    None
}

fn strip_quotes(value: &str) -> &str {
    match value
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
    {
        Some(inner) => inner,
        None => value,
    }
}

#[cfg(test)]
mod tests;
