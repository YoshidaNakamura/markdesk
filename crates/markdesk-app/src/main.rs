use clap::Parser;
use markdesk_app::cli::{self, Cli, Commands};
use markdesk_app::gui;

fn main() {
    let args = Cli::parse();

    match args.command {
        None => launch_gui(Vec::new()),
        Some(Commands::Gui(gui_args)) => launch_gui(gui_args.files),
        Some(cmd) => {
            if let Err(err) = cli::run_cli(cmd) {
                eprintln!("Error: {err}");
                std::process::exit(1);
            }
        }
    }
}

fn launch_gui(files: Vec<std::path::PathBuf>) {
    if let Err(err) = gui::run_gui(files) {
        eprintln!("MarkDesk GUI error: {err}");
        std::process::exit(1);
    }
}
