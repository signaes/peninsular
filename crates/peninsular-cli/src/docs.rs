//! Embedded documentation viewer.

/// A documentation topic.
struct Topic {
    /// File-stem name used on the command line.
    name: &'static str,
    /// Human-readable title.
    title: &'static str,
    /// Markdown source, embedded at compile time.
    source: &'static str,
}

const TOPICS: &[Topic] = &[
    Topic {
        name: "index",
        title: "Documentation index",
        source: include_str!("../docs/README.md"),
    },
    Topic {
        name: "architecture",
        title: "Architecture overview",
        source: include_str!("../docs/architecture.md"),
    },
    Topic {
        name: "quick-start",
        title: "Quick start",
        source: include_str!("../docs/quick-start.md"),
    },
    Topic {
        name: "models",
        title: "Models and repositories",
        source: include_str!("../docs/models-and-repositories.md"),
    },
    Topic {
        name: "controllers",
        title: "Controllers",
        source: include_str!("../docs/controllers.md"),
    },
    Topic {
        name: "views",
        title: "Views",
        source: include_str!("../docs/views.md"),
    },
    Topic {
        name: "testing",
        title: "Testing",
        source: include_str!("../docs/testing.md"),
    },
    Topic {
        name: "patterns",
        title: "Common patterns",
        source: include_str!("../docs/patterns.md"),
    },
    Topic {
        name: "configuration",
        title: "Configuration",
        source: include_str!("../docs/configuration.md"),
    },
    Topic {
        name: "jobs",
        title: "Background jobs",
        source: include_str!("../docs/jobs.md"),
    },
    Topic {
        name: "skills",
        title: "Agent skills",
        source: include_str!("../docs/skills.md"),
    },
];

/// Run the docs viewer.
pub fn run(topic: Option<&str>, list: bool) -> anyhow::Result<()> {
    if list {
        println!("Documentation topics:");
        for topic in TOPICS {
            println!("  {} - {}", topic.name, topic.title);
        }
        return Ok(());
    }

    let topic_name = topic.unwrap_or("index");
    match TOPICS.iter().find(|t| t.name == topic_name) {
        Some(topic) => {
            println!("{}", topic.source);
            Ok(())
        }
        None => {
            anyhow::bail!(
                "unknown documentation topic: {topic_name}\nrun `peninsular docs --list` to see available topics"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_topic_exists() {
        assert!(TOPICS.iter().any(|t| t.name == "index"));
    }

    #[test]
    fn all_topics_have_content() {
        for topic in TOPICS {
            assert!(!topic.source.is_empty(), "{} is empty", topic.name);
        }
    }

    #[test]
    fn unknown_topic_returns_error() {
        let result = run(Some("nope"), false);
        assert!(result.is_err());
    }

    #[test]
    fn list_returns_ok() {
        run(None, true).unwrap();
    }

    #[test]
    fn known_topic_returns_ok() {
        run(Some("patterns"), false).unwrap();
    }

    #[test]
    fn skills_topic_documents_install_command() {
        let topic = TOPICS.iter().find(|t| t.name == "skills").unwrap();

        assert!(topic.source.contains("peninsular skills install"));
        assert!(topic.source.contains("peninsular-architecture"));
        assert!(topic.source.contains("peninsular-rust"));
        run(Some("skills"), false).unwrap();
    }
}
