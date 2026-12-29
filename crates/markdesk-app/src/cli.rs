use clap::{Args, Parser, Subcommand};
use markdesk_core::{BatchOptions, ConvertOptions, Format, Result};
use std::path::PathBuf;
use std::str::FromStr;

#[derive(Debug, Parser)]
#[command(
    name = "markdesk",
    version,
    about = "Pure-Rust Office & PDF to AI/RAG Markdown Workbench (GUI + CLI + MCP Server)"
)]
pub struct Cli {
    /// Optional files to open directly in the Desktop GUI when no subcommand is specified.
    pub files: Vec<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Convert a single document (or stdin with `-`) to Markdown or JSON.
    Convert(ConvertArgs),
    /// Recursively convert a directory of documents in parallel.
    Batch(BatchArgs),
    /// Inspect document format, metadata, and estimated token count.
    Inspect(InspectArgs),
    /// Run the JSON-RPC 2.0 MCP Server over stdio.
    Mcp,
    /// List all supported document formats.
    Formats,
}

#[derive(Debug, Args)]
pub struct ConvertArgs {
    /// Path to input file (use `-` to read from stdin).
    pub input: PathBuf,
    /// Optional output file path (defaults to stdout).
    #[arg(short, long)]
    pub output: Option<PathBuf>,
    /// Output full ConversionResult as JSON instead of plain Markdown.
    #[arg(long)]
    pub json: bool,
    /// Prepend YAML frontmatter to Markdown output.
    #[arg(long)]
    pub frontmatter: bool,
    /// Redact sensitive PII offline (emails, phones, cards, API keys).
    #[arg(long)]
    pub redact_pii: bool,
    /// Split Markdown into heading-aware RAG chunks of at most N tokens.
    #[arg(long)]
    pub chunk_tokens: Option<usize>,
    /// Token overlap between adjacent RAG chunks.
    #[arg(long, default_value_t = 0)]
    pub chunk_overlap: usize,
    /// Override format detection (e.g. pdf, docx, xlsx, html, csv).
    #[arg(long)]
    pub format: Option<String>,
}

#[derive(Debug, Args)]
pub struct BatchArgs {
    /// Input directory containing documents.
    pub input_dir: PathBuf,
    /// Output directory for converted files.
    #[arg(short, long)]
    pub output_dir: Option<PathBuf>,
    /// Output JSON results instead of Markdown files.
    #[arg(long)]
    pub json: bool,
    /// Prepend YAML frontmatter to every converted file.
    #[arg(long)]
    pub frontmatter: bool,
    /// Redact sensitive PII offline.
    #[arg(long)]
    pub redact_pii: bool,
    /// Split into RAG chunks of at most N tokens.
    #[arg(long)]
    pub chunk_tokens: Option<usize>,
    /// Do not recurse into subdirectories.
    #[arg(long)]
    pub no_recursive: bool,
}

#[derive(Debug, Args)]
pub struct InspectArgs {
    /// Path to input file.
    pub input: PathBuf,
    /// Output inspection metadata as JSON.
    #[arg(long)]
    pub json: bool,
}

pub fn run_cli(cli: Cli) -> Result<()> {
    match cli.command {
        Some(Commands::Convert(args)) => {
            let format_hint = args
                .format
                .as_deref()
                .and_then(|s| Format::from_str(s).ok())
                .filter(Format::is_supported);
            let opts = ConvertOptions {
                frontmatter: args.frontmatter,
                chunk_max_tokens: args.chunk_tokens,
                chunk_overlap: args.chunk_overlap,
                redact_pii: args.redact_pii,
                format_hint,
                ..ConvertOptions::default()
            };
            let result = markdesk_core::convert_file(&args.input, &opts)?;
            let rendered = if args.json {
                serde_json::to_string_pretty(&result)
                    .map_err(|e| markdesk_core::MarkDeskError::Internal(e.to_string()))?
            } else {
                result.markdown
            };
            if let Some(out_path) = args.output {
                std::fs::write(out_path, rendered)?;
            } else {
                print!("{rendered}");
            }
            Ok(())
        }
        Some(Commands::Batch(args)) => {
            let opts = BatchOptions {
                convert: ConvertOptions {
                    frontmatter: args.frontmatter,
                    chunk_max_tokens: args.chunk_tokens,
                    redact_pii: args.redact_pii,
                    ..ConvertOptions::default()
                },
                recursive: !args.no_recursive,
                output_dir: args.output_dir,
                write_json: args.json,
                ..BatchOptions::default()
            };
            let report = markdesk_core::batch::convert_directory(&args.input_dir, &opts, |_| {})?;
            let summary = serde_json::to_string_pretty(&report)
                .map_err(|e| markdesk_core::MarkDeskError::Internal(e.to_string()))?;
            println!("{summary}");
            Ok(())
        }
        Some(Commands::Inspect(args)) => {
            let info = markdesk_core::inspect_file(&args.input)?;
            if args.json {
                let text = serde_json::to_string_pretty(&info)
                    .map_err(|e| markdesk_core::MarkDeskError::Internal(e.to_string()))?;
                println!("{text}");
            } else {
                println!("Format: {}", info.format.display_name());
                println!("Estimated tokens: {}", info.estimated_tokens);
            }
            Ok(())
        }
        Some(Commands::Mcp) => markdesk_mcp::run_stdio_server(),
        Some(Commands::Formats) => {
            for fmt in markdesk_core::supported_formats() {
                println!(
                    "{:<6} {:<36} ({})",
                    fmt.as_str(),
                    fmt.display_name(),
                    fmt.extensions().join(", ")
                );
            }
            Ok(())
        }
        None => Ok(()),
    }
}
