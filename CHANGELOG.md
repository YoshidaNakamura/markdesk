# Changelog

All notable changes to MarkDesk are documented in this file.

## [v0.2.0] - 2026-12-30

### Added
- Console-free Windows GUI binary `markdesk-gui.exe` alongside the unified `markdesk` CLI/MCP/GUI binary.
- Native packaging: Debian `.deb`, macOS `.app`/`.dmg` with a generated `.icns`, 1-line `install.sh` / `install.ps1`, and Homebrew formula rendering.
- Desktop GUI brand icons, inline Find, cached in-memory reprocessing, and Export All for `.md` and `.json`.
- New MarkDesk app icon and a simpler desktop chrome: logo plus Open / Add Folder / Export, with conversion options in a compact menu.
- Community health files: `CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, issue forms, and a pull request template.

### Fixed
- `--redact-pii` now sanitizes document body, free-text metadata, and parser warnings before YAML/JSON/chunks are rendered. Cached parses stay raw.
- Vietnamese CCCD/CMND values are redacted under explicit labels in prose, key/value rows, named Markdown table columns, and tab-delimited output, plus later standalone repeats of an ID already confirmed in the same document. Bare unrelated 9- or 12-digit numbers, a generic `ID` label, and `Invoice ID` are left unchanged.
- CLI and MCP batch reports sanitize display paths and error strings when redaction is on, without changing filesystem routing paths.
- GUI option toggles recompute on a background worker before preview, copy, save, or export can use a stale result.
- Export All no longer overwrites existing files, including case-only collisions.
- Find Next/Prev scrolls the active match into view.
- GUI worker threads catch panics so one bad file cannot kill the app.
- Empty, NUL-containing, or unclosed `<script>`/`<style>`/`<noscript>` HTML inputs now fail consistently instead of succeeding with empty or leftover raw text. Recoverable unclosed heading/paragraph markup still converts.
- Release artifact names come from locked Cargo metadata. A mismatched tag is rejected before publish. Checksums cover every artifact.
- Debian packages install the existing 256px PNG and recommend the live GUI runtime libraries, including `libxkbcommon-x11-0`, `xdg-desktop-portal`, and `xdg-desktop-portal-gtk`. macOS bundles include a real `.icns`. Windows ZIPs always contain both `markdesk.exe` and `markdesk-gui.exe`.
- `install.sh` no longer clears macOS quarantine or executes the macOS binary as a trust probe.

### Documentation
- README describes published `v0.2.0` assets: portable archives, a Windows zip with `markdesk.exe` and `markdesk-gui.exe`, `.dmg`, `.deb`, `SHA256SUMS.txt`, and one-line `install.sh` / `install.ps1`, plus honest PII/benchmark caveats.
- Benchmark multipliers remain the published `v0.1.0` measurements and are not restated as remeasured `v0.2.0` figures.

### Quick Install & Platform Notes
Verify downloads against `SHA256SUMS.txt`:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

- **Windows (`x86_64-pc-windows-msvc.zip`)**: Unsigned portable zip containing `markdesk.exe` and console-free `markdesk-gui.exe`. On first run, click **More info → Run anyway** if Windows Defender SmartScreen prompts. Double-clicking `markdesk.exe` also opens a console window alongside the GUI; use `markdesk-gui.exe` for a desktop shortcut that does not open a console. The Desktop GUI needs OpenGL 2.0 or newer. Windows builds link the MSVC CRT statically.
- **macOS (`aarch64-apple-darwin` / `x86_64-apple-darwin`)**: Portable `.tar.gz` archives and `.dmg` disk images. Requires macOS 11+. Binaries and app bundles are unsigned/un-notarized — clear the download quarantine attribute before first run:
  ```bash
  xattr -dr com.apple.quarantine ./markdesk
  ```
- **Linux (`x86_64-unknown-linux-gnu`)**: Portable `.tar.gz` archive and Debian `.deb`. Built on Ubuntu 22.04 (**glibc ≥ 2.35**). CLI and MCP modes require only `libc`/`libm`/`libgcc_s`; Desktop GUI mode dynamically loads OpenGL, X11 or Wayland, `libxkbcommon`, GTK3, and `xdg-desktop-portal` for native file dialogs.

## [v0.1.1] - 2026-12-30

### Fixed
- **Linux glibc compatibility**: Switched the `x86_64-unknown-linux-gnu` release builder from `ubuntu-latest` (glibc 2.43) to `ubuntu-22.04` (glibc 2.35) so the pre-built Linux binary runs out of the box on Ubuntu 22.04 LTS, Ubuntu 24.04 LTS, Ubuntu 26.04, Debian 12/13, and other modern Linux distributions.
- **Linux Desktop clipboard persistence**: Kept the `arboard::Clipboard` instance alive on `MarkDeskApp` instead of dropping it immediately after copying, preventing copied Markdown/JSON from disappearing on bare X11/Wayland sessions without a clipboard manager.
- **GUI Chunk selector label**: Fixed the toolbar chunk preset dropdown displaying `"Off tok"` when chunking is disabled (now cleanly displays `"Off"`).

### Documentation & Packaging
- Added `CHANGELOG.md` and configured automated release note extraction in GitHub Actions (`release.yml`).
- Updated `README.md` with accurate YAML frontmatter fields (`tokens`, `pii_redacted`, `converted_at`), workspace test paths, Rust MSRV (`>= 1.95`), `cargo install --git` instructions, and platform caveats.
- Added crates.io package metadata (`homepage`, `readme`, `keywords`, `categories`) and removed unused `libssl-dev` from Linux build prerequisites.

### Quick Install & Platform Notes
Verify downloads against `SHA256SUMS.txt`:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

- **Windows (`x86_64-pc-windows-msvc.zip`)**: Unsigned portable executable — on first run, click **More info → Run anyway** if Windows Defender SmartScreen prompts. Double-clicking `markdesk.exe` also opens a console window alongside the GUI (single unified CLI + GUI binary). Requires the Microsoft Visual C++ 2015–2022 Redistributable (`VCRUNTIME140.dll`) on clean Windows installs.
- **macOS (`aarch64-apple-darwin.tar.gz` / `x86_64-apple-darwin.tar.gz`)**: Requires macOS 11+. Binaries are unsigned/un-notarized — clear the download quarantine attribute before first run:
  ```bash
  xattr -dr com.apple.quarantine ./markdesk
  ```
- **Linux (`x86_64-unknown-linux-gnu.tar.gz`)**: Built on Ubuntu 22.04 (**glibc ≥ 2.35**). CLI and MCP modes require only `libc`/`libm`/`libgcc_s`; Desktop GUI mode dynamically loads OpenGL, X11 or Wayland, `libxkbcommon`, and GTK3 / `xdg-desktop-portal` for native file dialogs.

## [v0.1.0] - 2026-12-30

### Added
- Initial public release of **MarkDesk** — a pure-Rust Office & PDF to AI/RAG Markdown workbench bundling Desktop GUI (`eframe`/`egui`), multi-threaded CLI (`clap` + `rayon`), and stdio JSON-RPC 2.0 MCP Server in a single offline binary.
- Pure-Rust parsers with magic-byte + extension detection for `.docx`, `.xlsx`, `.xls`, `.xlsb`, `.ods`, `.pptx` (with speaker notes), `.pdf` (`pdf_oxide`), `.odt`, `.epub`, `.html`/`.htm`, `.csv`, and `.tsv`.
- Built-in AI/RAG post-processing: YAML frontmatter, deterministic token estimation, heading-aware RAG chunking with configurable overlap, and offline PII redaction (emails, phone numbers, Luhn-validated credit cards, Vietnamese CCCD/CMND, US SSN, IPv4, API keys/tokens).
- Native Desktop GUI with drag-and-drop, Dark/Light themes, Split/Raw/Rendered/RAG Chunks/Metadata views, and embedded Vietnamese Unicode fonts (`Noto Sans` & `JetBrains Mono`).
- Cross-platform CI (`ubuntu-latest`, `macos-latest`, `windows-latest`) and multi-target release workflow.
