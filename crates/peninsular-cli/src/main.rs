//! Peninsular CLI.

#![forbid(unsafe_code)]
// Unit tests assert outcomes with unwrap; production code must handle errors.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

mod cli;
mod dev;
mod docs;
mod generate;
mod jobs;
mod migrate;
mod new;
mod seed;
mod serve;
mod skills;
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
        Cli::Dev => {
            let code = dev::run(&root).await?;
            if code != 0 {
                std::process::exit(code);
            }
        }
        Cli::Serve => {
            let code = serve::run(&root).await?;
            if code != 0 {
                std::process::exit(code);
            }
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
        Cli::Skills { action } => {
            let code = skills::run(&root, &action)?;
            if code != 0 {
                std::process::exit(code);
            }
        }
    }

    Ok(())
}
