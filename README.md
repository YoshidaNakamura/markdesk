<div align="center">

<h1>MarkDesk</h1>

<p>
  <strong>Pure-Rust Office &amp; PDF to AI/RAG Markdown Workbench — Native Desktop GUI, Parallel CLI, and MCP Server in a Single Offline Binary.</strong>
</p>

<p>
  <a href="https://github.com/YoshidaNakamura/markdesk/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/YoshidaNakamura/markdesk/ci.yml?branch=main&label=CI" alt="CI Status" /></a>
  <a href="https://github.com/YoshidaNakamura/markdesk/releases"><img src="https://img.shields.io/github/v/release/YoshidaNakamura/markdesk?include_prereleases" alt="Latest Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT" /></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/rust-%E2%89%A51.95-orange.svg?logo=rust" alt="Rust >= 1.95" /></a>
</p>

<p>
  <a href="#features">Features</a> &middot;
  <a href="#installation">Install</a> &middot;
  <a href="#quick-start">Quick Start</a> &middot;
  <a href="#mcp-server-in-30-seconds">MCP</a> &middot;
  <a href="#benchmarks">Benchmarks</a> &middot;
  <a href="#building-from-source">Building</a>
</p>

</div>

<p align="center">
  <img src="docs/assets/markdesk-gui-dark.png" alt="MarkDesk Desktop GUI showing Vietnamese DOCX conversion with YAML frontmatter, RAG chunks, and live split Markdown preview" width="100%" />
</p>

**MarkDesk** converts Office documents, PDFs, e-books, spreadsheets, and web pages into clean, AI/RAG-ready Markdown or structured JSON — **100% offline**, with **zero Python, Pandoc, or LibreOffice dependencies**.

- **CLI, MCP, and Desktop GUI**: Launch `markdesk` with no arguments for the **native drag-and-drop Desktop GUI** (`eframe`/`egui`), invoke subcommands for a **parallel multi-threaded CLI** (`rayon`), or run `markdesk mcp` as a **stdio MCP Server**. The published **`v0.1.1`** Windows zip ships a single `markdesk.exe`. A console-free `markdesk-gui.exe` is part of the unpublished **`v0.2.0`** candidate.
- **Built for AI & RAG Pipelines**: Prepends structured YAML frontmatter, estimates token budgets instantly, splits heading-aware RAG chunks with optional overlap, and runs **offline PII redaction** locally in memory before documents ever touch a cloud LLM.
- **First-Class Vietnamese & Unicode/CJK Support**: Uses pure-Rust `pdf_oxide` for natural reading-order PDF extraction and embeds SIL OFL Unicode fonts (`Noto Sans` & `JetBrains Mono`) in the desktop workbench so Vietnamese diacritics render cleanly across Windows, macOS, and Linux.
- **Compact & Self-Contained**: **22.16 MiB** (`23,234,464` bytes, LTO + stripped release binary on `x86_64-unknown-linux-gnu`) containing the Desktop GUI, embedded fonts, pure-Rust parsers for 12 formats, parallel CLI, and MCP Server with zero external runtimes.

---

<a id="features"></a>
## Why MarkDesk?

| Feature | MarkDesk (Rust) | `microsoft/markitdown` (Python) | `pandoc` (Haskell) |
| :--- | :---: | :---: | :---: |
| **Single self-contained binary** | Yes (zero runtime deps) | No (Python + pip packages) | Partial (external tools for PDF) |
| **100% Offline by default** | Yes | Yes (without LLM plugins) | Yes |
| **Native Desktop GUI (drag & drop)** | Yes (`eframe`/`egui`) | No | No |
| **Multi-threaded batch conversion** | Yes (`rayon`) | Sequential | Single-file |
| **Built-in MCP Server** | Yes (`markdesk mcp`) | Separate package | No |
| **YAML frontmatter & token counter** | Built-in | No | Manual templates |
| **Heading-aware RAG chunking** | Built-in | No | No |
| **Offline PII redaction** | Built-in | No | No |
| **PPTX speaker notes** | Preserved | Preserved | Limited |
| **Vietnamese / Unicode PDF reading order** | Pure Rust (`pdf_oxide`) | `pdfminer.six` | External (`pdftotext`) |

---

## Use Cases

- **Private AI Coding & Chat**: Give Cursor, Claude Desktop, or Claude Code instant local access to PDFs, specs, spreadsheets, and slide decks via `markdesk mcp` — with `--redact-pii` scrubbing emails, phone numbers, card numbers, IDs, and API keys before content reaches a cloud model.
- **High-Throughput RAG Ingestion**: Batch-convert entire folders of mixed Office/PDF files into heading-aware, token-bounded Markdown or JSON chunks at **2,855+ files/sec** across all CPU cores.
- **Everyday Document Workbench**: Drop a contract, quarterly report, or presentation into the native Desktop GUI to inspect token counts, preview rendered Markdown side by side, redact PII, and copy or export `.md` / `.json` in one click.

---

## Supported Formats

Formats are detected automatically using **magic bytes + ZIP container inspection + file extension fallback**, with graceful error handling on malformed inputs (zero panics).

| Format | Extensions | Highlights |
| :--- | :--- | :--- |
| **Word (OOXML)** | `.docx` | Headings, bold/italic, nested lists, tables, hyperlinks, footnotes |
| **Spreadsheets** | `.xlsx`, `.xls`, `.xlsb`, `.ods` | Per-sheet Markdown tables with row/column metadata via `calamine` |
| **PowerPoint** | `.pptx` | Ordered slides, titles, bullet lists, tables, and **speaker notes** |
| **PDF** | `.pdf` | Pure-Rust `pdf_oxide` text, reading order, headings, Vietnamese & Unicode/CJK |
| **OpenDocument Text** | `.odt` | Headings, paragraphs, lists, and tables |
| **E-books** | `.epub` | Chapter-ordered extraction preserving document hierarchy |
| **HTML** | `.html`, `.htm`, `.xhtml` | Clean semantic Markdown with `<script>`, `<style>`, and `<nav>` stripped |
| **Delimited Data** | `.csv`, `.tsv`, `.tab` | Normalized Markdown tables |

---

## AI & RAG Workflow Features

MarkDesk includes deterministic, zero-network post-processing tailored for LLM prompts, knowledge bases, and vector databases:

- **YAML Frontmatter (`--frontmatter`)**: Prepends structured metadata (`format`, `source`, `title`, `author`, `language`, format-specific counts such as `pages`, `sheets`, or `slides`, `words`, `tokens`, `pii_redacted`, and `converted_at`).
- **Instant Token Counting**: Estimates BPE token budgets locally for English, Vietnamese diacritics, numbers, and CJK in the GUI status bar, CLI output, and JSON payloads.
- **Heading-Aware RAG Chunking (`--chunks` / `--chunk-max-tokens` / `--chunk-overlap`)**: Splits long documents along Markdown heading boundaries (`#`–`######`) under a configurable token ceiling while keeping fenced code blocks intact and recording `heading_path`, `char_start`, and `char_end`.
- **Offline PII Redaction (`--redact-pii`)**: Locally redacts API keys & secrets (`[REDACTED_SECRET]`), email addresses (`[REDACTED_EMAIL]`), Luhn-validated credit card numbers (`[REDACTED_CARD]`), labelled Vietnamese CCCD/CMND values and US SSNs (`[REDACTED_ID]`), IPv4 addresses (`[REDACTED_IP]`), and international/Vietnamese/US phone numbers (`[REDACTED_PHONE]`). Redaction covers the Markdown body, free-text metadata, and parser warnings. It is regex/Luhn based, not a certified DLP control: bare 9- or 12-digit numbers, a generic `ID` label, and `Invoice ID` are not treated as CCCD/CMND unless an explicit CCCD/CMND/national-ID label, named table column, or previously confirmed ID in the same document identifies them. `inspect` / `inspect_document` do not redact.

---

<a id="installation"></a>
## Installation

### 1-Line Install (after `v0.2.0` is published)

**macOS & Linux:**

```bash
curl -fsSL https://raw.githubusercontent.com/YoshidaNakamura/markdesk/main/packaging/install.sh | sh
```

**Windows (PowerShell):**

```powershell
irm https://raw.githubusercontent.com/YoshidaNakamura/markdesk/main/packaging/install.ps1 | iex
```

> **Note**: The one-line install scripts and native desktop packages (`.dmg`, `.deb`) are part of the unpublished **`v0.2.0`** candidate. Until that version is published, use the current GitHub Releases or Cargo below.

### Pre-built Releases (current published `v0.1.1`)

The latest published release is **`v0.1.1`**. Its GitHub assets are portable archives plus `SHA256SUMS.txt` only: no `.dmg`, no `.deb`, and the Windows zip contains `markdesk.exe` alone.

Download the current package for your platform from [GitHub Releases](https://github.com/YoshidaNakamura/markdesk/releases):

| Platform | Target | Published `v0.1.1` assets |
| :--- | :--- | :--- |
| **macOS (Apple Silicon)** | `aarch64-apple-darwin` | `.tar.gz` |
| **macOS (Intel)** | `x86_64-apple-darwin` | `.tar.gz` |
| **Linux (x86_64)** | `x86_64-unknown-linux-gnu` | `.tar.gz` |
| **Windows (x86_64)** | `x86_64-pc-windows-msvc` | `.zip` with `markdesk.exe` |

The unpublished **`v0.2.0`** candidate adds `.dmg` / `.deb` packages and a Windows zip that contains both `markdesk.exe` and `markdesk-gui.exe`. Those artifacts are not on the current GitHub Release.

Verify release downloads against the published `SHA256SUMS.txt`:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

### From Source (Cargo)

Requires **Rust >= 1.95** (`rustup update stable`):

```bash
cargo install --git https://github.com/YoshidaNakamura/markdesk markdesk-app
```

> **Linux build prerequisites**: Install GTK/XCB/fontconfig development headers before compiling (see [Building from Source](#building-from-source)).

---

<a id="quick-start"></a>
## Quick Start

### 1. Desktop GUI

Double-click `markdesk` or launch it from a terminal with no arguments (or pass files to preload via `markdesk gui <files...>`). Published **`v0.1.1`** Windows builds use `markdesk.exe` for both CLI and GUI. The unpublished **`v0.2.0`** candidate also ships console-free `markdesk-gui.exe` for a desktop shortcut that does not open a console:

```bash
markdesk
# Unpublished v0.2.0 Windows candidate shortcut target:
# markdesk-gui.exe
```

- Drag and drop single files, multiple files, or entire folders into the workbench.
- Switch between **Split View**, **Raw Markdown**, **Rendered**, **RAG Chunks**, and **Metadata & JSON**.
- Toggle **Frontmatter**, **Redact PII**, **Chunk Token Budget**, and **Dark/Light Mode**, then copy with one click or export `.md` / `.json`.

### 2. Command-Line Interface (CLI)

#### Convert a single document

```bash
# Print Markdown to stdout
markdesk convert report.docx

# Write to a file with YAML frontmatter and offline PII redaction
markdesk convert contract.pdf -o contract.md --frontmatter --redact-pii

# Output structured JSON with heading-aware RAG chunks
markdesk convert handbook.epub --chunk-tokens 512 --chunk-overlap 32 --json

# Pipe from stdin (specify input format when magic bytes aren't self-describing)
cat article.html | markdesk convert - --format html
```

#### Batch-convert a folder in parallel

```bash
# Recursively convert all supported documents across all CPU cores
markdesk batch ./documents --output-dir ./markdown

# Filter extensions and write JSON files with PII redaction enabled
markdesk batch ./documents --output-dir ./rag-json --ext pdf,docx,pptx --write-json --redact-pii
```

#### Inspect metadata & token budget

```bash
# Human-readable summary (format, size, pages/sheets/slides, words, estimated tokens)
markdesk inspect quarterly-deck.pptx

# Machine-readable JSON summary (or list all supported formats)
markdesk inspect quarterly-deck.pptx --json
markdesk formats --json
```

---

<a id="mcp-server-in-30-seconds"></a>
## MCP Server in 30 Seconds

MarkDesk ships with a zero-dependency **Model Context Protocol (MCP)** server over `stdio` (JSON-RPC 2.0, supporting protocol versions `2025-03-26` and `2024-11-05`).

```bash
markdesk mcp
```

### Cursor

Add MarkDesk to `.cursor/mcp.json` (project) or `~/.cursor/mcp.json` (global):

```json
{
  "mcpServers": {
    "markdesk": {
      "command": "markdesk",
      "args": ["mcp"]
    }
  }
}
```

### Claude Desktop

Add MarkDesk to `claude_desktop_config.json` (`~/Library/Application Support/Claude/claude_desktop_config.json` on macOS, `%APPDATA%\Claude\claude_desktop_config.json` on Windows):

```json
{
  "mcpServers": {
    "markdesk": {
      "command": "markdesk",
      "args": ["mcp"]
    }
  }
}
```

### Claude Code

Register with one command (or check a `.mcp.json` file into your project root):

```bash
claude mcp add markdesk -- markdesk mcp
```

### Available MCP Tools

| Tool | Key Arguments | Description |
| :--- | :--- | :--- |
| `convert_document` | `path`, `frontmatter`, `redact_pii`, `chunk_max_tokens`, `chunk_overlap`, `preserve_tables`, `include_speaker_notes`, `format` (`markdown` \| `json`) | Converts a local document to Markdown or structured JSON with optional frontmatter, RAG chunks, and offline PII redaction. |
| `inspect_document` | `path` | Detects format and returns structural metadata, word count, estimated token count, and warnings without full export. |
| `batch_convert` | `input_dir`, `output_dir`, `recursive`, `frontmatter`, `redact_pii`, `chunk_max_tokens`, `write_json`, `extensions` | Recursively converts supported documents in a directory in parallel using Rayon and returns per-file status and summaries. |
| `list_supported_formats` | *(none)* | Returns all 12 supported formats with display names, extensions, and MIME types. |

---

<a id="benchmarks"></a>
## Benchmarks

These figures were measured for **`markdesk 0.1.0`** on `Linux x86_64` (4 CPUs), **10 timed iterations** (+ 1 warmup), comparing the stripped LTO release binary against Microsoft Python `markitdown 0.1.10` (`markitdown[all]`). They have **not** been remeasured for the unpublished `v0.2.0` candidate:

<p align="center">
  <img src="docs/assets/benchmark-chart.svg" alt="Benchmark chart comparing MarkDesk (Rust) against Python markitdown 0.1.10: 486.5x faster cold startup, 2,746x batch throughput, and 80x to 362x faster per-format conversion" width="100%" />
</p>

### Cold Startup & Parallel Batch Throughput

| Workload | MarkDesk (Rust) | Python `markitdown 0.1.10` | Speedup |
| :--- | :---: | :---: | :---: |
| **Cold startup (`--version`)** | **1.57 ms** | 765.69 ms | **486.5×** |
| **Cold startup (`--help`)** | **1.61 ms** | 796.55 ms | **495.4×** |
| **Batch directory (45 files, 187 KB)** | **15.76 ms** (`2,855.9 files/sec`) | 38,496.95 ms (`1.04 files/sec`, 40/45 ok) | **2,746.0×** |

<details>
<summary><strong>Per-Format Conversion Latency Table &amp; Reproduction Steps</strong></summary>

#### Per-Format Conversion Latency (Median of 10 runs)

| Format | Input Size | MarkDesk (ms) | `markitdown` (ms) | Speedup |
| :--- | ---: | ---: | ---: | ---: |
| **`.docx`** | 4.3 KB | **2.35** | 851.30 | **362.4×** |
| **`.xlsx`** | 4.4 KB | **2.41** | 847.60 | **351.6×** |
| **`.pptx`** | 11.8 KB | **2.68** | 841.04 | **313.4×** |
| **`.pdf`** | 7.2 KB | **11.04** | 883.74 | **80.0×** |
| **`.odt`** | 2.4 KB | **2.33** | N/A (unsupported) | — |
| **`.epub`** | 3.2 KB | **3.23** | 852.97 | **264.3×** |
| **`.html`** | 2.7 KB | **2.33** | 844.35 | **361.6×** |
| **`.csv`** | 0.7 KB | **2.39** | 847.12 | **354.1×** |
| **`.tsv`** | 0.6 KB | **2.53** | 840.38 | **332.4×** |

All 4 corrupted-file resilience checks (`empty.xlsx`, `invalid.pdf`, `malformed.html`, `truncated.docx`) passed cleanly with zero panics.

#### Reproduce Locally

```bash
# Build the optimized release binary
cargo build --release

# Generate deterministic multilingual fixtures in benches/fixtures/
python3 benches/generate_fixtures.py

# Run the comparison suite (automatically compares against `markitdown` if installed)
python3 benches/compare_markitdown.py \
  --markdesk-bin target/release/markdesk \
  --iterations 10
```

</details>

---

## Roadmap

- **`v0.1.x`** *(Released)* — Pure-Rust conversion engine (12 formats), YAML frontmatter, token estimation, heading-aware RAG chunking, offline PII redaction, Desktop GUI (`eframe`/`egui`), parallel CLI, stdio MCP server, and cross-platform portable releases.
- **`v0.2.0`** *(Unpublished candidate)* — Native desktop bundles (`.dmg`, `.deb`), 1-line shell/PowerShell installers (`install.sh` / `install.ps1`), GUI polish & ergonomics, and open-source community health files. This version is not published yet.
- **`v0.3.0`** *(Planned)* — Optional offline OCR backend for scanned PDFs, additional document formats (e.g., `.rtf`, `.eml`/`.msg`), and deeper table/layout fidelity.

---

## Workspace Architecture

```text
markdesk/
├── Cargo.toml                  # Workspace root & size-optimized release profile (LTO, strip)
├── CHANGELOG.md                # Version history & release notes
├── crates/
│   ├── markdesk-core/          # Pure-Rust format detection, parsers, RAG post-processing, rayon batch
│   ├── markdesk-mcp/           # Lightweight stdio JSON-RPC 2.0 MCP server
│   └── markdesk-app/           # `markdesk` CLI/MCP/GUI binary plus console-free `markdesk-gui`
│       └── tests/              # End-to-end CLI & MCP integration tests (`e2e_integration.rs`)
├── benches/                    # Deterministic fixture generator & markitdown benchmark suite
└── .github/workflows/          # Cross-platform CI and tag-driven multi-OS release builds
```

---

<a id="building-from-source"></a>
## Building from Source

### Prerequisites

- **Rust**: Stable toolchain **>= 1.95** via [rustup](https://rustup.rs/) (`rustup update stable`).
- **Linux (Ubuntu/Debian)** GUI system libraries:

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

### Build, Lint, and Test

```bash
# Format check
cargo fmt --all -- --check

# Clippy lints (CI enforces zero warnings)
cargo clippy --workspace --all-targets -- -D warnings

# Run all unit & integration tests
cargo test --workspace

# Build optimized release binary
cargo build --release
```

---

## Notes & Known Limitations

- **Windows SmartScreen, GUI binary & CRT**: The published **`v0.1.1`** Windows asset is an unsigned portable `.zip` containing `markdesk.exe` only. Double-clicking it opens a console alongside the GUI. On first launch, Windows Defender SmartScreen may show a warning — choose **More info → Run anyway**. That published build needs the Microsoft Visual C++ Redistributable (`VCRUNTIME140.dll`) on clean Windows installs. The unpublished **`v0.2.0`** candidate zip adds console-free `markdesk-gui.exe` and links the MSVC CRT statically (`+crt-static`).
- **macOS Gatekeeper & Minimum OS**: Published **`v0.1.1`** macOS assets are unsigned/un-notarized `.tar.gz` binaries and require **macOS 11+**. Browser downloads carry `com.apple.quarantine`. If Gatekeeper blocks launch, use **System Settings → Privacy & Security → Open Anyway**, or Control-click the binary and choose **Open**. The unpublished **`v0.2.0`** candidate also builds `.dmg` / `.app` bundles; those are not on the current GitHub Release. MarkDesk does **not** clear quarantine automatically.
- **Linux Runtime Dependencies**: Pre-built Linux binaries are compiled on Ubuntu 22.04 (**glibc ≥ 2.35**, compatible with Ubuntu 22.04/24.04/26.04 and Debian 12/13). CLI and MCP modes only require standard C/math libraries (`libc`, `libm`, `libgcc_s`). The Desktop GUI needs GTK 3, OpenGL, `libxkbcommon`, and `libxkbcommon-x11` on X11 sessions. Native file dialogs, including Export All, need `xdg-desktop-portal` and a desktop backend such as `xdg-desktop-portal-gtk`. The unpublished **`v0.2.0`** Debian package lists those GUI libraries in `Recommends`.
- **Scanned / Image-Only PDFs**: MarkDesk extracts embedded text streams directly without OCR; scanned image-only PDFs will produce empty or minimal text until processed with an external OCR tool.
- **Encrypted / Password-Protected Files**: Password-protected Office documents and encrypted PDFs are not supported and return a clean error.
- **CJK Display in Desktop GUI**: Embedded GUI fonts (`Noto Sans` & `JetBrains Mono`) provide full Vietnamese and Latin coverage without bundling a large CJK font. CJK documents are extracted accurately in CLI, Markdown, and JSON outputs, though CJK glyphs may appear as placeholder boxes inside the Desktop GUI preview pane.

---

## Contributing, Security & License

- **Contributing**: Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md) for the workspace map, adding new format parsers, and running tests/benchmarks.
- **Code of Conduct**: Participation is governed by the [Contributor Covenant v2.1](CODE_OF_CONDUCT.md).
- **Security**: MarkDesk is 100% offline with zero telemetry. See [SECURITY.md](SECURITY.md) for the current reporting process. GitHub private vulnerability reporting is not enabled yet.
- **License**: Open-source software licensed under the [MIT License](LICENSE). Copyright (c) 2026 Duc Minh Nguyen.
