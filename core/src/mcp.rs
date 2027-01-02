//! Read-only MCP stdio. A pinned root or explicit per-request catalog selection.
use super::*;
use std::io::BufRead;
fn tools(multi: bool) -> Value {
    let mut a = vec![];
    for (name, description, props, required) in [
        ("airbase_design_check","Validate air-design.json or a draft JSON string against CAD, PCB and inter-board pins. Returns review items and file hashes, never writes.",json!({"draft":{"type":"string"}}),json!([])),
        ("airbase_product_review","Before editing use AIR DEV MCP recommend_design_skills. Read per-board BOM, sourcing, production checks, schematic pin maps, firmware and Virtual Platform inputs. No CAD collision check or approval.",json!({}),json!([])),
        ("airbase_part_impact","Look up one reference within one board including connected pins and checks. Use board IDs from airbase_product_review.",json!({"board":{"type":"string"},"reference":{"type":"string"}}),json!(["board","reference"])),
        (
            "airbase_schematic_live",
            "Read the linked AIR EDA schematic sheet and pin anchors",
            json!({"id":{"type":"string"}}),
            json!(["id"]),
        ),
        (
            "airbase_cad_live",
            "Inspect an open SolidCraft document by registered .sc path",
            json!({"id":{"type":"string"}}),
            json!(["id"]),
        ),
        (
            "airbase_dev_discovery",
            "Preview a normalized MCU locally. Only after user approval, set confirmed=true to send just its device ID to AIR DEV MCP for SDK, knowledge and project search.",
            json!({"confirmed":{"type":"boolean"}}),
            json!([]),
        ),
        (
            "airbase_project",
            "Project modules, Git state, hashes and transitive changes",
            json!({}),
            json!([]),
        ),
        (
            "airbase_bom",
            "EBOM and purchasing quantities for a production batch",
            json!({"units":{"type":"integer","minimum":1,"maximum":1000000}}),
            json!([]),
        ),
        (
            "airbase_eda",
            "AIR EDA folder manifest and schematic file references",
            json!({"id":{"type":"string"}}),
            json!(["id"]),
        ),
        (
            "airbase_cad",
            "SolidCraft or display model metadata and dependent modules",
            json!({"id":{"type":"string"}}),
            json!(["id"]),
        ),
        (
            "airbase_simulation",
            "Resolve Virtual Platform inputs without starting a guest",
            json!({"id":{"type":"string"}}),
            json!(["id"]),
        ),
        (
            "airbase_board_live",
            "Inspect a registered AIR EDA archive through Virtual Platform MCP",
            json!({"id":{"type":"string"}}),
            json!(["id"]),
        ),
        (
            "airbase_eda_live",
            "Read linked folder project info from AIR EDA Desktop MCP",
            json!({"id":{"type":"string"}}),
            json!(["id"]),
        ),
        (
            "airbase_impact",
            "List all modules affected by a proposed change",
            json!({"id":{"type":"string"}}),
            json!(["id"]),
        ),
    ] {
        let (mut props, mut required) = (props, required);
        if multi {
            props["project_key"] =
                json!({"type":"string","description":"Worktree key from airbase_projects"});
            required.as_array_mut().unwrap().push(json!("project_key"));
        }
        a.push(json!({"name":name,"description":description,"annotations":{"readOnlyHint":true},"inputSchema":{"type":"object","properties":props,"required":required,"additionalProperties":false}}))
    }
    for (name, description, props) in [
        (
            "airbase_design_guide",
            "When creating or editing CAD, PCB or harnesses, get the design intent skill, schema and example for air-design.json.",
            json!({}),
        ),
        (
            "airbase_projects",
            "List projects in this scope. Search title, UUID, module ID, provider or path.",
            json!({"query":{"type":"string"}}),
        ),
        (
            "airbase_products",
            "Detect local products. Set probe=true to check MCP tools/list.",
            json!({"probe":{"type":"boolean"}}),
        ),
        (
            "airbase_hub_catalog",
            "Read the local HUB product catalog without sending project data.",
            json!({}),
        ),
    ] {
        a.push(json!({"name":name,"description":description,"annotations":{"readOnlyHint":true},"inputSchema":{"type":"object","properties":props,"additionalProperties":false}}));
    }
    json!({"tools":a})
}
pub fn call(base: &Path, name: &str, a: &Value) -> Result<Value> {
    let (m, _) = load(base)?;
    if name == "airbase_design_check" {
        return intent::check(
            base,
            m.extra.get("product").unwrap_or(&Value::Null),
            a["draft"].as_str(),
        );
    }
    if name == "airbase_product_review" {
        return review::review(base, &m);
    }
    if name == "airbase_part_impact" {
        let report = review::review(base, &m)?;
        let b = report["boards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == a["board"])
            .context("Unknown board")?;
        let r = a["reference"]
            .as_str()
            .filter(|s| !s.is_empty())
            .context("reference required")?;
        let part = b["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["ref"] == r);
        let findings: Vec<_> = b["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| {
                x["reference"].as_str().is_some_and(|v| {
                    v.split(", ")
                        .any(|p| p == r || p.starts_with(&format!("{r}.")))
                })
            })
            .collect();
        ensure!(part.is_some() || !findings.is_empty(), "Unknown reference");
        let pins: BTreeMap<_, _> = b["stamp"]["pins"]
            .as_object()
            .unwrap()
            .iter()
            .filter(|(k, _)| k.starts_with(&format!("{r}.")))
            .collect();
        let bindings: Vec<_> = b["bindings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| {
                m["pin"]
                    .as_str()
                    .is_some_and(|p| p.starts_with(&format!("{r}.")))
            })
            .collect();
        let seed = format!("{}:{r}", a["board"].as_str().unwrap());
        let issues: Vec<_> = report["intent"]["issues"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|i| i["item"] == seed || i["item"] == a["board"])
            .collect();
        let links = report["intent"]["links"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let scope = intent::propagate(links, [seed.clone()].into_iter().collect());
        let related: Vec<_> = links
            .iter()
            .filter(|l| {
                scope.contains(&format!(
                    "{}:{}",
                    l["from"]["board"].as_str().unwrap_or(""),
                    l["from"]["pin"]
                        .as_str()
                        .unwrap_or("")
                        .split('.')
                        .next()
                        .unwrap()
                ))
            })
            .collect();
        return Ok(
            json!({"guidance":report["guidance"],"intentIssues":issues,"affected":scope,"links":related,"intentSyncRequired":report["intent"]["sync"],"intentError":report["intent"]["error"],"feature":report["intent"]["features"][&seed],"bindings":bindings,"board":a["board"],"reference":r,"part":part,"pins":pins,"findings":findings,"scope":b["scope"]}),
        );
    }
    if name == "airbase_dev_discovery" {
        return dev_mcp::discover(&m, a);
    }
    if name == "airbase_project" {
        return inspect(base);
    }
    if name == "airbase_bom" {
        let units = a
            .get("units")
            .map_or(Some(1), Value::as_u64)
            .context("invalid units")?;
        ensure!(units <= 1000000, "invalid units");
        return bom(&m, units as u32);
    }
    let x = module(&m, a["id"].as_str().context("id required")?)?;
    let path = within(base, &x.path)?;
    match name {
        "airbase_cad_live" => crate::bridge::cad(base, x),
        "airbase_board_live" => crate::bridge::board(base, x),
        "airbase_eda_live" => crate::bridge::eda(base, x, false),
        "airbase_schematic_live" => crate::bridge::eda(base, x, true),
        "airbase_eda" if x.provider == "air-eda" => {
            let p = if path.is_dir() {
                path.join("manifest.json")
            } else {
                path
            };
            if p.extension().is_some_and(|e| e == "zip") {
                return Ok(json!({"archive":x.path,"size":p.metadata()?.len()}));
            }
            ensure!(
                p.file_name().unwrap() == "manifest.json",
                "Expected AIR EDA folder"
            );
            let v: Value = serde_json::from_slice(&read(&p, 2_000_000)?)?;
            ensure!(v["format"] == "air-eda-project", "Unknown EDA format");
            Ok(v)
        }
        "airbase_simulation" => {
            Ok(json!({"program":"air-sim","arguments":simulation_args(base,&m,x)?}))
        }
        "airbase_cad" | "airbase_impact" => {
            let mut changed = BTreeSet::from([x.id.clone()]);
            loop {
                let n = changed.len();
                for item in &m.modules {
                    if item.depends_on.iter().any(|d| changed.contains(d)) {
                        changed.insert(item.id.clone());
                    }
                }
                if n == changed.len() {
                    break;
                }
            }
            changed.remove(&x.id);
            if name == "airbase_cad" {
                ensure!(
                    matches!(x.provider.as_str(), "model" | "solidcraft"),
                    "Not CAD"
                );
            }
            Ok(
                json!({"module":x,"bytes":path.metadata().ok().map(|s|s.len()),"dependents":changed}),
            )
        }
        _ => bail!("Unknown tool or provider mismatch"),
    }
}

fn key(path: &str, id: &str) -> String {
    digest(format!("{id}\0{path}").as_bytes())
}

fn verified(row: &Value) -> Result<PathBuf> {
    let path = row["path"].as_str().context("Missing path")?;
    let base = root(path)?;
    ensure!(
        base == Path::new(path) && meta(&base)?.is_file(),
        "登録フォルダが変更されました"
    );
    let (m, rev) = load(&base)?;
    ensure!(
        !rev.is_empty() && row["id"] == m.id,
        "登録 ID が変更されました。再登録してください"
    );
    Ok(base)
}
fn rows(scope: Option<&Path>) -> Result<Vec<Value>> {
    if let Some(base) = scope {
        let (m, _) = load(base)?;
        return Ok(vec![json!({"path":base,"id":m.id,"title":m.title})]);
    }
    Ok(serde_json::from_value(recent()?)?)
}
fn row_key(row: &Value) -> String {
    key(row["path"].as_str().unwrap(), row["id"].as_str().unwrap())
}
fn projects(scope: Option<&Path>, query: &str) -> Result<Value> {
    let mut results = vec![];
    let query = query.to_lowercase();
    for mut row in rows(scope)? {
        let base = match scope {
            Some(p) => Ok(p.to_path_buf()),
            None => verified(&row),
        };
        row["project_key"] = json!(row_key(&row));
        match base.and_then(|p| load(&p)) {
            Ok((m, _)) => {
                row["available"] = json!(true);
                row["title"] = json!(m.title);
                row["modules"] = json!(m.modules);
            }
            Err(_) => row["available"] = json!(false),
        }
        if query.is_empty()
            || ["title", "id", "path", "remote"].iter().any(|k| {
                row[k]
                    .as_str()
                    .is_some_and(|s| s.to_lowercase().contains(&query))
            })
            || row["modules"].as_array().is_some_and(|mods| {
                mods.iter().any(|m| {
                    ["id", "path", "provider"].iter().any(|k| {
                        m[k].as_str()
                            .is_some_and(|v| v.to_lowercase().contains(&query))
                    })
                })
            })
        {
            results.push(row);
        }
    }
    Ok(json!({"projects":results}))
}
fn dispatch(scope: Option<&Path>, name: &str, args: &Value) -> Result<Value> {
    let schema = tools(scope.is_none());
    let spec = &schema["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == name)
        .context("Unknown tool")?["inputSchema"];
    if !args.is_null() {
        for (k, v) in args.as_object().context("Invalid arguments")? {
            let valid = match spec["properties"][k]["type"].as_str() {
                Some("string") => v.is_string(),
                Some("boolean") => v.is_boolean(),
                Some("integer") => v.is_u64(),
                _ => false,
            };
            ensure!(valid, "Invalid argument: {k}");
        }
    }
    match name {
        "airbase_design_guide" => return Ok(intent::guide()),
        "airbase_projects" => return projects(scope, args["query"].as_str().unwrap_or("").trim()),
        "airbase_products" => return Ok(products::integrations(args["probe"] == true)),
        "airbase_hub_catalog" => return products::hub_catalog(),
        _ => {}
    }
    if let Some(p) = scope {
        return call(p, name, args);
    }
    let k = args["project_key"]
        .as_str()
        .context("airbase_projects で project_key を取得してください")?;
    let row = rows(None)?
        .into_iter()
        .find(|r| row_key(r) == k)
        .context("未登録のプロジェクトです")?;
    call(&verified(&row)?, name, args)
}
pub fn reply(base: &Path, q: &Value) -> Option<Value> {
    respond(Some(base), q)
}
fn respond(scope: Option<&Path>, q: &Value) -> Option<Value> {
    let id = q.get("id")?;
    let result = match q["method"].as_str()? {
        "initialize" => {
            json!({"instructions":intent::HINT,"protocolVersion":match q["params"]["protocolVersion"].as_str(){Some(v @ ("2024-11-05"|"2025-03-26"|"2025-06-18"|"2025-11-25"))=>v,_=>"2025-06-18"},"capabilities":{"tools":{}},"serverInfo":{"name":"airbase","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => tools(scope.is_none()),
        "tools/call" => {
            let params = &q["params"];
            let data = dispatch(
                scope,
                params["name"].as_str().unwrap_or(""),
                &params["arguments"],
            );
            let error = data.is_err();
            let text = data
                .map(|v| v.to_string())
                .unwrap_or_else(|e| e.to_string());
            json!({"content":[{"type":"text","text":text}],"isError":error})
        }
        _ => {
            return Some(
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}}),
            )
        }
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
pub fn serve(base: &Path) -> Result<()> {
    serve_scope(Some(base))
}
pub fn start(args: &[String]) -> Result<()> {
    ensure!(
        args.len() == 1,
        "mcp --catalog または mcp /absolute/project/path"
    );
    if args[0] == "--approval" {
        return serve_requests(approval_response);
    }
    if args[0] == "--catalog" {
        return serve_scope(None);
    }
    ensure!(
        Path::new(&args[0]).is_absolute(),
        "絶対パスを指定してください"
    );
    serve(&root(&args[0])?)
}
fn serve_scope(scope: Option<&Path>) -> Result<()> {
    serve_requests(|q| respond(scope, q))
}
fn serve_requests(handler: impl Fn(&Value) -> Option<Value>) -> Result<()> {
    for line in std::io::stdin().lock().lines() {
        let Ok(v) = serde_json::from_str::<Value>(&line?) else {
            println!(
                "{}",
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}})
            );
            continue;
        };
        if let Some(r) = handler(&v) {
            println!("{r}")
        }
    }
    Ok(())
}

// Dedicated stdio profile. No catalog, path, network proxy or publication commands.
fn approval_response(q: &Value) -> Option<Value> {
    let id = q.get("id")?;
    let result = match q["method"].as_str()? {
        "initialize" => {
            json!({"protocolVersion":match q["params"]["protocolVersion"].as_str(){Some(v @ ("2024-11-05"|"2025-03-26"|"2025-06-18"|"2025-11-25"))=>v,_=>"2025-06-18"},"capabilities":{"tools":{}},"serverInfo":{"name":"air-base-preview","version":env!("CARGO_PKG_VERSION")},"instructions":"First call AIR DEV MCP prepare_project_publication for the current publishing guide. Local preview only."})
        }
        "ping" => json!({}),
        "tools/list" => {
            json!({"tools":[{"name":"airbase_preview_publication","description":"After AIR DEV MCP prepare_project_publication, open the AIR BASE desktop approval screen for a registered project. Preview only. No approval, upload or draft. 公開承認画面を開く。","inputSchema":{"type":"object","properties":{"project":{"type":"string","description":"Exact registered title or ID"}},"required":["project"],"additionalProperties":false},"annotations":{"destructiveHint":false,"openWorldHint":true}}]})
        }
        "tools/call" if q["params"]["name"] == "airbase_preview_publication" => {
            let a = &q["params"]["arguments"];
            let result = if a.as_object().is_some_and(|o| o.len() == 1) && a["project"].is_string()
            {
                approval::request_preview(a["project"].as_str().unwrap())
            } else {
                Err(anyhow::anyhow!("Expected only project"))
            };
            let failed = result.is_err();
            let text = result
                .map(|v| v.to_string())
                .unwrap_or_else(|e| e.to_string());
            json!({"content":[{"type":"text","text":text}],"isError":failed})
        }
        _ => {
            return Some(
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unknown preview method"}}),
            )
        }
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
#[test]
fn approval_profile_is_narrow() {
    let call = |name: &str| {
        approval_response(&json!({"id":1,"method":"tools/call","params":{"name":name,"arguments":{"project":"test","approve":true}}})).unwrap()
    };
    assert_eq!(call("gh_publish")["error"]["code"], -32601);
    assert_eq!(
        call("airbase_preview_publication")["result"]["isError"],
        true
    );
}
