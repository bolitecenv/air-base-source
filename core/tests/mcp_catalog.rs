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
    assert_eq!(items.len(), 18);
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

#[test]
fn board_scoped_review_stdio() {
    use zip::{write::SimpleFileOptions, ZipWriter};
    let h = tempdir().unwrap();
    let d = h.path().join("boards");
    fs::create_dir(&d).unwrap();
    let mut z = ZipWriter::new(fs::File::create(d.join("board.air-eda.zip")).unwrap());
    for (filename, v) in [
        (
            "board.json",
            json!({"parts":[{"refdes":"J1","footprint_ref":"usb"}]}),
        ),
        (
            "schematic/main.json",
            json!({"components":[{"refdes":"J1","id":"j","value":"C"}],"nets":[{"name":"TX","endpoints":[{"component_id":"j","pin":"2"}]}]}),
        ),
    ] {
        z.start_file(filename, SimpleFileOptions::default())
            .unwrap();
        z.write_all(v.to_string().as_bytes()).unwrap();
    }
    z.finish().unwrap();
    let mut g = ZipWriter::new(fs::File::create(d.join("gerber.zip")).unwrap());
    for ext in ["gtl", "gbl", "gm1", "drl"] {
        g.start_file(format!("layer.{ext}"), SimpleFileOptions::default())
            .unwrap();
        g.write_all(b"fixture").unwrap();
    }
    g.finish().unwrap();
    fs::write(d.join("bom.csv"), "Designator,Value\nJ1,C\n").unwrap();
    fs::write(d.join("a.bin"), b"firmware").unwrap();
    fs::write(d.join("a.scenario.json"), "{}").unwrap();
    register(h.path(), &d);
    let (mut m, rev) = airbase::load(&d).unwrap();
    let ids: Vec<_> = m
        .modules
        .iter()
        .filter(|x| x.provider != "air-sim")
        .map(|x| x.id.clone())
        .collect();
    m.modules
        .iter_mut()
        .find(|x| x.provider == "air-sim")
        .unwrap()
        .depends_on = ids;
    let files = json!({"board":"board.air-eda.zip","bom":"bom.csv"});
    m.extra.insert("product".into(),json!({"files":files,"boards":[{"id":"aux","files":files}],"plan":{
      "gerber":"gerber.zip","assembly":"bom.csv","cpl":"bom.csv","firmware":"a.bin","scenario":"a.scenario.json",
      "units":3,"quotes":{"J1":{"mpn":"ABC","yen":15,"stock":1,"footprint":"other"}},
      "bindings":[{"pin":"J1.2","symbol":"DEBUG_TX","net":"RX"}]}}));
    let before = airbase::review::review(&d, &m).unwrap()["boards"][0]["stamp"].clone();
    m.extra.get_mut("product").unwrap()["plan"]["stamp"] = before;
    airbase::save(&d, &m, &rev).unwrap();
    fs::write(d.join("a.bin"), "changed").unwrap();
    fs::write(d.join("bom.csv"), "Designator,Value\nJ1,C\nJ3,X\n").unwrap();
    let mut child = server(h.path(), d.to_str().unwrap());
    let report = call(&mut child, "airbase_product_review", json!({}));
    let main = &report["boards"][0];
    assert_eq!(main["orders"][0]["subtotal"], 45);
    assert_eq!(main["scenarios"][0]["valid"], true);
    for expected in [
        "設計・出力",
        "ファームウェア",
        "2 個不足",
        "DEBUG_TX",
        "代替ランド",
        "J3",
    ] {
        assert!(
            main["findings"].to_string().contains(expected),
            "{expected}: {main}"
        );
    }
    let part = |child: &mut Child, id: &str| {
        call(
            child,
            "airbase_part_impact",
            json!({"reference":"J1","board":id}),
        )
    };
    assert_eq!(
        part(&mut child, "main")["bindings"][0]["symbol"],
        "DEBUG_TX"
    );
    assert_eq!(report["boards"][1]["scenarios"], json!([]));
    assert_eq!(part(&mut child, "main")["pins"]["J1.2"], "TX");
    assert!(part(&mut child, "aux")["part"]["quote"].is_null());
    assert!(part(&mut child, "other").is_null());
    stop(child)
}

#[test]
fn authored_design_stdio_and_updates() {
    use zip::{write::SimpleFileOptions, ZipWriter};
    let h = tempdir().unwrap();
    let d = h.path().join("prototype");
    fs::create_dir(&d).unwrap();
    let mut z = ZipWriter::new(fs::File::create(d.join("pcb.air-eda.zip")).unwrap());
    use sha2::{Digest, Sha256};
    let hash = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes));
    let mut files = json!({});
    for (file, v) in [
        ("board.json", json!({"parts":[{"refdes":"J1"}]})),
        (
            "schematic/root.json",
            json!({"components":[{"id":"c","refdes":"J1"}],"nets":[{"name":"DATA","endpoints":[{"component_id":"c","pin":"1"}]}]}),
        ),
    ] {
        files[file] = json!(hash(v.to_string().as_bytes()));
        z.start_file(file, SimpleFileOptions::default()).unwrap();
        z.write_all(v.to_string().as_bytes()).unwrap();
    }
    z.start_file("manifest.json", SimpleFileOptions::default())
        .unwrap();
    z.write_all(
        json!({"files":files,"project_id":"test","format":"air-eda-project","format_version":1})
            .to_string()
            .as_bytes(),
    )
    .unwrap();
    z.finish().unwrap();
    let pose = json!({"offset":[0,0,2],"rotation":[0,0,0],"occurrence":"occ-2"});
    let mech = json!({"schema":"air-eda.mechanical/1","frame":{"units":"mm"},"parts":[{"refdes":"J1","origin":[2,4]}]});
    fs::write(d.join("pcb.mech.json"), mech.to_string()).unwrap();
    let cad = json!({"units":"mm","features":[{"name":"Port"}],"occurrences":[{"id":2,"component":1,"parent":0,"transform":[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,2,1]]}]});
    fs::write(d.join("shell.sc"), cad.to_string()).unwrap();
    let boards:Vec<_>=["main","panel","sensor","other"].iter().map(|id|json!({"id":id,"name":id,"files":{"board":"pcb.air-eda.zip"},"pose":{"offset":[0,0,0],"rotation":[0,0,0]}})).collect();
    let link = |a: &str, b: &str| json!({"id":a,"kind":"cable","from":{"board":a,"pin":"J1.1","net":"DATA"},"to":{"board":b,"pin":"J1.1","net":"DATA"}});
    let mut v = json!({"version":1,"boards":boards,"links":[link("main","panel"),link("panel","sensor"),link("sensor","main")]});
    v["boards"][0]["pose"] = pose;
    v["boards"][0]["files"]["cad"] = json!("shell.sc");
    v["boards"][0]["files"]["mech"] = json!("pcb.mech.json");
    v["boards"][0]["constraints"] = json!([{"ref":"J1","target":"port","feature":"Port","axis":"xyz","at":[2,4,2],"tolerance":0.1}]);
    for key in ["pcb.air-eda.zip", "pcb.mech.json", "shell.sc"] {
        v["hashes"][key] = json!(hash(&fs::read(d.join(key)).unwrap()));
    }
    let path = d.join("air-design.json");
    fs::write(&path, v.to_string()).unwrap();
    register(h.path(), &d);
    let original = fs::read(d.join(".airbase/project.json")).unwrap();
    let mut c = server(h.path(), d.to_str().unwrap());
    let guide = call(&mut c, "airbase_design_guide", json!({}));
    assert_eq!(guide["example"]["version"], 1);
    let result = call(&mut c, "airbase_design_check", json!({}));
    assert_eq!(result["sync"], false);
    assert_eq!(result["issues"], json!([]));
    assert_eq!(result["affected"], json!([]));
    let stamp = result["watch"].clone();
    let part = call(
        &mut c,
        "airbase_part_impact",
        json!({"board":"main","reference":"J1"}),
    );
    assert_eq!(
        part["affected"],
        json!(["main:J1", "panel:J1", "sensor:J1"])
    );
    assert_eq!(part["feature"], "Port");
    let mut draft = v.clone();
    draft["links"][0]["to"]["net"] = json!("RX");
    let r = call(
        &mut c,
        "airbase_design_check",
        json!({"draft":draft.to_string()}),
    );
    assert_eq!(r["affected"], part["affected"]);
    assert!(r["links"][0]["errors"].to_string().contains("RX"));
    assert_eq!(fs::read_to_string(&path).unwrap(), v.to_string());
    draft["boards"][0]["files"]["cad"] = json!("../shell.sc");
    assert!(call(
        &mut c,
        "airbase_design_check",
        json!({"draft":draft.to_string()})
    )
    .is_null());
    v["hashes"] = result["hashes"].clone();
    v["boards"][0]["pose"]["offset"][2] = json!(5);
    fs::write(&path, v.to_string()).unwrap();
    fs::write(d.join("shell.sc"), cad.to_string() + " ").unwrap();
    let r = call(&mut c, "airbase_design_check", json!({}));
    assert_ne!(r["watch"], stamp);
    assert_eq!(r["sync"], true);
    let issues = r["issues"].to_string();
    for t in ["3.000", "CAD 配置", "shell.sc"] {
        assert!(issues.contains(t), "{issues}")
    }
    assert_eq!(original, fs::read(d.join(".airbase/project.json")).unwrap());
    stop(c);
}
