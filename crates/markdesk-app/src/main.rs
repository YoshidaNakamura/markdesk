mod cli;
mod gui;

use clap::Parser;

fn main() {
    let args = cli::Cli::parse();

    if args.command.is_none() {
        if let Err(err) = gui::run_gui(args.files) {
            eprintln!("MarkDesk GUI error: {err}");
            std::process::exit(1);
        }
        return;
    }

    if let Err(err) = cli::run_cli(args) {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}
