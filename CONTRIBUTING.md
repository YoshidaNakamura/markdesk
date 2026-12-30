# Contributing to MarkDesk

Thank you for your interest in contributing to **MarkDesk**! Whether you are fixing a parser edge case, adding a new document format, refining the Desktop GUI, or improving documentation, we welcome your contributions.

Before contributing, please review our [Code of Conduct](CODE_OF_CONDUCT.md) and keep MarkDesk's core architectural principles in mind:

1. **Pure Rust, Zero External Runtimes**: No Python, Pandoc, LibreOffice, or C/C++ shared library requirements for document parsing.
2. **100% Offline & Private by Default**: No telemetry, no outbound network requests, and all parsing + PII redaction execute locally in memory.
3. **Graceful Failure on Untrusted Files**: Corrupted, truncated, or malformed documents must return a clean `MarkDeskError`, never panic.
4. **Cross-Platform Parity**: Everything must build and pass CI on Linux (`ubuntu-latest`), macOS (`macos-latest`), and Windows (`windows-latest`).

---

## Development Setup

### Prerequisites

- **Rust Toolchain**: Stable **Rust >= 1.95** (MSRV is declared in `Cargo.toml`):
  ```bash
  rustup update stable
  rustup component add rustfmt clippy
  ```
- **Linux (Ubuntu / Debian)** GUI development headers:
  ```bash
  sudo apt-get update && sudo apt-get install -y \
    pkg-config \
    libgtk-3-dev \
    libxcb-render0-dev \
    libxcb-shape0-dev \
    libxcb-xfixes0-dev \
    libxkbcommon-dev \
    libfontconfig1-dev
  ```
- **macOS**: Xcode Command Line Tools (`xcode-select --install`).
- **Windows**: Visual Studio Build Tools with the **Desktop development with C++** workload (MSVC linker).

### Clone & Verify Locally

```bash
git clone https://github.com/YoshidaNakamura/markdesk.git
cd markdesk
cargo test --workspace
```

---

## Workspace Architecture

MarkDesk is a 3-crate Cargo workspace designed to keep core parsing logic cleanly decoupled from the CLI, GUI, and MCP transport:

```text
markdesk/
├── Cargo.toml                         # Workspace config, shared deps, LTO/strip release profile
├── crates/
│   ├── markdesk-core/                 # Pure-Rust conversion engine (library)
│   │   └── src/
│   │       ├── lib.rs                 # Public API: convert_file, convert_bytes, inspect_file
│   │       ├── types.rs               # Format enum, ConvertOptions, ConversionResult, RagChunk, PiiReport
│   │       ├── error.rs               # MarkDeskError enum & Result alias
│   │       ├── detect.rs              # Magic-byte + ZIP container + extension format detection
│   │       ├── postprocess.rs         # Markdown normalization, token estimator, PII redaction, RAG chunking, YAML frontmatter
│   │       ├── batch.rs               # Parallel directory traversal & Rayon conversion runner
│   │       └── formats/               # Per-format pure-Rust parsers & shared XML/table helpers
│   │           ├── mod.rs             # parse_by_format() dispatch, table & XML helpers
│   │           ├── docx.rs            # OOXML Word (.docx)
│   │           ├── xlsx.rs            # Spreadsheets (.xlsx, .xls, .xlsb, .ods) via calamine
│   │           ├── pptx.rs            # PowerPoint (.pptx) slides & speaker notes
│   │           ├── pdf.rs             # PDF (.pdf) via pdf_oxide
│   │           ├── odt.rs             # OpenDocument Text (.odt)
│   │           ├── epub.rs            # EPUB e-books (.epub)
│   │           ├── html.rs            # HTML (.html, .htm, .xhtml) via scraper
│   │           └── csv_tsv.rs         # Delimited tables (.csv, .tsv) via csv
│   ├── markdesk-mcp/                  # Lightweight JSON-RPC 2.0 stdio MCP server (library)
│   │   └── src/
│   │       ├── lib.rs                 # Protocol handshake, newline-delimited JSON-RPC loop
│   │       └── tools.rs               # Tool schemas & handlers (convert_document, inspect_document, batch_convert, list_supported_formats)
│   └── markdesk-app/                  # Unified `markdesk` binary (GUI + CLI + MCP entry point)
│       ├── assets/fonts/              # Embedded SIL OFL Unicode fonts (Noto Sans, JetBrains Mono)
│       ├── src/
│       │   ├── main.rs                # No-arg GUI launch vs CLI subcommand dispatch
│       │   ├── cli.rs                 # clap argument definitions & subcommand handlers
│       │   └── gui/                   # Native eframe/egui workbench (mod.rs, state.rs, theme.rs, views.rs)
│       └── tests/
│           └── e2e_integration.rs     # End-to-end CLI & MCP integration tests
└── benches/
    ├── generate_fixtures.py           # Deterministic stdlib-only multilingual fixture generator
    └── compare_markitdown.py          # Reproducible MarkDesk vs Python markitdown benchmark suite
```

---

## Adding a New Format Parser

To add support for a new pure-Rust document format (for example, `.rtf` or `.eml`):

1. **Register the `Format` variant** in `crates/markdesk-core/src/types.rs`:
   - Add the variant to `Format`, `Format::ALL_SUPPORTED`, `as_str()`, `display_name()`, `extensions()`, `mime_type()`, and `FromStr`.
   - Update `supported_formats_non_empty` in `crates/markdesk-core/src/lib.rs` and MCP format count assertions in `crates/markdesk-mcp/src/lib.rs`.
2. **Add format detection** in `crates/markdesk-core/src/detect.rs`:
   - Implement leading magic-byte or container detection in `detect_from_magic()` (so extensionless stdin/bytes work reliably), plus unit tests.
3. **Implement the parser** in `crates/markdesk-core/src/formats/<format>.rs`:
   - Expose `pub fn parse(bytes: &[u8], options: &ConvertOptions) -> Result<ParsedDocument>`.
   - Reuse shared helpers in `crates/markdesk-core/src/formats/mod.rs` (`decode_text`, `render_markdown_table`, `format_inline_styled`, ZIP/XML utilities).
   - Wire the module and dispatch arm into `crates/markdesk-core/src/formats/mod.rs`.
4. **Add comprehensive tests**:
   - Unit tests for valid documents (including Unicode/Vietnamese text, tables, and metadata extraction).
   - Resilience tests confirming truncated/corrupted bytes return `Err(MarkDeskError::...)` without panicking.
   - End-to-end CLI and MCP coverage in `crates/markdesk-app/tests/e2e_integration.rs`.
5. **Update fixtures & docs**:
   - Optionally add a deterministic sample + corrupted fixture to `benches/generate_fixtures.py`.
   - Update the supported formats table in `README.md`.

---

## Running Checks, Tests & Benchmarks

CI enforces formatting, Clippy with `-D warnings`, and the full workspace test suite across Linux, macOS, and Windows. Run these locally before opening a PR:

```bash
# 1. Check formatting
cargo fmt --all -- --check

# 2. Run Clippy across all crates and test targets
cargo clippy --workspace --all-targets -- -D warnings

# 3. Run all unit and integration tests
cargo test --workspace
```

### Running Benchmarks Locally

The benchmark harness uses only the Python 3 standard library (and automatically compares against Python `markitdown` if installed in your environment):

```bash
# Build the stripped LTO release binary
cargo build --release

# Generate deterministic multilingual test fixtures (writes to benches/fixtures/)
python3 benches/generate_fixtures.py

# Run 10 timed iterations + corrupted-file panic resilience checks
python3 benches/compare_markitdown.py \
  --markdesk-bin target/release/markdesk \
  --iterations 10
```

---

## Pull Request Process

1. Fork the repository and create a topic branch off `main` (e.g. `feat/rtf-parser` or `fix/pdf-table-wrapping`).
2. Keep pull requests focused on a single feature or fix.
3. Avoid platform-specific path separators (`/` vs `\`) in code and tests — use `std::path::Path` / `PathBuf` and normalize paths when asserting output across OSes.
4. Fill out the [Pull Request template](.github/PULL_REQUEST_TEMPLATE.md) and confirm all CI checks pass green.

Thank you for helping make offline document-to-Markdown conversion faster and safer for everyone!
