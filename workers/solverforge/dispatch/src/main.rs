/* dispatch — SolverForge command-line shell */

use clap::{Parser, Subcommand};
use dispatch::api::PlanDto;
use dispatch::data::{DemoData, default_demo_data, generate};

#[derive(Parser)]
#[command(name = "dispatch")]
#[command(about = "SolverForge command-line optimizer")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run SolverForge construction and search, optionally with the benchmark pin.
    Solve {
        #[arg(long)]
        pin_c101: bool,
    },
    /// Evaluate both crate decisions without search, using stable van IDs.
    Evaluate {
        #[arg(long)]
        c100: String,
        #[arg(long)]
        c101: String,
    },
    /// Print generated demo data as JSON
    DemoData {
        /// Demo data size: standard
        #[arg(long)]
        size: Option<String>,
    },
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match cli.command.unwrap_or(Command::DemoData { size: None }) {
        Command::Solve { pin_c101 } => {
            let mut plan = generate(default_demo_data());
            if pin_c101 {
                let item = plan
                    .crate_items
                    .iter_mut()
                    .find(|c| c.id == "C-101")
                    .ok_or("unknown pin")?;
                item.van_idx = Some(
                    plan.vans
                        .iter()
                        .position(|v| v.id == "van-2")
                        .ok_or("unknown van")?,
                );
                item.pinned = true;
            }
            let solution = dispatch::solver::SolverService::solve_once(plan).await?;
            println!("{}", serde_json::to_string(&solution)?);
        }
        Command::Evaluate { c100, c101 } => {
            let score = dispatch::assignment::evaluate(&[("C-100", &c100), ("C-101", &c101)])?;
            println!(
                "{}",
                serde_json::json!({"hard":score.hard(),"soft":score.soft(),"seeded":cfg!(feature="seed-capacity-fault")})
            );
        }
        Command::DemoData { size } => {
            let demo = match size {
                Some(size) => size.parse::<DemoData>().map_err(|_| {
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        format!("unknown demo data size '{size}'"),
                    )
                })?,
                None => default_demo_data(),
            };
            let dto = PlanDto::from_plan(&generate(demo));
            println!("{}", serde_json::to_string_pretty(&dto)?);
        }
    }

    Ok(())
}
