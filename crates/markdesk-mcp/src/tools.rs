use markdesk_core::{BatchOptions, ConvertOptions};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Return the MCP `tools/list` schema definitions for all MarkDesk tools.
pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "convert_document",
            "description": "Convert a local Office, PDF, HTML, EPUB, ODT, or CSV/TSV document into clean AI/RAG-ready Markdown or structured JSON.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Path to the local document file to convert."
                    },
                    "frontmatter": {
                        "type": "boolean",
                        "description": "Prepend YAML frontmatter with metadata and token count.",
                        "default": false
                    },
                    "redact_pii": {
                        "type": "boolean",
                        "description": "Redact sensitive PII (emails, phone numbers, cards, API keys) offline.",
                        "default": false
                    },
                    "chunk_max_tokens": {
                        "type": "integer",
                        "minimum": 1,
                        "description": "Split output into heading-aware RAG chunks of at most N tokens."
                    },
                    "chunk_overlap": {
                        "type": "integer",
                        "minimum": 0,
                        "description": "Token overlap between adjacent RAG chunks.",
                        "default": 0
                    },
                    "preserve_tables": {
                        "type": "boolean",
                        "description": "Preserve Markdown tables during conversion.",
                        "default": true
                    },
                    "include_speaker_notes": {
                        "type": "boolean",
                        "description": "Include PowerPoint speaker notes when present.",
                        "default": true
                    },
                    "format": {
                        "type": "string",
                        "enum": ["markdown", "json"],
                        "description": "Output representation: 'markdown' (default) or full ConversionResult 'json'.",
                        "default": "markdown"
                    }
                },
                "required": ["path"],
                "additionalProperties": false
            }
        },
        {
            "name": "inspect_document",
            "description": "Inspect a local document to detect its format, extract metadata, estimate token count, and surface warnings without full export.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Path to the local document file to inspect."
                    }
                },
                "required": ["path"],
                "additionalProperties": false
            }
        },
        {
            "name": "batch_convert",
            "description": "Convert all supported documents in a directory in parallel using Rayon.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input_dir": {
                        "type": "string",
                        "description": "Input directory containing documents to convert."
                    },
                    "output_dir": {
                        "type": "string",
                        "description": "Optional output directory to write converted files."
                    },
                    "recursive": {
                        "type": "boolean",
                        "description": "Recurse into subdirectories.",
                        "default": true
                    },
                    "frontmatter": {
                        "type": "boolean",
                        "description": "Prepend YAML frontmatter to every converted file.",
                        "default": false
                    },
                    "redact_pii": {
                        "type": "boolean",
                        "description": "Redact sensitive PII offline.",
                        "default": false
                    },
                    "chunk_max_tokens": {
                        "type": "integer",
                        "minimum": 1,
                        "description": "Split each document into heading-aware RAG chunks of at most N tokens."
                    },
                    "write_json": {
                        "type": "boolean",
                        "description": "Write JSON files instead of Markdown files when output_dir is specified.",
                        "default": false
                    },
                    "extensions": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional list of file extensions to include (e.g. ['pdf', 'docx'])."
                    }
                },
                "required": ["input_dir"],
                "additionalProperties": false
            }
        },
        {
            "name": "list_supported_formats",
            "description": "List all document formats supported by MarkDesk along with file extensions and MIME types.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        }
    ])
}

/// Result of dispatching a `tools/call` invocation.
pub enum ToolDispatch {
    /// Successful or application-level error MCP tool payload (`content` + `isError`).
    Result(Value),
    /// Protocol-level invalid parameters (`-32602`).
    InvalidParams(String),
}

fn tool_ok(text: String) -> Value {
    json!({
        "content": [
            {
                "type": "text",
                "text": text
            }
        ],
        "isError": false
    })
}

fn tool_err(message: impl Into<String>) -> Value {
    json!({
        "content": [
            {
                "type": "text",
                "text": message.into()
            }
        ],
        "isError": true
    })
}

fn required_str<'a>(args: &'a Value, key: &str) -> std::result::Result<&'a str, String> {
    match args.get(key) {
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(s.as_str()),
        Some(Value::String(_)) => Err(format!("Parameter '{key}' must not be empty")),
        Some(_) => Err(format!("Parameter '{key}' must be a string")),
        None => Err(format!("Missing required parameter '{key}'")),
    }
}

fn optional_str<'a>(args: &'a Value, key: &str) -> std::result::Result<Option<&'a str>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(format!("Parameter '{key}' must be a string")),
    }
}

fn optional_bool(args: &Value, key: &str, default: bool) -> std::result::Result<bool, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(format!("Parameter '{key}' must be a boolean")),
    }
}

fn optional_usize(args: &Value, key: &str) -> std::result::Result<Option<usize>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .map(Some)
            .ok_or_else(|| format!("Parameter '{key}' must be a non-negative integer")),
        Some(_) => Err(format!("Parameter '{key}' must be an integer")),
    }
}

fn optional_string_list(
    args: &Value,
    key: &str,
) -> std::result::Result<Option<Vec<String>>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Value::String(s) => out.push(s.clone()),
                    _ => return Err(format!("Parameter '{key}' must be an array of strings")),
                }
            }
            Ok(Some(out))
        }
        Some(_) => Err(format!("Parameter '{key}' must be an array of strings")),
    }
}

/// Dispatch an MCP `tools/call` invocation by tool name and JSON arguments object.
pub fn call_tool(name: &str, args: &Value) -> ToolDispatch {
    match name {
        "convert_document" => handle_convert_document(args),
        "inspect_document" => handle_inspect_document(args),
        "batch_convert" => handle_batch_convert(args),
        "list_supported_formats" => handle_list_supported_formats(),
        _ => ToolDispatch::InvalidParams(format!("Unknown tool: {name}")),
    }
}

fn handle_convert_document(args: &Value) -> ToolDispatch {
    let path = match required_str(args, "path") {
        Ok(p) => p,
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };
    let frontmatter = match optional_bool(args, "frontmatter", false) {
        Ok(v) => v,
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };
    let redact_pii = match optional_bool(args, "redact_pii", false) {
        Ok(v) => v,
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };
    let chunk_max_tokens = match optional_usize(args, "chunk_max_tokens") {
        Ok(Some(0)) => {
            return ToolDispatch::InvalidParams("Parameter 'chunk_max_tokens' must be >= 1".into())
        }
        Ok(v) => v,
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };
    let chunk_overlap = match optional_usize(args, "chunk_overlap") {
        Ok(v) => v.unwrap_or(0),
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };
    let preserve_tables = match optional_bool(args, "preserve_tables", true) {
        Ok(v) => v,
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };
    let include_speaker_notes = match optional_bool(args, "include_speaker_notes", true) {
        Ok(v) => v,
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };
    let output_format = match optional_str(args, "format") {
        Ok(None) | Ok(Some("markdown")) => "markdown",
        Ok(Some("json")) => "json",
        Ok(Some(other)) => {
            return ToolDispatch::InvalidParams(format!(
                "Parameter 'format' must be 'markdown' or 'json', got '{other}'"
            ))
        }
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };

    let opts = ConvertOptions {
        frontmatter,
        chunk_max_tokens,
        chunk_overlap,
        redact_pii,
        preserve_tables,
        include_speaker_notes,
        ..ConvertOptions::default()
    };

    match markdesk_core::convert_file(path, &opts) {
        Ok(result) => {
            if output_format == "json" {
                match serde_json::to_string_pretty(&result) {
                    Ok(json_text) => ToolDispatch::Result(tool_ok(json_text)),
                    Err(e) => ToolDispatch::Result(tool_err(format!("Serialization error: {e}"))),
                }
            } else {
                ToolDispatch::Result(tool_ok(result.markdown))
            }
        }
        Err(err) => {
            let message = if redact_pii {
                markdesk_core::postprocess::sanitize_display_text(&err.to_string())
            } else {
                err.to_string()
            };
            ToolDispatch::Result(tool_err(format!("Conversion failed: {message}")))
        }
    }
}

fn handle_inspect_document(args: &Value) -> ToolDispatch {
    let path = match required_str(args, "path") {
        Ok(p) => p,
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };

    match markdesk_core::inspect_file(path) {
        Ok(info) => match serde_json::to_string_pretty(&info) {
            Ok(json_text) => ToolDispatch::Result(tool_ok(json_text)),
            Err(e) => ToolDispatch::Result(tool_err(format!("Serialization error: {e}"))),
        },
        Err(err) => ToolDispatch::Result(tool_err(format!("Inspection failed: {err}"))),
    }
}

fn handle_batch_convert(args: &Value) -> ToolDispatch {
    let input_dir = match required_str(args, "input_dir") {
        Ok(p) => p,
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };
    let output_dir = match optional_str(args, "output_dir") {
        Ok(v) => v.map(PathBuf::from),
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };
    let recursive = match optional_bool(args, "recursive", true) {
        Ok(v) => v,
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };
    let frontmatter = match optional_bool(args, "frontmatter", false) {
        Ok(v) => v,
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };
    let redact_pii = match optional_bool(args, "redact_pii", false) {
        Ok(v) => v,
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };
    let chunk_max_tokens = match optional_usize(args, "chunk_max_tokens") {
        Ok(Some(0)) => {
            return ToolDispatch::InvalidParams("Parameter 'chunk_max_tokens' must be >= 1".into())
        }
        Ok(v) => v,
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };
    let write_json = match optional_bool(args, "write_json", false) {
        Ok(v) => v,
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };
    let extensions_filter = match optional_string_list(args, "extensions") {
        Ok(v) => v,
        Err(msg) => return ToolDispatch::InvalidParams(msg),
    };

    let dir_path = Path::new(input_dir);
    if !dir_path.exists() {
        return ToolDispatch::Result(tool_err(format!(
            "Batch conversion failed: directory does not exist: {input_dir}"
        )));
    }
    if !dir_path.is_dir() {
        return ToolDispatch::Result(tool_err(format!(
            "Batch conversion failed: path is not a directory: {input_dir}"
        )));
    }

    let opts = BatchOptions {
        convert: ConvertOptions {
            frontmatter,
            chunk_max_tokens,
            redact_pii,
            ..ConvertOptions::default()
        },
        recursive,
        output_dir,
        write_json,
        max_threads: None,
        extensions_filter,
    };

    match markdesk_core::batch::convert_directory(dir_path, &opts, |_| {}) {
        Ok(report) => {
            let display_report = if redact_pii {
                markdesk_core::postprocess::sanitize_batch_report_for_display(&report)
            } else {
                report
            };
            match serde_json::to_string_pretty(&display_report) {
                Ok(json_text) => ToolDispatch::Result(tool_ok(json_text)),
                Err(e) => ToolDispatch::Result(tool_err(format!("Serialization error: {e}"))),
            }
        }
        Err(err) => {
            let message = if redact_pii {
                markdesk_core::postprocess::sanitize_display_text(&err.to_string())
            } else {
                err.to_string()
            };
            ToolDispatch::Result(tool_err(format!("Batch conversion failed: {message}")))
        }
    }
}

fn handle_list_supported_formats() -> ToolDispatch {
    let items: Vec<Value> = markdesk_core::supported_formats()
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

    match serde_json::to_string_pretty(&items) {
        Ok(json_text) => ToolDispatch::Result(tool_ok(json_text)),
        Err(e) => ToolDispatch::Result(tool_err(format!("Serialization error: {e}"))),
    }
}
