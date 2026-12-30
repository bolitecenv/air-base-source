//! Remote discovery is opt-in. Only send an allowlisted device identifier.
use super::*;
use std::process::Command;

pub fn discover(m: &Manifest, args: &Value) -> Result<Value> {
    let mcu = m.primary_mcu.to_ascii_lowercase();
    let device = ["esp32-s3", "esp32-c3", "esp32", "rp2040", "uno-r3"]
        .into_iter()
        .find(|id| {
            mcu == *id
                || mcu
                    .strip_prefix(id)
                    .is_some_and(|s| s.starts_with("-wroom") || s.starts_with("-wrover"))
        })
        .context("未登録の MCU です。AIR DEV MCP の search_devices を使用してください")?;
    if args["confirmed"] != true {
        return Ok(json!({"device":device,"sent":false}));
    }
    let endpoint =
        url::Url::parse(&std::env::var("AIR_DEV_MCP_URL").context("AIR_DEV_MCP_URL 未設定")?)?;
    ensure!(
        endpoint.username().is_empty()
            && endpoint.password().is_none()
            && endpoint.query().is_none()
            && endpoint.fragment().is_none()
            && (endpoint.scheme() == "https"
                || (endpoint.scheme() == "http"
                    && matches!(
                        endpoint.host_str(),
                        Some("localhost" | "127.0.0.1" | "[::1]" | "devmcp")
                    ))),
        "Invalid AIR_DEV_MCP_URL"
    );
    let send = |msg: Value| -> Result<Value> {
        let body = integrations::output(Command::new("curl").args([
            "-q",
            "-fsS",
            "--max-time",
            "10",
            "--max-filesize",
            "2000000",
            "-H",
            "Accept: application/json, text/event-stream",
            "-H",
            "Content-Type: application/json",
            "-H",
            "MCP-Protocol-Version: 2025-06-18",
            "--data-binary",
            &msg.to_string(),
            endpoint.as_str(),
        ]))?;
        if msg.get("id").is_none() {
            return Ok(Value::Null);
        }
        let response: Value = serde_json::from_str(&body)?;
        ensure!(
            response["id"] == msg["id"] && response.get("result").is_some(),
            "Invalid AIR DEV response"
        );
        Ok(response["result"].clone())
    };
    let init = send(
        json!({"id":1,"jsonrpc":"2.0","method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"airbase","version":env!("CARGO_PKG_VERSION")}}}),
    )?;
    ensure!(
        init["protocolVersion"] == "2025-06-18",
        "MCP version mismatch"
    );
    send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))?;
    let search = |id: u8, name: &str| -> Result<Value> {
        let result = send(
            json!({"id":id,"jsonrpc":"2.0","method":"tools/call","params":{"name":name,"arguments":{"device":device}}}),
        )?;
        ensure!(result["isError"] != true, "AIR DEV lookup failed");
        Ok(serde_json::from_str(
            result["content"][0]["text"]
                .as_str()
                .context("Invalid result")?,
        )?)
    };
    Ok(
        json!({"sent":true,"device":device,"sdks":search(2,"list_sdks")?,"projects":search(3,"search_projects")?,"knowledge":search(4,"search_knowledge")?}),
    )
}
