mod cli;
mod keys;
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
    /// Path to the SQLite database (defaults to the desktop app's database)
    #[arg(long = "db", env = "HOUSECAT_DB")]
    database: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(clap::Subcommand)]
enum Commands {
    Project(cli::project::ProjectArgs),
    File(cli::file::FileArgs),
    Segment(cli::segment::SegmentArgs),
    /// Segmentation rules: preview boundaries, show a project's rules, and
    /// print the per-format policy.
    Segmentation(cli::segmentation::SegmentationArgs),
    Tm(cli::tm::TmArgs),
    Glossary(cli::glossary::GlossaryArgs),
    /// Byron kits: read-only import, kit diff, translator returns
    Byron(cli::byron::ByronArgs),
    /// Run an action from the registry: `do --help` lists them. These are
    /// the same actions the MCP server offers as tools
    #[command(disable_help_flag = true)]
    Do(cli::actions::DoArgs),
    Pretranslate(cli::pretranslate::PretranslateArgs),
    Mt(cli::mt::MtArgs),
    Qa(cli::qa::QaArgs),
    Git(cli::git::GitArgs),
    Character(cli::character::CharacterArgs),
    Voice(cli::voice::VoiceArgs),
    Context(cli::context::ContextArgs),
    Prompt(cli::prompt::PromptArgs),
    Db(cli::db::DbArgs),
    Mcp(mcp::args::McpArgs),
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    // HOUSECAT_DATABASE is accepted as a legacy alias for HOUSECAT_DB.
    let database = cli
        .database
        .or_else(|| std::env::var("HOUSECAT_DATABASE").ok().filter(|v| !v.is_empty()));
    let runtime = cli::Runtime::new(database)?;

    match cli.command {
        Commands::Project(args) => args.run(&runtime).await?,
        Commands::File(args) => args.run(&runtime).await?,
        Commands::Segment(args) => args.run(&runtime).await?,
        Commands::Segmentation(args) => args.run(&runtime).await?,
        Commands::Tm(args) => args.run(&runtime).await?,
        Commands::Glossary(args) => args.run(&runtime).await?,
        Commands::Byron(args) => args.run(&runtime).await?,
        Commands::Do(args) => args.run(&runtime).await?,
        Commands::Pretranslate(args) => args.run(&runtime).await?,
        Commands::Mt(args) => args.run(&runtime).await?,
        Commands::Qa(args) => args.run(&runtime).await?,
        Commands::Git(args) => args.run(&runtime).await?,
        Commands::Character(args) => args.run(&runtime).await?,
        Commands::Voice(args) => args.run(&runtime).await?,
        Commands::Context(args) => args.run(&runtime).await?,
        Commands::Prompt(args) => args.run(&runtime).await?,
        Commands::Db(args) => args.run(&runtime).await?,
        Commands::Mcp(args) => args.run(&runtime).await?,
    }

    Ok(())
}
