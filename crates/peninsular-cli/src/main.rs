//! Peninsular CLI.

#![forbid(unsafe_code)]
// Unit tests assert outcomes with unwrap; production code must handle errors.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

mod cli;
mod docs;
mod generate;
mod jobs;
mod migrate;
mod new;
mod seed;
mod test;

use clap::Parser;

use cli::{Cli, GenerateKind};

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
        Cli::Seed => {
            let code = seed::run(&root)?;
            if code != 0 {
                std::process::exit(code);
            }
        }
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
