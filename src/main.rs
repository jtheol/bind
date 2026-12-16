mod kill;
mod scan;
mod ui;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "bind",
    version,
    about = "Friendly local port & process inspector/killer"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    filter: Option<String>,
}

#[derive(Subcommand)]
enum Command {
    #[command(alias = "ls")]
    List {
        filter: Option<String>,
        #[arg(short, long)]
        udp: bool,
    },

    Kill {
        target: Option<String>,
        #[arg(short, long)]
        yes: bool,
        #[arg(short, long)]
        force: bool,
    },
}

fn main() {
    ui::init_colors();
    let cli = Cli::parse();
    let result = match cli.command {
        None => ui::list(cli.filter.as_deref(), true),
        Some(Command::List { filter, udp }) => ui::list(filter.as_deref(), udp),
        Some(Command::Kill { target, yes, force }) => kill::run(target.as_deref(), yes, force),
    };

    if let Err(e) = result {
        ui::error(&e);
        std::process::exit(1);
    }
}
