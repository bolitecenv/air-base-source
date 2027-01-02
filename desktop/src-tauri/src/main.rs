mod github;
mod session;
use airbase::*;
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::Manager;
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_dialog::DialogExt;
#[derive(Default)]
struct Pending(Mutex<Option<Value>>);
fn route(app: &tauri::AppHandle, raw: &str) {
    let decoded = if raw == "airbase://recent" || raw == "airbase://recent/" {
        json!({"recent":true})
    } else if let Ok(v) = request(raw) {
        v
    } else {
        return;
    };
    *app.state::<Pending>().0.lock().unwrap() = Some(decoded);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
fn run(app: tauri::AppHandle, op: &str, a: Value) -> Result<Value> {
    let get = |k: &str| a[k].as_str().context("Missing argument");
    match op {
        "agent_list" | "agent_refresh" | "agent_change" => return client_setup::manage_agents(&a, op),
        "client_list" | "client_change" => return client_setup::run(&a, op=="client_change"),
        "approval_receipt" => return approval::acknowledge(get("nonce")?, &a["result"]),
        "public_catalog" => return showcase::public_catalog(),
        "community" => {
            open_external(&showcase::catalog_url(get("id")?)?, None)?;
            return Ok(Value::Null);
        }
        "pending" => {
            let pending = app.state::<Pending>().0.lock().unwrap().take();
            if let Some(mut link) = pending {
                if let Some(repo) = link["repo"].as_str() {
                    if let Some(path) = showcase::resolve(repo)? {
                        link["localProject"] = json!(path);
                    }
                }
                return Ok(link);
            }
            return Ok(approval::poll()?.unwrap_or_default())
        }
        "stop" => {
            app.state::<Mutex<session::Session>>()
                .lock()
                .unwrap()
                .stop()?;
            return Ok(Value::Null);
        }
        "mcp" => {
            return Ok(
                json!({"command":std::env::current_exe()?,"products":products::integrations(a["probe"]==true)}),
            )
        }
        "gh_inspect" | "gh_create" | "gh_publish" => return github::run(&app,op,&a),
        "review_projects" => return publication::projects(),
        "review_export" => return publication::export(get("id")?),
        "review_handoff" => {
            let url =
                publication::handoff(get("repo")?, get("commit")?, get("digest")?, get("slug")?)?;
            if a["open"] == true {
                open_external(&url, None)?;
            }
            return Ok(json!(url));
        }
        "review_repo" => {
            let slug = get("slug")?;
            ensure!(
                !slug.is_empty()
                    && slug.len() <= 160
                    && slug
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)),
                "掲載IDを確認してください"
            );
            let out = std::process::Command::new(if cfg!(target_os = "macos") {
                "/usr/bin/curl"
            } else {
                "curl"
            })
            .args([
                "-q",
                "--fail",
                "--silent",
                "--max-time",
                "12",
                "--max-filesize",
                "2097152",
            ])
            .arg(format!("https://air-base-hub.com/api/v1/projects/{slug}"))
            .output()?;
            ensure!(
                out.status.success(),
                "掲載済みの作品が見つかりません。新規の場合は新規作品を選択してください。"
            );
            let p: Value = serde_json::from_slice(&out.stdout)?;
            return Ok(p["project"]["github_url"].clone());
        }
        "review_save" => {
            use std::io::Write;
            let raw = get("raw")?;
            let index = get("index")?;
            ensure!(
                raw.len() <= 8388608 && index.len() <= 524288,
                "ファイルサイズを確認してください"
            );
            let Some(folder) = app.dialog().file().blocking_pick_folder() else {
                return Ok(Value::Null);
            };
            let out = folder.into_path()?.join("air-base-hub");
            std::fs::create_dir(&out).context("保存先に air-base-hub が存在するか、書き込めません。別のフォルダを選択してください")?;
            for (file, content) in [("main.view.json", raw), ("design.json", index)] {
                std::fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(out.join(file))?
                    .write_all(content.as_bytes())?;
            }
            return Ok(json!(out));
        }
        "list" => return recent(),
        "forget" => {
            catalog()?.execute("DELETE FROM recent WHERE path=?", [get("path")?])?;
            return recent();
        }
        "pick" | "clone" => {
            let Some(f) = app.dialog().file().blocking_pick_folder() else {
                return Ok(Value::Null);
            };
            let dir = root(f.into_path()?.to_str().context("UTF-8 path")?)?;
            let dest = if op == "clone" {
                clone_repo(&dir, get("repo")?)?
            } else {
                dir
            };
            let view = inspect(&dest)?;
            if op == "clone" && view["revision"].as_str().is_some_and(|r| !r.is_empty()) {
                remember(&dest, &serde_json::from_value(view["manifest"].clone())?)?;
            }
            return Ok(view);
        }
        "eda" => return inspect(&eda_root(get("folder")?)?),
        "publish" | "draft_url" => {
            let url = publish_from(
                get("title")?,
                get("description")?,
                a["source"].as_str().unwrap_or_default(),
            )?;
            if op == "draft_url" {
                return Ok(json!(url));
            }
            open_external(&url, None)?;
            return Ok(Value::Null);
        }
        _ => {}
    }
    let dir = root(get("path")?)?;
    match op {
        "inspect" => inspect(&dir),
        "intent_watch" => Ok(json!(intent::watch(&dir))),
        "review" => {
            let m: Manifest = serde_json::from_value(a["manifest"].clone())?;
            validate(&dir, &m)?;
            return review::review(&dir, &m);
        }
        "source" => {
            let rel = get("file")?;
            let bytes = design::design_bytes(&dir, rel)?;
            let lower = rel.to_lowercase();
            if lower.ends_with(".air-eda.zip") {
                return design::eda(&bytes);
            }
            if lower.ends_with(".sc") {
                return design::solidcraft(&bytes);
            }
            if lower.ends_with(".step") || lower.ends_with(".stp") {
                return Ok(json!(STANDARD.encode(bytes)));
            }
            if lower.ends_with(".mech.json") {
                return Ok(serde_json::from_slice(&bytes)?);
            }
            ensure!(
                lower.ends_with(".csv") || lower.ends_with("spec.md"),
                "対象外の形式"
            );
            Ok(json!(String::from_utf8(bytes)?))
        }
        "detect" => Ok(json!(detect(&dir)?)),
        "save" => {
            let mut m: Manifest = serde_json::from_value(a["manifest"].clone())?;
            validate(&dir, &m)?;
            if a["review"] == true {
                m.reviewed = hashes(&dir, &m)?;
                ensure!(
                    m.reviewed.values().all(|v| !v.is_empty()),
                    "不足ファイルがあります"
                )
            }
            if let Some(hash) = a["intentDigest"].as_str() {
                ensure!(
                    intent::initial(&dir)?["intentHash"] == hash,
                    "air-design.json が更新されました。再読込してください"
                );
            }
            save(&dir, &m, get("revision")?)?;
            remember(&dir, &m)?;
            inspect(&dir)
        }
        "bom" => bom(
            &serde_json::from_value(a["manifest"].clone())?,
            serde_json::from_value(a["units"].clone())?,
        ),
        "cad_files" | "open_cad" => {
            let (m, rev) = load(&dir)?;
            ensure!(
                rev == get("revision")?,
                "構成が変更されました。再読込してください"
            );
            if op == "open_cad" {
                return Ok(json!(open_cad(
                    &dir,
                    module(&m, get("id")?)?,
                    get("file")?
                )?));
            }
            let mut groups = json!({});
            for x in &m.modules {
                if x.provider != "code" && x.provider != "solidcraft" {
                    continue;
                }
                let entries = cad_files(&dir, x)?;
                if !entries.is_empty() {
                    groups[&x.id] = json!(entries);
                }
            }
            Ok(groups)
        }
        "model" => {
            let (m, _) = load(&dir)?;
            let x = module(&m, get("id")?)?;
            let name = x.path.to_lowercase();
            ensure!(
                x.provider == "model" && (name.ends_with(".glb") || name.ends_with(".stl")),
                "STL / GLB only"
            );
            Ok(json!(
                STANDARD.encode(read(&within(&dir, &x.path)?, 32 * 1024 * 1024)?)
            ))
        }
        "launch" | "simulate" => {
            let (m, rev) = load(&dir)?;
            ensure!(
                rev == get("revision")?,
                "構成が変更されました。再読込してください"
            );
            let x = module(&m, get("id")?)?;
            if x.provider == "air-sim" {
                let args = simulation_args(&dir, &m, x)?;
                if args[0] == "web" {
                    return Ok(json!(app
                        .state::<Mutex<session::Session>>()
                        .lock()
                        .unwrap()
                        .start(&args)?));
                }
            }
            let result = launch(&dir, &m, &x.id, op == "simulate")?;
            if op == "simulate" && x.provider == "air-eda" {
                let data: Value = serde_json::from_str(&result)?;
                let summary = data["candidates"]
                    .as_object()
                    .context("VP 解析結果なし")?
                    .iter()
                    .map(|(k, v)| format!("{} {}件", k, v.as_array().map_or(0, Vec::len)))
                    .collect::<Vec<_>>();
                return Ok(json!(format!("VP 信号候補 · {}", summary.join(" / "))));
            }
            Ok(json!(result))
        }
        "pull" | "push" | "release" => {
            ensure!(remote(&dir)? == get("remote")?, "Git remote changed");
            Ok(json!(sync(&dir, op, a["tag"].as_str().unwrap_or(""))?))
        }
        _ => anyhow::bail!("Unsupported command"),
    }
}
#[tauri::command]
async fn pdm(app: tauri::AppHandle, op: String, args: Value) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || run(app, &op, args).map_err(|e| format!("{e:#}")))
        .await
        .map_err(|e| e.to_string())?
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|s| s=="--prepare-publication"){
        if args.len()!=2 {eprintln!("Usage: --prepare-publication <registered title or ID>");std::process::exit(2)}
        match approval::request_preview(&args[1]){Ok(v)=>println!("{v}"),Err(e)=>{eprintln!("{e:#}");std::process::exit(1)}}
        return;
    }
    if args.first().is_some_and(|s| s == "--mcp") {
        if let Err(e) = mcp::start(&args[1..]) {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
        return;
    }
    tauri::Builder::default()
        .manage(Pending(Mutex::new(
            if args.first().map(String::as_str) == Some("--project") {
                args.get(1)
                    .and_then(|x| root(x).ok())
                    .map(|path| json!({"localProject":path}))
            } else {
                None
            },
        )))
        .manage(Mutex::new(session::Session::default()))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_deep_link::init())
        .setup(|app| {
            let h = app.handle().clone();
            app.deep_link().on_open_url(move |event| {
                for u in event.urls() {
                    route(&h, u.as_str())
                }
            });
            if let Some(urls) = app.deep_link().get_current()? {
                for u in urls {
                    route(app.handle(), u.as_str())
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![pdm])
        .build(tauri::generate_context!())
        .expect("AIR BASE")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                let _ = app
                    .state::<Mutex<session::Session>>()
                    .lock()
                    .unwrap()
                    .stop();
            }
        });
}
