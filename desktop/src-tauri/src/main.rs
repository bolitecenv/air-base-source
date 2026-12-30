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
        let _ = w.set_focus();
    }
}
fn run(app: tauri::AppHandle, op: &str, a: Value) -> Result<Value> {
    let get = |k: &str| a[k].as_str().context("Missing argument");
    match op {
        "pending" => {
            return Ok(app
                .state::<Pending>()
                .0
                .lock()
                .unwrap()
                .take()
                .unwrap_or_default())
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
            return inspect(&dest);
        }
        "eda" => return inspect(&eda_root(get("folder")?)?),
        "publish" => {
            let url = publish(get("title")?, get("description")?)?;
            open_external(&url, None)?;
            return Ok(Value::Null);
        }
        _ => {}
    }
    let dir = root(get("path")?)?;
    match op {
        "inspect" => inspect(&dir),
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
            save(&dir, &m, get("revision")?)?;
            remember(&dir, &m)?;
            inspect(&dir)
        }
        "bom" => bom(
            &serde_json::from_value(a["manifest"].clone())?,
            serde_json::from_value(a["units"].clone())?,
        ),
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
            Ok(json!(launch(&dir, &m, &x.id, op == "simulate")?))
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
    if args.first().is_some_and(|s| s == "--mcp") {
        if let Err(e) = mcp::start(&args[1..]) {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
        return;
    }
    tauri::Builder::default()
        .manage(Pending::default())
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
