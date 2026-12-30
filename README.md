# MarkDesk

**Pure-Rust Office & PDF to Markdown Workbench — Native Desktop GUI, Parallel CLI, and MCP Server in a Single Offline Binary.**

[![CI](https://img.shields.io/github/actions/workflow/status/YoshidaNakamura/markdesk/ci.yml?branch=main&label=CI)](https://github.com/YoshidaNakamura/markdesk/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/YoshidaNakamura/markdesk?include_prereleases)](https://github.com/YoshidaNakamura/markdesk/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-stable-orange.svg?logo=rust)](https://www.rust-lang.org/)

MarkDesk converts Office documents, PDFs, e-books, spreadsheets, and web pages into clean, AI/RAG-ready Markdown or JSON — completely offline, with **zero Python, Pandoc, or LibreOffice dependencies**.

- **3-in-1 Single Binary (`markdesk`)**: Launch with no arguments for the **native drag-and-drop Desktop GUI**, run subcommands for a **multi-threaded CLI**, or run `markdesk mcp` as a **stdio MCP Server** for Cursor, Claude Desktop, and Claude Code.
- **Built for AI & RAG Pipelines**: Generates YAML frontmatter, computes instant token counts, splits heading-aware RAG chunks, and offers **offline PII redaction** (emails, phone numbers, card numbers, API keys) before documents ever touch an LLM.
- **First-Class Vietnamese & Unicode/CJK Support**: Uses pure-Rust `pdf_oxide` for natural reading-order PDF extraction and ships Unicode fonts in the desktop workbench so diacritics render cleanly across Windows, macOS, and Linux.
- **Compact & Self-Contained**: **22.16 MiB** (`23,234,464` bytes, LTO + stripped release binary on `x86_64-unknown-linux-gnu`) bundling the native Desktop GUI, embedded Vietnamese Unicode fonts (`Noto Sans` & `JetBrains Mono`), pure-Rust PDF/Office parsers, parallel CLI, and MCP Server with zero external runtimes.

<p align="center">
  <img src="docs/assets/markdesk-gui-dark.png" alt="MarkDesk Desktop GUI showing Vietnamese DOCX conversion with YAML frontmatter, RAG chunks, and live split Markdown preview" width="100%" />
</p>

---

## Why MarkDesk?

| Feature | MarkDesk (Rust) | `microsoft/markitdown` (Python) | `pandoc` (Haskell) |
| :--- | :---: | :---: | :---: |
| **Single static-friendly binary** | Yes (zero runtime deps) | No (Python + pip packages) | Partial (external tools for PDF) |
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

## Supported Formats

Formats are detected automatically using **magic bytes + file extension** fallback, with safe handling for malformed inputs.

| Format | Extensions | Highlights |
| :--- | :--- | :--- |
| **Word (OOXML)** | `.docx` | Headings, bold/italic, nested lists, tables, hyperlinks, footnotes |
| **Spreadsheets** | `.xlsx`, `.xls`, `.xlsb`, `.ods` | Per-sheet Markdown tables with row/column metadata via `calamine` |
| **PowerPoint** | `.pptx` | Ordered slides, titles, bullet lists, tables, and **speaker notes** |
| **PDF** | `.pdf` | Pure-Rust `pdf_oxide` text, reading order, headings, Vietnamese & Unicode/CJK |
| **OpenDocument Text** | `.odt` | Headings, paragraphs, lists, and tables |
| **E-books** | `.epub` | Chapter-ordered extraction preserving document hierarchy |
| **HTML** | `.html`, `.htm` | Clean semantic Markdown with `<script>`, `<style>`, and `<nav>` stripped |
| **Delimited Data** | `.csv`, `.tsv` | Normalized Markdown tables |

---

## AI & RAG Workflow Features

MarkDesk ships with built-in post-processing designed for LLM prompts, knowledge bases, and vector databases:

- **YAML Frontmatter**: Prepends structured metadata (`format`, `source`, `title`, `author`, `language`, format-specific counts such as `pages`, `sheets`, or `slides`, `words`, `tokens`, `pii_redacted`, and `converted_at`).
- **Instant Token Counting**: Estimates token budgets immediately in both the GUI status bar and CLI/JSON outputs so you know whether a document fits your context window.
- **Heading-Aware Chunking**: Splits long documents along Markdown heading boundaries (`#`–`######`) under a configurable token ceiling, preserving section context for RAG embeddings.
- **Offline PII Redaction**: Strips emails, phone numbers, credit card numbers, and common API keys/tokens locally in memory before you copy Markdown into cloud LLMs.

---

## Installation

### Pre-built Binaries (Recommended)

Download the latest archive for your platform from the [GitHub Releases](https://github.com/YoshidaNakamura/markdesk/releases) page:

| Platform | Target | Archive |
| :--- | :--- | :--- |
| **Linux (x86_64)** | `x86_64-unknown-linux-gnu` | `markdesk-<version>-x86_64-unknown-linux-gnu.tar.gz` |
| **macOS (Apple Silicon)** | `aarch64-apple-darwin` | `markdesk-<version>-aarch64-apple-darwin.tar.gz` |
| **macOS (Intel)** | `x86_64-apple-darwin` | `markdesk-<version>-x86_64-apple-darwin.tar.gz` |
| **Windows (x86_64)** | `x86_64-pc-windows-msvc` | `markdesk-<version>-x86_64-pc-windows-msvc.zip` |

Verify downloads against the published `SHA256SUMS.txt`:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

Extract the binary and place `markdesk` (or `markdesk.exe`) on your `PATH`.

### From Source (Cargo)

Requires **Rust >= 1.95** (`rustup update stable`):

```bash
# Install directly from GitHub
cargo install --git https://github.com/YoshidaNakamura/markdesk markdesk-app

# Or build from a local checkout
git clone https://github.com/YoshidaNakamura/markdesk.git
cd markdesk
cargo install --path crates/markdesk-app
```

> **Linux build prerequisites**: Install GTK/XCB/fontconfig development headers before compiling (see [Building from Source](#building-from-source)).

---

## Quick Start

### 1. Desktop GUI

Double-click the `markdesk` executable or run it with no arguments:

```bash
markdesk
```

- Drag and drop single files, multiple files, or entire folders into the window.
- Watch background conversion progress without blocking the UI.
- Switch between **Raw Markdown**, **Rendered Preview**, **RAG Chunks**, and **JSON Metadata** in the split pane.
- Toggle **YAML Frontmatter**, **Offline PII Redaction**, and **Dark/Light Mode**, then copy with one click or export `.md` / `.json`.

### 2. Command-Line Interface (CLI)

#### Convert a single document

```bash
# Print Markdown to stdout
markdesk convert report.docx

# Write to a file with YAML frontmatter and offline PII redaction
markdesk convert contract.pdf -o contract.md --frontmatter --redact-pii

# Output structured JSON with heading-aware RAG chunks
markdesk convert handbook.epub --chunk-tokens 512 --json

# Pipe from stdin (specify input format)
cat article.html | markdesk convert - --format html
```

#### Batch-convert a folder in parallel

```bash
# Recursively convert all supported documents using all CPU cores
markdesk batch ./documents --output-dir ./markdown

# Batch convert to JSON files with PII redaction enabled
markdesk batch ./documents --output-dir ./rag-json --write-json --redact-pii
```

#### Inspect document metadata & token budget

```bash
# Human-readable summary (format, size, pages/sheets/slides, words, estimated tokens)
markdesk inspect quarterly-deck.pptx

# Machine-readable JSON summary
markdesk inspect quarterly-deck.pptx --json
```

---

## MCP Server Integration

MarkDesk includes a lightweight, zero-dependency **Model Context Protocol (MCP)** server over `stdio` (JSON-RPC 2.0). Start it directly with:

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

Add MarkDesk to your `claude_desktop_config.json`:

- **macOS**: `~/Library/Application Support/Claude/claude_desktop_config.json`
- **Windows**: `%APPDATA%\Claude\claude_desktop_config.json`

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

Register MarkDesk via the CLI:

```bash
claude mcp add markdesk -- markdesk mcp
```

Or check a `.mcp.json` file into your project root:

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

### Available MCP Tools

| Tool | Description |
| :--- | :--- |
| `convert_document` | Converts a local document to Markdown (optionally with YAML frontmatter, heading-aware RAG chunks, and offline PII redaction). |
| `inspect_document` | Detects the document format and returns structural metadata, word count, and estimated token count without returning full body text. |
| `batch_convert` | Recursively converts all supported documents in a directory in parallel and returns per-file status and output summaries. |
| `list_supported_formats` | Returns all supported file extensions, format descriptions, and capabilities. |

---

## Benchmarks

Measured on `Linux x86_64` (4 CPUs), **10 timed iterations** (+ 1 warmup) comparing `target/release/markdesk` (`markdesk 0.1.0`, **22.16 MiB** stripped LTO release binary) against Microsoft Python `markitdown 0.1.10` (`markitdown[all]`):

### Cold Startup & Parallel Batch Throughput

| Workload | MarkDesk (Rust) | Python `markitdown 0.1.10` | Speedup |
| :--- | :---: | :---: | :---: |
| **Cold startup (`--version`)** | **1.57 ms** | 765.69 ms | **486.5×** |
| **Cold startup (`--help`)** | **1.61 ms** | 796.55 ms | **495.4×** |
| **Batch directory (45 files, 187 KB)** | **15.76 ms** (`2,855.9 files/sec`) | 38,496.95 ms (`1.04 files/sec`, 40/45 ok) | **2,746.0×** |

### Per-Format Conversion Latency (Median of 10 runs)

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

To reproduce benchmarks locally against Python `markitdown`:

```bash
# Build the optimized release binary
cargo build --release

# Run the comparison suite (requires Python 3 + markitdown installed)
python3 benches/compare_markitdown.py
```

---

## Workspace Architecture

MarkDesk is organized as a modular Cargo workspace:

```text
markdesk/
├── Cargo.toml                  # Workspace root & size-optimized release profile (LTO, strip)
├── CHANGELOG.md                # Version history & release notes
├── crates/
│   ├── markdesk-core/          # Pure-Rust format detection, parsers, RAG post-processing, rayon batch
│   ├── markdesk-mcp/           # Lightweight stdio JSON-RPC 2.0 MCP server
│   └── markdesk-app/           # Unified `markdesk` binary (CLI via clap + Desktop GUI via eframe/egui)
│       └── tests/              # End-to-end CLI & MCP integration tests (`e2e_integration.rs`)
├── benches/                    # Reproducible speed & throughput benchmark suite
└── .github/workflows/          # Cross-platform CI and tag-driven multi-OS release builds
```

---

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

- **Windows SmartScreen & Console**: Pre-built Windows binaries are unsigned portable `.zip` executables. On first launch, Windows Defender SmartScreen may show a warning — choose **More info → Run anyway** to run it. Because `markdesk.exe` is a unified CLI + Desktop GUI binary, double-clicking it also opens a console window alongside the GUI; clean Windows installs without the Microsoft Visual C++ 2015–2022 Redistributable may need it for `VCRUNTIME140.dll`.
- **macOS Gatekeeper & Minimum OS**: Pre-built macOS binaries require **macOS 11+** and are unsigned/un-notarized raw executables inside `.tar.gz`. After extracting a browser download, clear the quarantine flag before running:
  ```bash
  xattr -dr com.apple.quarantine ./markdesk
  ```
- **Linux Runtime Dependencies**: Pre-built Linux binaries are compiled on Ubuntu 22.04 (**glibc ≥ 2.35**, compatible with Ubuntu 22.04/24.04/26.04 and Debian 12/13). CLI and MCP modes only require standard C/math libraries (`libc`, `libm`, `libgcc_s`); launching the Desktop GUI dynamically loads OpenGL, X11 or Wayland, `libxkbcommon`, and GTK3 / `xdg-desktop-portal` for native file dialogs.
- **Scanned / Image-Only PDFs**: MarkDesk extracts embedded text streams directly without OCR; scanned image-only PDFs will produce empty or minimal text until processed with an external OCR tool.
- **Encrypted / Password-Protected Files**: Password-protected Office documents and encrypted PDFs are not supported and return a clean error.
- **CJK Display in Desktop GUI**: Embedded GUI fonts (`Noto Sans` & `JetBrains Mono`) provide full Vietnamese and Latin coverage without bundling a large CJK font. CJK documents are extracted accurately in CLI, Markdown, and JSON outputs, though CJK glyphs may appear as placeholder boxes inside the Desktop GUI preview pane.

---

## License

MarkDesk is open-source software licensed under the [MIT License](LICENSE).

Copyright (c) 2026 Duc Minh Nguyen.
