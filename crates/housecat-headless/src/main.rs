mod cli;
#[cfg(feature = "mcp")]
mod mcp;
#[cfg(not(feature = "mcp"))]
mod mcp {
    pub mod args;
}

use clap::Parser;

/// HouseCat Headless — CLI and MCP server for AI-driven translation workflows.
#[derive(Parser)]
#[command(name = "housecat-headless", version, about)]
#[command(propagate_version = true)]
struct Cli {
    /// Path to the SQLite database (overrides default)
    #[arg(long = "db", env = "HOUSECAT_DATABASE")]
    database: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(clap::Subcommand)]
enum Commands {
    Project(cli::project::ProjectArgs),
    File(cli::file::FileArgs),
    Segment(cli::segment::SegmentArgs),
    Tm(cli::tm::TmArgs),
    Glossary(cli::glossary::GlossaryArgs),
    Pretranslate(cli::pretranslate::PretranslateArgs),
    Mt(cli::mt::MtArgs),
    Qa(cli::qa::QaArgs),
    Git(cli::git::GitArgs),
    Character(cli::character::CharacterArgs),
    Context(cli::context::ContextArgs),
    Prompt(cli::prompt::PromptArgs),
    Db(cli::db::DbArgs),
    Mcp(mcp::args::McpArgs),
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let runtime = cli::Runtime::new(cli.database)?;

    match cli.command {
        Commands::Project(args) => args.run(&runtime).await?,
        Commands::File(args) => args.run(&runtime).await?,
        Commands::Segment(args) => args.run(&runtime).await?,
        Commands::Tm(args) => args.run(&runtime).await?,
        Commands::Glossary(args) => args.run(&runtime).await?,
        Commands::Pretranslate(args) => args.run(&runtime).await?,
        Commands::Mt(args) => args.run(&runtime).await?,
        Commands::Qa(args) => args.run(&runtime).await?,
        Commands::Git(args) => args.run(&runtime).await?,
        Commands::Character(args) => args.run(&runtime).await?,
        Commands::Context(args) => args.run(&runtime).await?,
        Commands::Prompt(args) => args.run(&runtime).await?,
        Commands::Db(args) => args.run(&runtime).await?,
        Commands::Mcp(args) => args.run(&runtime).await?,
    }

    Ok(())
}
