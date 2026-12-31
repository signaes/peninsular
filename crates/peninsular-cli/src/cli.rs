//! Command-line surface for the Peninsular CLI.

use clap::Parser;

#[derive(Debug, Parser)]
#[command(name = "peninsular", version)]
pub(crate) enum Cli {
    /// Create a new Peninsular application.
    New {
        /// Name of the application.
        name: String,
    },

    /// Convert an existing insular site repository into a Peninsular app.
    Convert {
        /// Application name (defaults to the current directory name).
        #[arg(long)]
        name: Option<String>,
    },

    /// Run the development server: build views, watch, and live reload.
    Dev,

    /// Run the application in production from a release build.
    Serve,

    /// Run database migrations.
    Migrate,

    /// Run the application's seed hook.
    Seed,

    /// Read built-in documentation.
    Docs {
        /// Documentation topic to display.
        topic: Option<String>,

        /// List available topics.
        #[arg(long)]
        list: bool,
    },

    /// Run the test suite.
    Test {
        /// Optional test name or filter.
        name: Option<String>,

        /// Generate an HTML coverage report with cargo-llvm-cov.
        #[arg(long)]
        coverage: bool,

        /// Watch tests and re-run on changes with cargo-watch.
        #[arg(long)]
        watch: bool,

        /// Open the coverage report after generating it.
        #[arg(long, requires = "coverage")]
        open: bool,
    },

    /// Run the background job worker.
    Jobs,

    /// Generate code.
    Generate {
        /// What to generate.
        #[command(subcommand)]
        kind: GenerateKind,
    },

    /// Manage the agent skills bundled with the CLI.
    Skills {
        /// Skill action to perform.
        #[command(subcommand)]
        action: SkillsAction,
    },
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum SkillsAction {
    /// List the bundled agent skills.
    List,

    /// Install the bundled agent skills into `.agents/skills/` in the current app.
    Install {
        /// Report missing or drifted skills and exit non-zero without writing.
        #[arg(long)]
        check: bool,
    },
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum GenerateKind {
    /// Generate a controller.
    Controller {
        /// Controller name.
        name: String,
    },

    /// Generate a model.
    Model {
        /// Model name.
        name: String,
    },

    /// Generate a migration.
    Migration {
        /// Migration name.
        name: String,
    },

    /// Generate a scaffold (model + controller + migration).
    Scaffold {
        /// Scaffold name.
        name: String,
    },

    /// Generate a background job.
    Job {
        /// Job name.
        name: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_new_and_convert_names() {
        let new = Cli::try_parse_from(["peninsular", "new", "blog"]).unwrap();
        assert!(matches!(new, Cli::New { name } if name == "blog"));

        let convert = Cli::try_parse_from(["peninsular", "convert", "--name", "site"]).unwrap();
        assert!(matches!(convert, Cli::Convert { name: Some(name) } if name == "site"));
    }

    #[test]
    fn parses_seed() {
        let seed = Cli::try_parse_from(["peninsular", "seed"]).unwrap();
        assert!(matches!(seed, Cli::Seed));
    }

    #[test]
    fn parses_dev_and_serve() {
        let dev = Cli::try_parse_from(["peninsular", "dev"]).unwrap();
        assert!(matches!(dev, Cli::Dev));

        let serve = Cli::try_parse_from(["peninsular", "serve"]).unwrap();
        assert!(matches!(serve, Cli::Serve));
    }

    #[test]
    fn help_names_dev_and_serve() {
        let help = Cli::try_parse_from(["peninsular", "--help"])
            .unwrap_err()
            .to_string();

        assert!(help.contains("Run the development server"), "{help}");
        assert!(help.contains("Run the application in production"), "{help}");
    }

    #[test]
    fn parses_docs_and_generate_subcommands() {
        let docs = Cli::try_parse_from(["peninsular", "docs", "--list"]).unwrap();
        assert!(matches!(docs, Cli::Docs { list: true, .. }));

        let generate = Cli::try_parse_from(["peninsular", "generate", "job", "SendEmail"]).unwrap();
        assert!(matches!(
            generate,
            Cli::Generate {
                kind: GenerateKind::Job { name }
            } if name == "SendEmail"
        ));
    }

    #[test]
    fn parses_skills_subcommands() {
        let list = Cli::try_parse_from(["peninsular", "skills", "list"]).unwrap();
        assert!(matches!(
            list,
            Cli::Skills {
                action: SkillsAction::List
            }
        ));

        let install = Cli::try_parse_from(["peninsular", "skills", "install"]).unwrap();
        assert!(matches!(
            install,
            Cli::Skills {
                action: SkillsAction::Install { check: false }
            }
        ));

        let check = Cli::try_parse_from(["peninsular", "skills", "install", "--check"]).unwrap();
        assert!(matches!(
            check,
            Cli::Skills {
                action: SkillsAction::Install { check: true }
            }
        ));
    }

    #[test]
    fn open_requires_coverage() {
        let err = Cli::try_parse_from(["peninsular", "test", "--open"]).unwrap_err();

        assert!(err.to_string().contains("--coverage"));
    }
}
