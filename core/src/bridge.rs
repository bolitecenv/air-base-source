//! Fixed read-only calls. Never accept executable, server address, tool name
//! or project ID from the agent or a checked-out project's metadata.
use super::*;
use std::{
    io::{BufRead, BufReader, Read},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

pub(crate) fn probe(command: Command, name: &'static str) -> Result<()> {
    invoke(command, name, Value::Null).map(|_| ())
}
fn invoke(mut command: Command, name: &'static str, args: Value) -> Result<Value> {
    command.current_dir(home()?);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let stream = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let work = || -> Result<Value> {
            let mut lines = BufReader::new(stream.take(8 * 1024 * 1024)).lines();
            let mut receive = |id: u64| -> Result<Value> {
                for line in lines.by_ref() {
                    let res: Value = serde_json::from_str(&line?)?;
                    if res["id"] != id {
                        continue;
                    }
                    if name == "inspect_design"
                        && res["result"]["isError"] == true
                        && res["result"]["content"][0]["text"]
                            .as_str()
                            .is_some_and(|s| s.starts_with("no open design matches"))
                    {
                        bail!("AIR BASE から対象の .sc を SolidCraft で開いてから再試行してください");
                    }
                    ensure!(
                        res.get("result").is_some() && res["result"]["isError"] != true,
                        "製品側 MCP がリクエストを拒否しました"
                    );
                    return Ok(res["result"].clone());
                }
                bail!("MCP response missing")
            };
            writeln!(
                input,
                "{}",
                json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"airbase","version":"0.1.0"}}})
            )?;
            receive(1)?;
            writeln!(
                input,
                "{}",
                json!({"jsonrpc":"2.0","method":"notifications/initialized"})
            )?;
            if args.is_null() || name == "inspect_design" {
                writeln!(
                    input,
                    "{}",
                    json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}})
                )?;
                let info = receive(2)?;
                let tool = info["tools"]
                    .as_array()
                    .and_then(|a| a.iter().find(|v| v["name"] == name))
                    .context("必要な MCP ツールがありません")?;
                if name == "inspect_design" {
                    ensure!(
                        tool["inputSchema"]["properties"].get("document").is_some(),
                        "ファイル指定対応の SolidCraft MCP が必要です"
                    );
                }
                if args.is_null() {
                    return Ok(json!(true));
                }
            }
            writeln!(
                input,
                "{}",
                json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":name,"arguments":args}})
            )?;
            receive(3)
        };
        let response = work();
        drop(input);
        let _ = tx.send(response);
    });
    let result = rx.recv_timeout(Duration::from_secs(35));
    // Give the stdio server time to exit normally on EOF before signalling its group.
    if result.is_ok() {
        for _ in 0..20 {
            if child.try_wait()?.is_some() {
                return result.context("MCP timeout")?;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    #[cfg(unix)]
    if child.try_wait()?.is_none() {
        let _ = Command::new("/bin/kill")
            .args(["-TERM", "--", &format!("-{}", child.id())])
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
    result.context("MCP timeout")?
}
pub(crate) fn board(base: &Path, x: &Module) -> Result<Value> {
    ensure!(
        x.provider == "air-eda" && x.path.ends_with(".zip") && within(base, &x.path)?.is_file(),
        "登録済み AIR EDA ZIP が必要です"
    );
    let mut cmd = products::sim_cmd()?;
    cmd.arg("mcp").env("AIR_BOARD_WORKSPACE", base);
    invoke(cmd, "inspect_board", json!({"archive":x.path}))
}
pub(crate) fn eda(base: &Path, x: &Module, schematic: bool) -> Result<Value> {
    let p = within(base, &x.path)?;
    ensure!(
        x.provider == "air-eda" && (p.is_dir() || p.file_name().unwrap() == "manifest.json"),
        "AIR EDA folder required"
    );
    let dir = if p.is_dir() {
        p.as_path()
    } else {
        p.parent().unwrap()
    };
    let origin = crate::integrations::eda_origin()?;
    let text = crate::integrations::output(Command::new("curl").args([
        "-q",
        "--noproxy",
        "*",
        "-fsS",
        "--max-time",
        "10",
        &format!("{origin}/api/v1/projects"),
    ]))?;
    let rows: Vec<Value> = serde_json::from_str(&text)?;
    let row = rows
        .iter()
        .find(|v| v["folder_path"].as_str() == dir.to_str())
        .context("AIR EDA でフォルダを連携してください")?;
    let id = row["id"].as_str().context("AIR EDA project ID missing")?;
    let mut cmd = products::eda()?;
    cmd.env("AIR_EDA_API_BASE", origin);
    invoke(
        cmd,
        if schematic {
            "get_schematic_sheet"
        } else {
            "get_project_info"
        },
        json!({"project_id":id}),
    )
}
pub(crate) fn cad(base: &Path, x: &Module) -> Result<Value> {
    let path = within(base, &x.path)?;
    ensure!(
        x.provider == "solidcraft" && x.path.to_lowercase().ends_with(".sc") && path.is_file(),
        "登録済み SolidCraft ファイルが必要です"
    );
    invoke(
        products::solid()?,
        "inspect_design",
        json!({"document":path,"bodies":"names","measure":false,"sketches":false,"timeline":"summary","joints":false,"limit":50}),
    )
}
