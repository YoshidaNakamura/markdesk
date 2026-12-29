//! `markdesk-mcp`: Lightweight JSON-RPC 2.0 stdio MCP Server for MarkDesk.

mod tools;

use markdesk_core::Result;
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

pub const SERVER_NAME: &str = "markdesk";
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const PROTOCOL_VERSION: &str = "2024-11-05";
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-03-26", "2024-11-05"];

const ERR_PARSE_ERROR: i64 = -32700;
const ERR_INVALID_REQUEST: i64 = -32600;
const ERR_METHOD_NOT_FOUND: i64 = -32601;
const ERR_INVALID_PARAMS: i64 = -32602;

#[derive(Debug, Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

#[derive(Debug, Serialize)]
struct JsonRpcError {
    code: i64,
    message: String,
}

fn ok_response(id: Value, result: Value) -> Option<String> {
    let resp = JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(result),
        error: None,
    };
    serde_json::to_string(&resp).ok()
}

fn err_response(id: Value, code: i64, message: impl Into<String>) -> Option<String> {
    let resp = JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: None,
        error: Some(JsonRpcError {
            code,
            message: message.into(),
        }),
    };
    serde_json::to_string(&resp).ok()
}

fn negotiate_protocol_version(params: Option<&Value>) -> &'static str {
    if let Some(requested) = params
        .and_then(|p| p.get("protocolVersion"))
        .and_then(Value::as_str)
    {
        for &supported in SUPPORTED_PROTOCOL_VERSIONS {
            if supported == requested {
                return supported;
            }
        }
    }
    PROTOCOL_VERSION
}

/// Process a single newline-delimited JSON-RPC 2.0 message and return an optional JSON response line.
pub fn handle_jsonrpc_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    let raw: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(e) => return err_response(Value::Null, ERR_PARSE_ERROR, format!("Parse error: {e}")),
    };

    let Some(obj) = raw.as_object() else {
        return err_response(
            Value::Null,
            ERR_INVALID_REQUEST,
            "Invalid Request: expected JSON object",
        );
    };

    let id_opt = obj.get("id").cloned();

    match obj.get("jsonrpc").and_then(Value::as_str) {
        Some("2.0") => {}
        _ => {
            return err_response(
                id_opt.unwrap_or(Value::Null),
                ERR_INVALID_REQUEST,
                "Invalid Request: 'jsonrpc' must be \"2.0\"",
            );
        }
    }

    let method = match obj.get("method").and_then(Value::as_str) {
        Some(m) if !m.is_empty() => m,
        _ => {
            return err_response(
                id_opt.unwrap_or(Value::Null),
                ERR_INVALID_REQUEST,
                "Invalid Request: missing or invalid 'method'",
            );
        }
    };

    let params = obj.get("params");

    // Notifications omit `id` and never receive a response.
    let id = id_opt?;

    if method == "notifications/initialized" {
        return None;
    }

    match method {
        "initialize" => {
            if let Some(p) = params {
                if !p.is_object() && !p.is_null() {
                    return err_response(id, ERR_INVALID_PARAMS, "Invalid params: expected object");
                }
            }
            let version = negotiate_protocol_version(params);
            ok_response(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": SERVER_NAME,
                        "version": SERVER_VERSION
                    }
                }),
            )
        }
        "ping" => ok_response(id, json!({})),
        "tools/list" => ok_response(
            id,
            json!({
                "tools": tools::tool_definitions()
            }),
        ),
        "tools/call" => {
            let Some(params_obj) = params.and_then(Value::as_object) else {
                return err_response(
                    id,
                    ERR_INVALID_PARAMS,
                    "Invalid params: expected object with 'name' and optional 'arguments'",
                );
            };
            let Some(tool_name) = params_obj.get("name").and_then(Value::as_str) else {
                return err_response(
                    id,
                    ERR_INVALID_PARAMS,
                    "Invalid params: missing tool 'name'",
                );
            };
            let args = match params_obj.get("arguments") {
                None | Some(Value::Null) => json!({}),
                Some(v) if v.is_object() => v.clone(),
                Some(_) => {
                    return err_response(
                        id,
                        ERR_INVALID_PARAMS,
                        "Invalid params: 'arguments' must be a JSON object",
                    );
                }
            };

            match tools::call_tool(tool_name, &args) {
                tools::ToolDispatch::Result(payload) => ok_response(id, payload),
                tools::ToolDispatch::InvalidParams(msg) => {
                    err_response(id, ERR_INVALID_PARAMS, msg)
                }
            }
        }
        _ => err_response(
            id,
            ERR_METHOD_NOT_FOUND,
            format!("Method not found: {method}"),
        ),
    }
}

/// Run the JSON-RPC 2.0 MCP server loop over arbitrary buffered reader/writer streams.
pub fn run_stdio_server_with_io<R: BufRead, W: Write>(reader: R, mut writer: W) -> Result<()> {
    for line in reader.lines() {
        let line = line?;
        if let Some(reply) = handle_jsonrpc_line(&line) {
            writeln!(writer, "{reply}")?;
            writer.flush()?;
        }
    }
    Ok(())
}

/// Run the blocking JSON-RPC 2.0 MCP server over `stdin` / `stdout`.
pub fn run_stdio_server() -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    run_stdio_server_with_io(stdin.lock(), stdout.lock())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn parse_reply(req: &str) -> Value {
        let reply = handle_jsonrpc_line(req).expect("expected JSON-RPC response");
        serde_json::from_str(&reply).expect("response must be valid JSON")
    }

    #[test]
    fn initialize_default_and_version_negotiation() {
        let v1 = parse_reply(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
        );
        assert_eq!(v1["jsonrpc"], "2.0");
        assert_eq!(v1["id"], 1);
        assert_eq!(v1["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(v1["result"]["serverInfo"]["name"], SERVER_NAME);
        assert_eq!(v1["result"]["serverInfo"]["version"], SERVER_VERSION);
        assert!(v1["result"]["capabilities"]["tools"].is_object());

        let v2 = parse_reply(
            r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
        );
        assert_eq!(v2["result"]["protocolVersion"], "2025-03-26");

        let v3 = parse_reply(
            r#"{"jsonrpc":"2.0","id":3,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#,
        );
        assert_eq!(v3["result"]["protocolVersion"], PROTOCOL_VERSION);
    }

    #[test]
    fn notification_returns_none() {
        assert!(
            handle_jsonrpc_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
                .is_none()
        );
        assert!(handle_jsonrpc_line("   ").is_none());
    }

    #[test]
    fn ping_returns_empty_object() {
        let v = parse_reply(r#"{"jsonrpc":"2.0","id":"ping-1","method":"ping"}"#);
        assert_eq!(v["id"], "ping-1");
        assert_eq!(v["result"], json!({}));
    }

    #[test]
    fn tools_list_exposes_all_four_tools_with_schemas() {
        let v = parse_reply(r#"{"jsonrpc":"2.0","id":10,"method":"tools/list"}"#);
        let tools = v["result"]["tools"].as_array().expect("tools array");
        assert_eq!(tools.len(), 4);

        let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
        assert_eq!(
            names,
            vec![
                "convert_document",
                "inspect_document",
                "batch_convert",
                "list_supported_formats",
            ]
        );

        for tool in tools {
            assert!(tool["description"].as_str().is_some_and(|s| !s.is_empty()));
            assert_eq!(tool["inputSchema"]["type"], "object");
        }
    }

    #[test]
    fn tools_call_list_supported_formats_succeeds() {
        let req = r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"list_supported_formats","arguments":{}}}"#;
        let v = parse_reply(req);
        assert_eq!(v["result"]["isError"], false);
        let text = v["result"]["content"][0]["text"]
            .as_str()
            .expect("text content");
        let formats: Value = serde_json::from_str(text).expect("valid JSON list");
        assert_eq!(formats.as_array().unwrap().len(), 12);
    }

    #[test]
    fn tools_call_convert_document_missing_file_returns_is_error() {
        let req = r#"{"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"convert_document","arguments":{"path":"/nonexistent/markdesk_missing.pdf","frontmatter":true,"redact_pii":true,"format":"json"}}}"#;
        let v = parse_reply(req);
        assert!(v["error"].is_null());
        assert_eq!(v["result"]["isError"], true);
        let text = v["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("Conversion failed"));
    }

    #[test]
    fn tools_call_inspect_document_missing_file_returns_is_error() {
        let req = r#"{"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"inspect_document","arguments":{"path":"/nonexistent/markdesk_missing.docx"}}}"#;
        let v = parse_reply(req);
        assert!(v["error"].is_null());
        assert_eq!(v["result"]["isError"], true);
        let text = v["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("Inspection failed"));
    }

    #[test]
    fn tools_call_batch_convert_handles_missing_and_empty_dir() {
        let req_missing = r#"{"jsonrpc":"2.0","id":14,"method":"tools/call","params":{"name":"batch_convert","arguments":{"input_dir":"/nonexistent/markdesk_dir_xyz"}}}"#;
        let v_missing = parse_reply(req_missing);
        assert_eq!(v_missing["result"]["isError"], true);
        assert!(v_missing["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("does not exist"));

        let tmp =
            std::env::temp_dir().join(format!("markdesk_mcp_batch_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let req_ok = json!({
            "jsonrpc": "2.0",
            "id": 15,
            "method": "tools/call",
            "params": {
                "name": "batch_convert",
                "arguments": {
                    "input_dir": tmp.to_string_lossy(),
                    "recursive": false,
                    "extensions": ["pdf", "docx"]
                }
            }
        })
        .to_string();
        let v_ok = parse_reply(&req_ok);
        let _ = std::fs::remove_dir_all(&tmp);

        assert_eq!(v_ok["result"]["isError"], false);
        let report: Value =
            serde_json::from_str(v_ok["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(report["total_files"], 0);
    }

    #[test]
    fn error_codes_for_malformed_invalid_unknown_and_missing_params() {
        // -32700 Parse error
        let parse_err = parse_reply("{not valid json");
        assert_eq!(parse_err["error"]["code"], ERR_PARSE_ERROR);
        assert_eq!(parse_err["id"], Value::Null);

        // -32600 Invalid request (non-object / wrong jsonrpc / missing method)
        let non_obj = parse_reply("[1, 2, 3]");
        assert_eq!(non_obj["error"]["code"], ERR_INVALID_REQUEST);

        let bad_ver = parse_reply(r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#);
        assert_eq!(bad_ver["error"]["code"], ERR_INVALID_REQUEST);
        assert_eq!(bad_ver["id"], 1);

        let missing_method = parse_reply(r#"{"jsonrpc":"2.0","id":2}"#);
        assert_eq!(missing_method["error"]["code"], ERR_INVALID_REQUEST);

        // -32601 Method not found
        let unknown_method = parse_reply(r#"{"jsonrpc":"2.0","id":3,"method":"unknown/op"}"#);
        assert_eq!(unknown_method["error"]["code"], ERR_METHOD_NOT_FOUND);

        // -32602 Invalid params
        let missing_params = parse_reply(r#"{"jsonrpc":"2.0","id":4,"method":"tools/call"}"#);
        assert_eq!(missing_params["error"]["code"], ERR_INVALID_PARAMS);

        let missing_tool_arg = parse_reply(
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"convert_document","arguments":{}}}"#,
        );
        assert_eq!(missing_tool_arg["error"]["code"], ERR_INVALID_PARAMS);

        let bad_format = parse_reply(
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"convert_document","arguments":{"path":"a.pdf","format":"xml"}}}"#,
        );
        assert_eq!(bad_format["error"]["code"], ERR_INVALID_PARAMS);

        let unknown_tool = parse_reply(
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"no_such_tool","arguments":{}}}"#,
        );
        assert_eq!(unknown_tool["error"]["code"], ERR_INVALID_PARAMS);
    }

    #[test]
    fn stdio_loop_handles_multiple_messages_and_eof() {
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
            "\n",
            "{broken json\n",
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
            "\n",
        );
        let mut out = Vec::new();
        run_stdio_server_with_io(Cursor::new(input.as_bytes()), &mut out).unwrap();

        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        // 4 responses (notification produces no line)
        assert_eq!(lines.len(), 4);
        assert_eq!(serde_json::from_str::<Value>(lines[0]).unwrap()["id"], 1);
        assert_eq!(serde_json::from_str::<Value>(lines[1]).unwrap()["id"], 2);
        assert_eq!(
            serde_json::from_str::<Value>(lines[2]).unwrap()["error"]["code"],
            ERR_PARSE_ERROR
        );
        assert_eq!(serde_json::from_str::<Value>(lines[3]).unwrap()["id"], 3);
    }
}
