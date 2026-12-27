use clap::Parser;

#[derive(Debug, Parser)]
#[command(name = "bs", version, about = "Brawl Stars account planning CLI")]
struct Cli {}

fn main() -> anyhow::Result<()> {
    let _cli = Cli::parse();
    let _ = bs_core::power_level_cost(1, 11);
    println!("bs workspace ready");
    Ok(())
}
