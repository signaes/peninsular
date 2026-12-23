//! Peninsular CLI.

mod docs;
mod generate;
mod jobs;
mod migrate;
mod new;
mod test;

use clap::Parser;

#[derive(Parser)]
#[command(name = "peninsular", version)]
enum Cli {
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

    /// Run the development server.
    Serve,

    /// Run database migrations.
    Migrate,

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
}

#[derive(clap::Subcommand)]
enum GenerateKind {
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

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let cli = Cli::parse();
    let root = std::env::current_dir()?;

    match cli {
        Cli::New { name } => new::run(&name)?,
        Cli::Convert { name } => new::convert(&root, name.as_deref())?,
        Cli::Serve => {
            tracing::info!(
                "M0 note: `peninsular serve` runs migrations only. Start the server with `cargo run`."
            );
            let config = peninsular::Config::load_from(&root)?;
            let db = peninsular::Database::connect(&config.database_url).await?;
            db.run_migrations(&root).await?;
            tracing::info!("migrations applied; start the server with `cargo run`");
        }
        Cli::Migrate => migrate::run().await?,
        Cli::Jobs => jobs::run(&root)?,
        Cli::Docs { topic, list } => docs::run(topic.as_deref(), list)?,
        Cli::Test {
            name,
            coverage,
            watch,
            open,
        } => test::run(&root, name.as_deref(), coverage, watch, open)?,
        Cli::Generate { kind } => match kind {
            GenerateKind::Controller { name } => generate::controller(&root, &name)?,
            GenerateKind::Model { name } => generate::model(&root, &name)?,
            GenerateKind::Migration { name } => generate::migration(&root, &name)?,
            GenerateKind::Scaffold { name } => generate::scaffold(&root, &name)?,
            GenerateKind::Job { name } => generate::job(&root, &name)?,
        },
    }

    Ok(())
}
