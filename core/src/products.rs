//! Resolve executables exclusively from operator settings and installed products.
use super::*;
use std::{env, process::Command};
use url::Url;

fn setting(key: &str) -> Option<PathBuf> {
    env::var_os(key).map(PathBuf::from).or_else(|| {
        let data = read(&home().ok()?.join(".airbase-desktop/products.json"), 16384).ok()?;
        let cfg: Value = serde_json::from_slice(&data).ok()?;
        Some(PathBuf::from(cfg[key].as_str()?))
    })
}
fn executable(p: &Path) -> bool {
    if !p.is_absolute() || !p.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        return p
            .metadata()
            .is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
    }
    #[cfg(not(unix))]
    true
}
fn paths() -> Vec<PathBuf> {
    let mut p: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|d| d.is_absolute())
        .collect();
    for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
        if !p.contains(&PathBuf::from(d)) {
            p.push(d.into());
        }
    }
    p
}
fn bin(name: &str) -> Option<PathBuf> {
    paths()
        .into_iter()
        .map(|p| p.join(name))
        .find(|p| executable(p))
}
fn apps() -> Vec<PathBuf> {
    let mut v = vec![PathBuf::from("/Applications")];
    if let Ok(h) = home() {
        v.push(h.join("Applications"));
    }
    v
}
pub(crate) fn simulator() -> Option<PathBuf> {
    setting("AIR_SIM_BIN")
        .or_else(|| {
            apps()
                .into_iter()
                .map(|p| p.join("AIR Virtual Platform.app/Contents/MacOS/air-sim"))
                .find(|p| executable(p))
        })
        .or_else(|| bin("air-sim"))
        .filter(|p| executable(p))
}
pub fn sim_cmd() -> Result<Command> {
    let mut c = Command::new(
        simulator().context("air-sim が見つかりません。AIR_SIM_BIN を確認してください")?,
    );
    c.env("PATH", env::join_paths(paths())?);
    Ok(c)
}
pub(crate) fn solid() -> Result<Command> {
    let p = setting("SOLIDCRAFT_CLI")
        .or_else(|| {
            apps()
                .into_iter()
                .map(|p| p.join("SolidCraft.app/Contents/MacOS/solidcraft-cli"))
                .find(|p| executable(p))
        })
        .or_else(|| bin("solidcraft-cli"))
        .filter(|p| executable(p))
        .context("solidcraft-cli が見つかりません")?;
    let mut cmd = Command::new(p);
    cmd.arg("mcp");
    Ok(cmd)
}
pub(crate) fn eda() -> Result<Command> {
    if let Some(entry) = setting("AIR_EDA_MCP_ENTRY") {
        ensure!(
            entry.is_absolute() && entry.is_file(),
            "AIR_EDA_MCP_ENTRY を確認してください"
        );
        let mut c = Command::new(bin("node").context("Node.js が必要です")?);
        c.arg(entry);
        return Ok(c);
    }
    for dir in apps() {
        let app = dir.join("AIR-eda.app/Contents");
        let exe = app.join("MacOS/AIR-eda");
        let entry = app.join("Resources/mcp/dist/index.js");
        if executable(&exe) && entry.is_file() {
            let mut c = Command::new(exe);
            c.env("ELECTRON_RUN_AS_NODE", "1").arg(entry);
            return Ok(c);
        }
    }
    bail!("AIR-eda.app の MCP が見つかりません")
}
fn hub_url() -> Result<String> {
    let url =
        env::var("AIR_BASE_HUB_MCP_URL").unwrap_or_else(|_| "http://127.0.0.1:28080/mcp".into());
    let u = Url::parse(&url)?;
    ensure!(
        u.scheme() == "http"
            && matches!(u.host_str(), Some("127.0.0.1" | "localhost"))
            && u.path() == "/mcp"
            && u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none(),
        "ローカル HUB の /mcp を指定してください"
    );
    Ok(u.into())
}
fn hub(method: &str, params: Value) -> Result<Option<Value>> {
    let body = output(Command::new("/usr/bin/curl").args([
        "-q",
        "--noproxy",
        "*",
        "-sS",
        "--max-time",
        "4",
        "--max-filesize",
        "2097152",
        "-w",
        "HTTP_CODE=%{http_code}",
        "-H",
        "Content-Type: application/json",
        "--data-binary",
        &json!({"jsonrpc":"2.0","method":method,"id":1,"params":params}).to_string(),
        &hub_url()?,
    ]))?;
    let (payload, status) = body
        .rsplit_once("HTTP_CODE=")
        .context("HUB HTTP status missing")?;
    if matches!(status, "401" | "403") {
        return Ok(None);
    }
    ensure!(status == "200", "HUB HTTP {status}");
    let v: Value = serde_json::from_str(payload)?;
    ensure!(
        v["id"] == 1 && v.get("result").is_some() && v["result"]["isError"] != true,
        "HUB MCP error"
    );
    Ok(Some(v["result"].clone()))
}
fn public_catalog() -> Result<Value> {
    let url = Url::parse(&hub_url()?)?.join("/api/v1/catalog")?;
    let body = output(Command::new("/usr/bin/curl").args([
        "-q",
        "--noproxy",
        "*",
        "-fsS",
        "--max-time",
        "4",
        "--max-filesize",
        "2097152",
        url.as_str(),
    ]))?;
    let items: Vec<Value> = serde_json::from_str(&body)?;
    Ok(json!({"transport":"public_api","tools":items,"count":items.len()}))
}
pub fn hub_catalog() -> Result<Value> {
    match hub(
        "tools/call",
        json!({"name":"airbase_list_catalog","arguments":{}}),
    )? {
        Some(v) => Ok(json!({"transport":"mcp","result":v})),
        None => public_catalog(),
    }
}
pub fn integrations(probe: bool) -> Value {
    let mut rows = vec![];
    for (product, tool, cmd) in [
        ("AIR EDA", "get_project_info", eda()),
        ("SolidCraft", "inspect_design", solid()),
        (
            "Virtual Platform",
            "inspect_board",
            sim_cmd().map(|mut c| {
                c.arg("mcp");
                c
            }),
        ),
    ] {
        let mut row = json!({"product":product,"tool":tool,"detected":cmd.is_ok()});
        match cmd {
            Err(e) => row["message"] = json!(e.to_string()),
            Ok(mut c) => {
                row["executable"] = json!(c.get_program().to_string_lossy());
                if probe {
                    let check = (|| -> Result<()> {
                        if product == "AIR EDA" {
                            c.env(
                                "AIR_EDA_API_BASE",
                                eda_origin().context("AIR-eda を起動してください")?,
                            );
                        }
                        if product == "Virtual Platform" {
                            c.env("AIR_BOARD_WORKSPACE", home()?.join(".airbase-desktop"));
                        }
                        crate::bridge::probe(c, tool)
                    })();
                    row["ready"] = json!(check.is_ok());
                    if let Err(e) = check {
                        row["message"] = json!(e.to_string());
                    }
                }
            }
        }
        rows.push(row);
    }
    let mut h =
        json!({"product":"AIR BASE HUB","tool":"airbase_list_catalog","executable":hub_url().ok()});
    if probe {
        match hub("tools/list", json!({})) {
            Ok(Some(v))
                if v["tools"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|t| t["name"] == "airbase_list_catalog")) =>
            {
                h["ready"] = json!(true);
                h["detected"] = json!(true);
                h["transport"] = json!("mcp");
            }
            Ok(None) if public_catalog().is_ok() => {
                h["ready"] = json!(true);
                h["detected"] = json!(true);
                h["transport"] = json!("public_api");
                h["message"] = json!("MCP は管理者専用です。公開カタログを利用できます。");
            }
            _ => {
                h["detected"] = json!(false);
                h["ready"] = json!(false);
                h["message"] = json!("ローカル HUB の起動とポートを確認してください");
            }
        }
    }
    rows.push(h);
    json!(rows)
}
