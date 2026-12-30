#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use clap::Parser;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "markdesk-gui",
    version,
    about = "MarkDesk — Pure-Rust Office & PDF to Markdown Desktop Workbench"
)]
struct GuiBinArgs {
    /// Optional document files or folders to preload on startup.
    files: Vec<PathBuf>,
}

fn main() {
    let args = GuiBinArgs::parse();
    if let Err(err) = markdesk_app::gui::run_gui(args.files) {
        eprintln!("MarkDesk GUI error: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_optional_file_paths() {
        let empty = GuiBinArgs::try_parse_from(["markdesk-gui"]).unwrap();
        assert!(empty.files.is_empty());

        let with_files =
            GuiBinArgs::try_parse_from(["markdesk-gui", "report.pdf", "notes.docx"]).unwrap();
        assert_eq!(
            with_files.files,
            vec![PathBuf::from("report.pdf"), PathBuf::from("notes.docx")]
        );
    }
}
