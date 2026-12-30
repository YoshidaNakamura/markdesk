# Security Policy

## Offline & Privacy Guarantee

**MarkDesk** is engineered to be **100% offline by default**:

- **Zero network calls**: MarkDesk does not send documents, filenames, crash reports, usage telemetry, or update checks over the network.
- **In-memory processing**: Format detection, Office/PDF parsing, token estimation, heading-aware RAG chunking, and PII redaction run locally inside your process.
- **Local-only MCP transport**: `markdesk mcp` communicates exclusively over standard input/output (`stdio`) with your local MCP host (such as Cursor, Claude Desktop, or Claude Code).

> **Important note on Offline PII Redaction (`--redact-pii`)**: MarkDesk's built-in PII redactor uses deterministic regex patterns and Luhn checksum validation for common categories (API keys/secrets, emails, credit cards, Vietnamese CCCD/CMND, US SSNs, IPv4 addresses, and phone numbers). It is designed as a fast local defense-in-depth safeguard before prompting LLMs, **not** as a legally certified DLP or compliance guarantee. Always review sensitive outputs when working with regulated data.

---

## Supported Versions

Security fixes are released on the latest minor release line:

| Version | Supported |
| :--- | :---: |
| `0.2.x` (unpublished candidate) | Yes |
| `0.1.x` (current published) | Yes |
| `< 0.1.0` | No |

---

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub issues.**

GitHub private vulnerability reporting is not enabled on this repository yet. Until it is turned on, open a public issue that asks for a private contact channel and **does not** include exploit details, confidential documents, or proof-of-concept payloads.

When reporting a vulnerability, please include as much of the following as possible:

- Affected MarkDesk version (`markdesk --version`) and operating system/architecture.
- Mode affected (`GUI`, `CLI`, `MCP Server`, or `markdesk-core` library).
- Clear reproduction steps or a minimal, sanitized proof-of-concept file (please do not attach real confidential documents).
- Potential impact (for example: arbitrary file write/path traversal, denial-of-service / unbounded decompression, panic/crash on crafted input, or unexpected data disclosure).

### Response Process

- **Acknowledgment**: We aim to acknowledge receipt of your report within **72 hours**.
- **Triage & Fix**: We will investigate, confirm reproduction, and work with you on a fix and coordinated disclosure timeline.
- **Credit**: With your permission, we are happy to credit you in the security advisory and release notes once the patch is published.

---

## Security Scope & Threat Model

We are particularly interested in reports involving:

- **Adversarial or malformed documents** (PDF, DOCX, XLSX, PPTX, ODT, EPUB, HTML, CSV/TSV) that cause panics, unbounded memory allocation, infinite loops, or ZIP decompression bombs.
- **Path traversal or unintended file overwrites** in `markdesk batch` output path generation or `markdesk mcp` tool handlers (`convert_document`, `inspect_document`, `batch_convert`).
- **Build/release supply-chain issues** in official release workflows or checksum verification (`SHA256SUMS.txt`).
