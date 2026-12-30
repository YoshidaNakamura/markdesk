use clap::{Args, Parser, Subcommand};
use markdesk_core::{
    BatchOptions, ConvertOptions, Format, InspectResult, MarkDeskError, RagChunk, Result,
};
use serde_json::json;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Mutex;

const DEFAULT_CHUNK_MAX_TOKENS: usize = 512;

#[derive(Debug, Parser)]
#[command(
    name = "markdesk",
    version,
    about = "Pure-Rust Office & PDF to AI/RAG Markdown Workbench (GUI + CLI + MCP Server)"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Launch the native Desktop GUI, optionally preloading files.
    Gui(GuiArgs),
    /// Convert a single document (or stdin with `-`) to Markdown or JSON.
    Convert(ConvertArgs),
    /// Recursively convert a directory of documents in parallel.
    Batch(BatchArgs),
    /// Inspect document format, metadata, and estimated token count.
    Inspect(InspectArgs),
    /// Run the JSON-RPC 2.0 MCP Server over stdio.
    Mcp,
    /// List all supported document formats.
    Formats(FormatsArgs),
}

#[derive(Debug, Args)]
pub struct GuiArgs {
    /// Optional files to preload in the Desktop GUI.
    pub files: Vec<PathBuf>,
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
    /// Enable heading-aware RAG chunking (defaults to 512 tokens if --chunk-max-tokens is omitted).
    #[arg(long)]
    pub chunks: bool,
    /// Split Markdown into heading-aware RAG chunks of at most N tokens.
    #[arg(long, alias = "chunk-tokens")]
    pub chunk_max_tokens: Option<usize>,
    /// Token overlap between adjacent RAG chunks.
    #[arg(long, default_value_t = 0)]
    pub chunk_overlap: usize,
    /// Disable preserving Markdown tables during conversion.
    #[arg(long)]
    pub no_tables: bool,
    /// Exclude PowerPoint speaker notes from output.
    #[arg(long)]
    pub no_speaker_notes: bool,
    /// Override format detection (e.g. pdf, docx, xlsx, html, csv, tsv).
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
    /// Do not recurse into subdirectories.
    #[arg(long)]
    pub no_recursive: bool,
    /// Print full BatchReport as JSON to stdout.
    #[arg(long)]
    pub json: bool,
    /// Write `.json` files instead of `.md` files when `--output-dir` is set.
    #[arg(long)]
    pub write_json: bool,
    /// Prepend YAML frontmatter to every converted file.
    #[arg(long)]
    pub frontmatter: bool,
    /// Redact sensitive PII offline.
    #[arg(long)]
    pub redact_pii: bool,
    /// Split each document into RAG chunks of at most N tokens.
    #[arg(long, alias = "chunk-tokens")]
    pub chunk_max_tokens: Option<usize>,
    /// Maximum worker threads for parallel conversion.
    #[arg(long)]
    pub threads: Option<usize>,
    /// Comma-separated file extensions filter (e.g. `pdf,docx,xlsx`).
    #[arg(long)]
    pub ext: Option<String>,
    /// Suppress progress output on stderr.
    #[arg(short, long)]
    pub quiet: bool,
}

#[derive(Debug, Args)]
pub struct InspectArgs {
    /// Path to input file (use `-` to read from stdin).
    pub input: PathBuf,
    /// Output inspection metadata as JSON.
    #[arg(long)]
    pub json: bool,
    /// Override format detection (useful when inspecting stdin).
    #[arg(long)]
    pub format: Option<String>,
}

#[derive(Debug, Args)]
pub struct FormatsArgs {
    /// Output supported formats as JSON.
    #[arg(long)]
    pub json: bool,
}

fn parse_format_hint(raw: Option<&str>) -> Result<Option<Format>> {
    match raw {
        None => Ok(None),
        Some(s) => {
            let fmt = Format::from_str(s).unwrap_or(Format::Unknown);
            if fmt.is_supported() {
                Ok(Some(fmt))
            } else {
                Err(MarkDeskError::UnsupportedFormat(s.to_string()))
            }
        }
    }
}

fn parse_extensions_csv(raw: Option<&str>) -> Option<Vec<String>> {
    let items: Vec<String> = raw?
        .split(',')
        .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if items.is_empty() {
        None
    } else {
        Some(items)
    }
}

fn is_stdin_path(path: &Path) -> bool {
    path.as_os_str() == "-"
}

fn read_stdin_bytes() -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    io::stdin().read_to_end(&mut buf)?;
    Ok(buf)
}

fn format_chunks_text(chunks: &[RagChunk]) -> String {
    let mut out = String::new();
    for (idx, chunk) in chunks.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let breadcrumb = if chunk.heading_path.is_empty() {
            "(root)".to_string()
        } else {
            chunk.heading_path.join(" > ")
        };
        out.push_str(&format!(
            "<!-- chunk {} | tokens: {} | path: {} -->\n",
            chunk.index, chunk.token_count, breadcrumb
        ));
        out.push_str(&chunk.text);
        if !chunk.text.ends_with('\n') {
            out.push('\n');
        }
    }
    out
}

fn format_inspect_human(info: &InspectResult) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "Format:           {} ({})",
        info.format.display_name(),
        info.format.as_str()
    ));
    lines.push(format!("MIME Type:        {}", info.format.mime_type()));
    if let Some(src) = &info.metadata.source_name {
        lines.push(format!("Source:           {src}"));
    }
    if let Some(size) = info.metadata.file_size_bytes {
        lines.push(format!("Size:             {size} bytes"));
    }
    if let Some(title) = &info.metadata.title {
        lines.push(format!("Title:            {title}"));
    }
    if let Some(author) = &info.metadata.author {
        lines.push(format!("Author:           {author}"));
    }
    if let Some(pages) = info.metadata.page_count {
        lines.push(format!("Pages:            {pages}"));
    }
    if let Some(sheets) = info.metadata.sheet_count {
        lines.push(format!("Sheets:           {sheets}"));
    }
    if let Some(slides) = info.metadata.slide_count {
        lines.push(format!("Slides:           {slides}"));
    }
    lines.push(format!("Words:            {}", info.metadata.word_count));
    lines.push(format!("Characters:       {}", info.metadata.char_count));
    lines.push(format!("Estimated Tokens: {}", info.estimated_tokens));
    if !info.warnings.is_empty() {
        lines.push(format!("Warnings ({}):", info.warnings.len()));
        for w in &info.warnings {
            lines.push(format!("  - {w}"));
        }
    }
    lines.join("\n")
}

/// Dispatch a non-GUI CLI subcommand.
pub fn run_cli(command: Commands) -> Result<()> {
    match command {
        Commands::Gui(_) => Ok(()),
        Commands::Convert(args) => run_convert(args),
        Commands::Batch(args) => run_batch(args),
        Commands::Inspect(args) => run_inspect(args),
        Commands::Mcp => markdesk_mcp::run_stdio_server(),
        Commands::Formats(args) => run_formats(args),
    }
}

fn run_convert(args: ConvertArgs) -> Result<()> {
    let format_hint = parse_format_hint(args.format.as_deref())?;
    let chunk_max_tokens = match args.chunk_max_tokens {
        Some(0) => {
            return Err(MarkDeskError::InvalidOption(
                "--chunk-max-tokens must be greater than 0".to_string(),
            ));
        }
        Some(n) => Some(n),
        None if args.chunks => Some(DEFAULT_CHUNK_MAX_TOKENS),
        None => None,
    };

    let opts = ConvertOptions {
        frontmatter: args.frontmatter,
        chunk_max_tokens,
        chunk_overlap: args.chunk_overlap,
        redact_pii: args.redact_pii,
        preserve_tables: !args.no_tables,
        include_speaker_notes: !args.no_speaker_notes,
        format_hint,
        source_name: if is_stdin_path(&args.input) {
            Some("stdin".to_string())
        } else {
            None
        },
        ..ConvertOptions::default()
    };

    let result = if is_stdin_path(&args.input) {
        let bytes = read_stdin_bytes()?;
        markdesk_core::convert_bytes(&bytes, None, &opts)?
    } else {
        markdesk_core::convert_file(&args.input, &opts)?
    };

    let rendered = if args.json {
        serde_json::to_string_pretty(&result).map_err(|e| MarkDeskError::Internal(e.to_string()))?
    } else if args.chunks && !result.chunks.is_empty() {
        format_chunks_text(&result.chunks)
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

fn run_batch(args: BatchArgs) -> Result<()> {
    if !args.input_dir.exists() {
        return Err(MarkDeskError::InvalidOption(format!(
            "Input directory does not exist: {}",
            args.input_dir.display()
        )));
    }
    if !args.input_dir.is_dir() {
        return Err(MarkDeskError::InvalidOption(format!(
            "Input path is not a directory: {}",
            args.input_dir.display()
        )));
    }
    if args.chunk_max_tokens == Some(0) {
        return Err(MarkDeskError::InvalidOption(
            "--chunk-max-tokens must be greater than 0".to_string(),
        ));
    }

    let opts = BatchOptions {
        convert: ConvertOptions {
            frontmatter: args.frontmatter,
            chunk_max_tokens: args.chunk_max_tokens,
            redact_pii: args.redact_pii,
            ..ConvertOptions::default()
        },
        recursive: !args.no_recursive,
        output_dir: args.output_dir,
        write_json: args.write_json,
        max_threads: args.threads,
        extensions_filter: parse_extensions_csv(args.ext.as_deref()),
    };

    let quiet = args.quiet;
    let redact_display = args.redact_pii;
    let stderr_lock = Mutex::new(());
    let report = markdesk_core::batch::convert_directory(&args.input_dir, &opts, |progress| {
        if quiet {
            return;
        }
        let _guard = stderr_lock.lock().ok();
        let status = if progress.succeeded { "OK " } else { "ERR" };
        let display_path = if redact_display {
            markdesk_core::postprocess::sanitize_display_text(
                &progress.current_file.display().to_string(),
            )
        } else {
            progress.current_file.display().to_string()
        };
        if let Some(err) = &progress.error {
            let display_err = if redact_display {
                markdesk_core::postprocess::sanitize_display_text(err)
            } else {
                err.clone()
            };
            eprintln!(
                "[{}/{}] {} {} ({})",
                progress.completed, progress.total, status, display_path, display_err
            );
        } else {
            eprintln!(
                "[{}/{}] {} {}",
                progress.completed, progress.total, status, display_path
            );
        }
    })?;

    let display_report = if args.redact_pii {
        markdesk_core::postprocess::sanitize_batch_report_for_display(&report)
    } else {
        report
    };

    if args.json {
        let json_text = serde_json::to_string_pretty(&display_report)
            .map_err(|e| MarkDeskError::Internal(e.to_string()))?;
        println!("{json_text}");
    } else {
        println!(
            "Processed {} files ({} succeeded, {} failed, {} skipped) | {} tokens | {} ms",
            display_report.total_files,
            display_report.succeeded,
            display_report.failed,
            display_report.skipped,
            display_report.total_tokens,
            display_report.elapsed_ms
        );
        for item in display_report.items.iter().filter(|i| !i.success) {
            if let Some(err) = &item.error {
                println!("  FAILED {}: {}", item.input_path.display(), err);
            }
        }
    }

    Ok(())
}

fn run_inspect(args: InspectArgs) -> Result<()> {
    let format_hint = parse_format_hint(args.format.as_deref())?;

    let info = if is_stdin_path(&args.input) {
        let bytes = read_stdin_bytes()?;
        let opts = ConvertOptions {
            format_hint,
            source_name: Some("stdin".to_string()),
            ..ConvertOptions::default()
        };
        let res = markdesk_core::convert_bytes(&bytes, None, &opts)?;
        InspectResult {
            format: res.format,
            metadata: res.metadata,
            estimated_tokens: res.token_count,
            warnings: res.warnings,
        }
    } else if format_hint.is_some() {
        let opts = ConvertOptions {
            format_hint,
            ..ConvertOptions::default()
        };
        let res = markdesk_core::convert_file(&args.input, &opts)?;
        InspectResult {
            format: res.format,
            metadata: res.metadata,
            estimated_tokens: res.token_count,
            warnings: res.warnings,
        }
    } else {
        markdesk_core::inspect_file(&args.input)?
    };

    if args.json {
        let text = serde_json::to_string_pretty(&info)
            .map_err(|e| MarkDeskError::Internal(e.to_string()))?;
        println!("{text}");
    } else {
        println!("{}", format_inspect_human(&info));
    }

    Ok(())
}

fn run_formats(args: FormatsArgs) -> Result<()> {
    let formats = markdesk_core::supported_formats();
    if args.json {
        let items: Vec<_> = formats
            .iter()
            .map(|fmt| {
                json!({
                    "format": fmt.as_str(),
                    "display_name": fmt.display_name(),
                    "extensions": fmt.extensions(),
                    "mime_type": fmt.mime_type(),
                })
            })
            .collect();
        let text = serde_json::to_string_pretty(&items)
            .map_err(|e| MarkDeskError::Internal(e.to_string()))?;
        println!("{text}");
    } else {
        println!("{:<8} {:<36} {:<18} MIME", "FORMAT", "NAME", "EXTENSIONS");
        println!("{}", "-".repeat(92));
        for fmt in formats {
            println!(
                "{:<8} {:<36} {:<18} {}",
                fmt.as_str(),
                fmt.display_name(),
                fmt.extensions().join(", "),
                fmt.mime_type()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_args_dispatches_to_gui() {
        let cli = Cli::try_parse_from(["markdesk"]).unwrap();
        assert!(cli.command.is_none());
    }

    #[test]
    fn gui_subcommand_accepts_files() {
        let cli = Cli::try_parse_from(["markdesk", "gui", "a.pdf", "b.docx"]).unwrap();
        match cli.command {
            Some(Commands::Gui(args)) => {
                assert_eq!(
                    args.files,
                    vec![PathBuf::from("a.pdf"), PathBuf::from("b.docx")]
                );
            }
            other => panic!("expected Gui, got {other:?}"),
        }
    }

    #[test]
    fn convert_parses_all_flags_and_stdin() {
        let cli = Cli::try_parse_from([
            "markdesk",
            "convert",
            "-",
            "-o",
            "out.json",
            "--json",
            "--frontmatter",
            "--redact-pii",
            "--chunks",
            "--chunk-max-tokens",
            "256",
            "--chunk-overlap",
            "32",
            "--no-tables",
            "--no-speaker-notes",
            "--format",
            "html",
        ])
        .unwrap();

        match cli.command {
            Some(Commands::Convert(args)) => {
                assert!(is_stdin_path(&args.input));
                assert_eq!(args.output, Some(PathBuf::from("out.json")));
                assert!(args.json);
                assert!(args.frontmatter);
                assert!(args.redact_pii);
                assert!(args.chunks);
                assert_eq!(args.chunk_max_tokens, Some(256));
                assert_eq!(args.chunk_overlap, 32);
                assert!(args.no_tables);
                assert!(args.no_speaker_notes);
                assert_eq!(args.format.as_deref(), Some("html"));
            }
            other => panic!("expected Convert, got {other:?}"),
        }
    }

    #[test]
    fn batch_parses_all_flags() {
        let cli = Cli::try_parse_from([
            "markdesk",
            "batch",
            "./docs",
            "-o",
            "./out",
            "--no-recursive",
            "--json",
            "--write-json",
            "--frontmatter",
            "--redact-pii",
            "--chunk-max-tokens",
            "400",
            "--threads",
            "4",
            "--ext",
            "pdf,docx,xlsx",
            "--quiet",
        ])
        .unwrap();

        match cli.command {
            Some(Commands::Batch(args)) => {
                assert_eq!(args.input_dir, PathBuf::from("./docs"));
                assert_eq!(args.output_dir, Some(PathBuf::from("./out")));
                assert!(args.no_recursive);
                assert!(args.json);
                assert!(args.write_json);
                assert!(args.frontmatter);
                assert!(args.redact_pii);
                assert_eq!(args.chunk_max_tokens, Some(400));
                assert_eq!(args.threads, Some(4));
                assert_eq!(
                    parse_extensions_csv(args.ext.as_deref()),
                    Some(vec![
                        "pdf".to_string(),
                        "docx".to_string(),
                        "xlsx".to_string()
                    ])
                );
                assert!(args.quiet);
            }
            other => panic!("expected Batch, got {other:?}"),
        }
    }

    #[test]
    fn inspect_parses_stdin_and_flags() {
        let cli =
            Cli::try_parse_from(["markdesk", "inspect", "-", "--json", "--format", "pdf"]).unwrap();

        match cli.command {
            Some(Commands::Inspect(args)) => {
                assert!(is_stdin_path(&args.input));
                assert!(args.json);
                assert_eq!(args.format.as_deref(), Some("pdf"));
            }
            other => panic!("expected Inspect, got {other:?}"),
        }
    }

    #[test]
    fn mcp_and_formats_subcommands_parse() {
        let mcp = Cli::try_parse_from(["markdesk", "mcp"]).unwrap();
        assert!(matches!(mcp.command, Some(Commands::Mcp)));

        let fmts = Cli::try_parse_from(["markdesk", "formats", "--json"]).unwrap();
        match fmts.command {
            Some(Commands::Formats(args)) => assert!(args.json),
            other => panic!("expected Formats, got {other:?}"),
        }
    }

    #[test]
    fn parse_format_hint_validates_input() {
        assert_eq!(parse_format_hint(None).unwrap(), None);
        assert_eq!(parse_format_hint(Some("PDF")).unwrap(), Some(Format::Pdf));
        assert_eq!(
            parse_format_hint(Some(".docx")).unwrap(),
            Some(Format::Docx)
        );
        assert!(parse_format_hint(Some("not-a-format")).is_err());
    }
}
