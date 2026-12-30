use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
};
use tempfile::tempdir;
fn cli(home: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_airbase"));
    c.env_clear().env("HOME", home).env("PATH", "/usr/bin:/bin");
    c
}
fn register(h: &Path, d: &Path) {
    let o = cli(h).arg("register").arg(d).output().unwrap();
    assert!(o.status.success(), "{:?}", o.stderr);
}
fn server(h: &Path, scope: &str) -> Child {
    cli(h)
        .args(["mcp", scope])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}
fn rpc(c: &mut Child, method: &str, params: Value) -> Value {
    writeln!(
        c.stdin.as_mut().unwrap(),
        "{}",
        json!({"jsonrpc":"2.0","id":1,"method":method,"params":params})
    )
    .unwrap();
    let mut line = String::new();
    BufReader::new(c.stdout.as_mut().unwrap())
        .read_line(&mut line)
        .unwrap();
    serde_json::from_str::<Value>(&line).unwrap()["result"].clone()
}
fn call(c: &mut Child, name: &str, args: Value) -> Value {
    let r = rpc(c, "tools/call", json!({"name":name,"arguments":args}));
    if r["isError"] == true {
        return Value::Null;
    }
    serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap()
}
fn stop(mut c: Child) {
    drop(c.stdin.take());
    assert!(c.wait().unwrap().success());
}
#[test]
fn worktrees_search_scope_and_revocation() {
    let h = tempdir().unwrap();
    let h = h.path();
    let a = h.join("alpha");
    let b = h.join("beta");
    for d in [&a, &b] {
        fs::create_dir(d).unwrap();
        fs::write(d.join("body.sc"), "x").unwrap();
    }
    register(h, &a);
    let mut c = server(h, "--catalog");
    let schema = rpc(&mut c, "tools/list", json!({}));
    let items = schema["tools"].as_array().unwrap();
    assert_eq!(items.len(), 14);
    assert!(items
        .iter()
        .all(|x| x["annotations"]["readOnlyHint"] == true));
    assert_eq!(
        items
            .iter()
            .find(|x| x["name"] == "airbase_project")
            .unwrap()["inputSchema"]["required"],
        json!(["project_key"])
    );
    assert_eq!(
        call(&mut c, "airbase_projects", json!({}))["projects"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    fs::create_dir(b.join(".airbase")).unwrap();
    fs::copy(
        a.join(".airbase/project.json"),
        b.join(".airbase/project.json"),
    )
    .unwrap();
    register(h, &b);
    let found = call(&mut c, "airbase_projects", json!({"query":"SOLIDCRAFT"}));
    let p = found["projects"].as_array().unwrap();
    assert_eq!(p.len(), 2);
    assert_eq!(p[0]["id"], p[1]["id"]);
    assert_ne!(p[0]["project_key"], p[1]["project_key"]);
    for r in p {
        assert_eq!(
            call(
                &mut c,
                "airbase_project",
                json!({"project_key":r["project_key"]})
            )["path"],
            r["path"]
        );
    }
    for args in [
        json!({}),
        json!({"project_key":a}),
        json!({"project_key":p[1]["project_key"],"path":b}),
    ] {
        assert!(call(&mut c, "airbase_project", args).is_null());
    }
    let mut single = server(h, a.to_str().unwrap());
    assert_eq!(
        call(&mut single, "airbase_projects", json!({}))["projects"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(call(
        &mut single,
        "airbase_project",
        json!({"project_key":p[0]["project_key"]})
    )
    .is_null());
    stop(single);
    let db = rusqlite::Connection::open(h.join(".airbase-desktop/catalog.sqlite3")).unwrap();
    // Registration resolves symlinks (e.g. /var -> /private/var on macOS).
    let registered = fs::canonicalize(&a).unwrap();
    assert_eq!(
        db.execute(
            "DELETE FROM recent WHERE path=?",
            [registered.to_str().unwrap()],
        )
        .unwrap(),
        1
    );
    fs::remove_file(b.join(".airbase/project.json")).unwrap();
    for r in p {
        assert!(call(
            &mut c,
            "airbase_project",
            json!({"project_key":r["project_key"]})
        )
        .is_null());
    }
    stop(c);
}

#[test]
#[cfg(unix)]
fn installed_products_and_document_guard() {
    use std::os::unix::fs::PermissionsExt;
    let h = tempdir().unwrap();
    let h = h.path();
    let d = h.join("robot");
    fs::create_dir(&d).unwrap();
    fs::write(d.join("arm.sc"), "x").unwrap();
    fs::write(d.join("board.air-eda.zip"), "x").unwrap();
    register(h, &d);
    let exe = h.join("Applications/SolidCraft.app/Contents/MacOS/solidcraft-cli");
    let sim = h.join("Applications/AIR Virtual Platform.app/Contents/MacOS/air-sim");
    let stub = r#"#!/bin/sh
[ "$1" = mcp ] || exit 1
read init; echo '{"id":1,"result":{}}'
read ready; read req
case "$req" in
*tools/list*) echo '{"id":2,"result":{"tools":[{"name":"inspect_design","inputSchema":{"properties":{"document":{}}}},{"name":"inspect_board"}]}}'
read req ;;
esac
case "$req" in
*inspect_design*arm.sc*|*arm.sc*inspect_design*) echo '{"id":3,"result":{"doc":"arm"}}';;
*inspect_board*) echo '{"id":3,"result":{"board":"ok"}}';;
esac
"#;
    for f in [&exe, &sim] {
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, stub).unwrap();
        fs::set_permissions(f, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut c = server(h, d.to_str().unwrap());
    let status = call(&mut c, "airbase_products", json!({"probe":true}));
    assert_eq!(status[1]["ready"], true);
    assert_eq!(status[2]["ready"], true);
    assert_eq!(
        call(&mut c, "airbase_cad_live", json!({"id":"arm-sc"}))["doc"],
        "arm"
    );
    assert_eq!(
        call(
            &mut c,
            "airbase_board_live",
            json!({"id":"board-air-eda-zip"})
        )["board"],
        "ok"
    );
    fs::write(&exe, stub.replace("document", "other")).unwrap();
    assert!(call(&mut c, "airbase_cad_live", json!({"id":"arm-sc"})).is_null());
    assert!(call(
        &mut c,
        "airbase_cad_live",
        json!({"id":"board-air-eda-zip"})
    )
    .is_null());
    stop(c);
}

#[test]
fn public_hub_catalog_when_admin_mcp_is_unavailable() {
    use std::net::TcpListener;
    let h = tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let worker = std::thread::spawn(move || {
        for (request, code, body) in [
            ("POST /mcp ", "403 Forbidden", ""),
            ("GET /api/v1/catalog ", "200 OK", r#"[{"id":"demo"}]"#),
        ] {
            let (mut socket, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&socket);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with(request));
            let mut size: usize = 0;
            loop {
                line.clear();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                if line.trim().is_empty() {
                    break;
                }
                if let Some(v) = line.strip_prefix("Content-Length: ") {
                    size = v.trim().parse().unwrap();
                }
            }
            let mut data = vec![0; size];
            std::io::Read::read_exact(&mut reader, &mut data).unwrap();
            if size > 0 {
                let msg: Value = serde_json::from_slice(&data).unwrap();
                assert_eq!(
                    msg["params"],
                    json!({"name":"airbase_list_catalog","arguments":{}})
                );
            }
            write!(
                socket,
                "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let mut c = cli(h.path())
        .args(["mcp", "--catalog"])
        .env("AIR_BASE_HUB_MCP_URL", format!("http://{addr}/mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let got = call(&mut c, "airbase_hub_catalog", json!({}));
    assert_eq!(got["transport"], "public_api");
    assert_eq!(got["count"], 1);
    stop(c);
    worker.join().unwrap();
}

#[test]
fn development_context_preview_and_opt_in() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    fs::create_dir(d.join(".airbase")).unwrap();
    fs::write(
        d.join(".airbase/project.json"),
        r#"{"title":"private","slug":"private","primary_mcu":"ESP32-S3-WROOM-1"}"#,
    )
    .unwrap();
    let preview = airbase::mcp::call(d, "airbase_dev_discovery", &json!({})).unwrap();
    assert_eq!(preview, json!({"device":"esp32-s3","sent":false}));
    if std::env::var("AIR_DEV_MCP_URL").as_deref() == Ok("http://devmcp:8090/mcp") {
        let result =
            airbase::mcp::call(d, "airbase_dev_discovery", &json!({"confirmed":true})).unwrap();
        assert_eq!(result["sdks"].as_array().unwrap().len(), 5);
        assert_eq!(result["projects"][0]["slug"], "esp32s3-smart-co2-monitor");
    }
}
