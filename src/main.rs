use clap::{Parser, Subcommand, ValueEnum};
use equilibria::{
    bargaining_recommendation, demo_text, divide, format_analysis, format_compromise,
    format_division, format_ledger, ledger_from_csv, read_bid_csv, ProblemKind,
};

#[derive(Parser)]
#[command(name = "equilibria")]
#[command(about = "Game-theory fair-division CLI for family negotiation")]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Run sealed-bid fair division over chores or resources.
    Divide {
        /// CSV with header: item,<member1>,<member2>,...
        #[arg(short, long)]
        input: String,
        /// Interpret numbers as chore disutility (lower wins) or resource utility (higher wins).
        #[arg(short, long, value_enum, default_value_t = KindArg::Chore)]
        kind: KindArg,
    },
    /// Diagnose envy-freeness and Pareto efficiency of the CLI's recommended allocation.
    Analyze {
        /// CSV with header: item,<member1>,<member2>,...
        #[arg(short, long)]
        input: String,
        #[arg(short, long, value_enum, default_value_t = KindArg::Chore)]
        kind: KindArg,
    },
    /// Recommend a compromise option from preference profiles.
    Bargain {
        /// CSV with header: item,<member1>,<member2>,... where rows are candidate options.
        #[arg(short, long)]
        input: String,
    },
    /// Score historical repeated-game balance from a ledger CSV.
    Ledger {
        /// CSV with columns member and utility/points/score.
        #[arg(short, long)]
        input: String,
    },
    /// Show a built-in family negotiation example.
    Demo,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum KindArg {
    Chore,
    Resource,
}

impl From<KindArg> for ProblemKind {
    fn from(value: KindArg) -> Self {
        match value {
            KindArg::Chore => ProblemKind::Chore,
            KindArg::Resource => ProblemKind::Resource,
        }
    }
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();
    match cli.command.unwrap_or(Commands::Demo) {
        Commands::Divide { input, kind } => {
            let table = read_bid_csv(input)?;
            let kind = ProblemKind::from(kind);
            let result = divide(&table, kind);
            print!("{}", format_division(&table, &result, kind));
        }
        Commands::Analyze { input, kind } => {
            let table = read_bid_csv(input)?;
            let kind = ProblemKind::from(kind);
            let result = divide(&table, kind);
            print!("{}", format_analysis(&table, &result.allocation, kind));
        }
        Commands::Bargain { input } => {
            let table = read_bid_csv(input)?;
            let compromise = bargaining_recommendation(&table);
            print!("{}", format_compromise(&compromise));
        }
        Commands::Ledger { input } => {
            let report = ledger_from_csv(input)?;
            print!("{}", format_ledger(&report));
        }
        Commands::Demo => print!("{}", demo_text()),
    }
    Ok(())
}
