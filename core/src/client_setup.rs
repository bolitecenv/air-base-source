// Only manage exact, known server entries. Never send raw settings to the webview.
use super::*;
use jsonc_parser::cst::{CstInputValue as Input, CstRootNode};
use std::sync::Mutex;
use toml_edit::{DocumentMut, Item, Table};
static LOCK: Mutex<()> = Mutex::new(());
const URL: &str = "https://mcp.air-base-hub.com/mcp";
const INVALID: &str = "設定を安全に編集できません。クライアントの設定を確認してください。";
const CHANGED: &str = "設定が変更されました。再読み込みしてください。";

fn path(home: &Path, client: &str) -> Result<PathBuf> {
    Ok(home.join(match client {
        "Codex" => ".codex/config.toml",
        "Antigravity" => ".gemini/config/mcp_config.json",
        "Claude Code" => ".claude.json",
        "Cursor" => ".cursor/mcp.json",
        "VS Code" => "Library/Application Support/Code/User/mcp.json",
        _ => anyhow::bail!("不明なクライアント"),
    }))
}
fn definition(client: &str, kind: &str, scope: &str, exe: &Path) -> Result<(&'static str, Value)> {
    let typed = matches!(client, "Claude Code" | "VS Code");
    if kind == "dev" {
        return Ok((
            if client == "Codex" {
                "air_dev_public"
            } else {
                "air-dev-mcp"
            },
            if typed {
                json!({"type":"http","url":URL})
            } else if client == "Antigravity" {
                json!({"serverUrl":URL})
            } else {
                json!({"url":URL})
            },
        ));
    }
    let (name, arg) = match kind {
        "preview" => ("air-base-preview", "--approval"),
        "project" if !scope.is_empty() && scope != "--catalog" => ("airbase-project", scope),
        _ => anyhow::bail!("プロジェクトを選択してください"),
    };
    let mut v = json!({"command":exe,"args":["--mcp",arg]});
    if typed {
        v["type"] = json!("stdio")
    }
    Ok((name, v))
}
fn input(v: &Value) -> Result<Input> {
    Ok(match v {
        Value::String(s) => Input::String(s.clone()),
        Value::Array(a) => Input::Array(a.iter().map(input).collect::<Result<_>>()?),
        Value::Object(m) => Input::Object(
            m.iter()
                .map(|(k, v)| Ok((k.clone(), input(v)?)))
                .collect::<Result<_>>()?,
        ),
        _ => anyhow::bail!(INVALID),
    })
}
fn json_edit(raw: &str, client: &str, name: &str, want: &Value) -> Result<(String, String)> {
    let opts = jsonc_parser::ParseOptions {
        allow_comments: client == "VS Code",
        allow_trailing_commas: client == "VS Code",
        allow_loose_object_property_names: false,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
    };
    let doc = CstRootNode::parse(if raw.trim().is_empty() { "{}" } else { raw }, &opts)
        .ok()
        .context(INVALID)?;
    let obj = doc.object_value().context(INVALID)?;
    let key = if client == "VS Code" {
        "servers"
    } else {
        "mcpServers"
    };
    let mut expected = doc.to_serde_value().context(INVALID)?;
    ensure!(
        obj.properties().len() == expected.as_object().context(INVALID)?.len(),
        INVALID
    );
    if expected.get(key).is_none() {
        expected[key] = json!({});
    }
    let servers = obj.object_value_or_create(key).context(INVALID)?;
    let map = expected[key].as_object_mut().context(INVALID)?;
    ensure!(servers.properties().len() == map.len(), INVALID);
    let state = if let Some(old) = map.get(name) {
        if old != want
            && !(client == "Antigravity"
                && name == "air-dev-mcp"
                && (old == &json!({"url":URL})
                    || old == &json!({"serverUrl":URL,"disabled":false})))
        {
            return Ok(("conflict".into(), String::new()));
        }
        let prop = servers.get(name).context(INVALID)?;
        ensure!(
            prop.object_value().context(INVALID)?.properties().len()
                == old.as_object().context(INVALID)?.len(),
            INVALID
        );
        prop.remove();
        map.remove(name);
        "registered"
    } else {
        servers.append(name, input(want)?);
        map.insert(name.into(), want.clone());
        "absent"
    };
    let next = doc.to_string();
    ensure!(
        CstRootNode::parse(&next, &opts)
            .ok()
            .and_then(|x| x.to_serde_value())
            == Some(expected),
        INVALID
    );
    Ok((state.into(), next))
}
fn toml_edit_config(raw: &str, name: &str, want: &Value) -> Result<(String, String)> {
    let mut doc = raw.parse::<DocumentMut>().ok().context(INVALID)?;
    let root = doc.as_table_mut();
    if !root.contains_key("mcp_servers") {
        let mut t = Table::new();
        t.set_implicit(true);
        root.insert("mcp_servers", Item::Table(t));
    }
    let servers = root
        .get_mut("mcp_servers")
        .and_then(Item::as_table_mut)
        .context(INVALID)?;
    let state = if let Some(old) = servers.get(name) {
        let Some(table) = old.as_table_like() else {
            return Ok(("conflict".into(), String::new()));
        };
        let same = table.len() == want.as_object().unwrap().len()
            && table.iter().all(|(k, v)| {
                if let Some(a) = v.as_array() {
                    return want[k].as_array().is_some_and(|args| {
                        a.len() == args.len()
                            && a.iter()
                                .zip(args)
                                .all(|(x, y)| x.as_str().is_some() && x.as_str() == y.as_str())
                    });
                }
                v.as_str().is_some() && v.as_str() == want[k].as_str()
            });
        if !same {
            return Ok(("conflict".into(), String::new()));
        }
        servers.remove(name);
        "registered"
    } else {
        let mut t = Table::new();
        for (k, v) in want.as_object().context(INVALID)? {
            let val = if let Some(a) = v.as_array() {
                let mut args = toml_edit::Array::new();
                for s in a {
                    args.push(s.as_str().context(INVALID)?)
                }
                toml_edit::value(args)
            } else {
                toml_edit::value(v.as_str().context(INVALID)?)
            };
            t.insert(k, val);
        }
        servers.insert(name, Item::Table(t));
        "absent"
    };
    let next = doc.to_string();
    ensure!(next.parse::<DocumentMut>().is_ok(), INVALID);
    Ok((state.into(), next))
}
fn read(file: &Path) -> Result<String> {
    match fs::symlink_metadata(file) {
        Ok(m) => {
            ensure!(m.is_file() && m.len() < 8 * 1024 * 1024, INVALID);
            Ok(fs::read_to_string(file)?)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.into()),
    }
}
fn save(file: &Path, before: &str, after: &str) -> Result<()> {
    let parent = file.parent().context(INVALID)?;
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(after.as_bytes())?;
    tmp.as_file().sync_all()?;
    ensure!(read(file)? == before, CHANGED);
    tmp.persist(file)?;
    Ok(())
}
fn claude(home: &Path, name: &str, want: &Value, add: bool) -> Result<()> {
    let cli = [
        home.join(".local/bin/claude"),
        "/opt/homebrew/bin/claude".into(),
        "/usr/local/bin/claude".into(),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .context("Claude Code CLI が見つかりません")?;
    let mut cmd = std::process::Command::new(cli);
    cmd.current_dir(home).args([
        "mcp",
        if add { "add-json" } else { "remove" },
        "--scope",
        "user",
        name,
    ]);
    if add {
        cmd.arg(want.to_string());
    }
    ensure!(
        cmd.output()?.status.success(),
        "Claude Code の設定操作に失敗しました"
    );
    Ok(())
}
fn edit(client: &str, raw: &str, name: &str, want: &Value) -> Result<(String, String)> {
    if client == "Codex" {
        toml_edit_config(raw, name, want)
    } else {
        json_edit(raw, client, name, want)
    }
}
pub fn run(a: &Value, write: bool) -> Result<Value> {
    let _guard = LOCK.lock().map_err(|_| anyhow::anyhow!(INVALID))?;
    let home = std::env::home_dir().context(INVALID)?;
    let exe = std::env::current_exe()?;
    let client = a["client"].as_str().context(INVALID)?;
    let file = path(&home, client)?;
    let raw = read(&file)?;
    let scope = a["scope"].as_str().unwrap_or("");
    if !scope.is_empty() {
        ensure!(
            Path::new(scope).is_absolute()
                && recent()?
                    .as_array()
                    .context(INVALID)?
                    .iter()
                    .any(|p| p["path"] == scope),
            "登録済みのプロジェクトを選択してください"
        );
    }
    let mut rows = Vec::new();
    for kind in ["dev", "preview", "project"] {
        if kind == "project" && scope.is_empty() {
            continue;
        }
        let (name, want) = definition(client, kind, scope, &exe)?;
        let (mut state, next) = edit(client, &raw, name, &want)?;
        if kind == "dev" && matches!(client, "Codex" | "Antigravity") {
            let act = write && a["kind"] == "reads";
            let plan = public::plan(
                &home,
                client,
                &raw,
                state == "registered",
                if act {
                    Some(a["action"].as_str().context(INVALID)?)
                } else {
                    None
                },
            );
            if act {
                plan?.context(CHANGED)?;
                return Ok(Value::Null);
            }
            match plan{
                Ok(Some(row))=>{
                    if row["state"]=="registered" {
                        ensure!(!(write && a["kind"]=="dev"),"先に公開設計の許可を解除してください");
                        if client=="Codex"{state="registered".into()}
                    }
                    rows.push(row)
                },
                Err(_)=>rows.push(json!({"kind":"reads","name":"public-design","state":"conflict","definition":{}})),
                _=>{}
            }
        }
        if write && a["kind"] == kind {
            let add = state == "absent";
            ensure!(
                (add && a["action"] == "add") || (state == "registered" && a["action"] == "remove"),
                CHANGED
            );
            if client == "Claude Code" {
                ensure!(read(&file)? == raw, CHANGED);
                claude(&home, name, &want, add)?;
            } else {
                save(&file, &raw, &next)?;
            }
            let new = edit(client, &read(&file)?, name, &want)?.0;
            ensure!(new == if add { "registered" } else { "absent" }, CHANGED);
            return Ok(Value::Null);
        }
        rows.push(json!({"name":name,"kind":kind,"state":state,"definition":want}));
    }
    ensure!(!write, INVALID);
    if rows[0]["kind"] == "reads" {
        rows.swap(0, 1);
    }
    Ok(json!({"file":file,"rows":rows}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        for client in ["Codex", "Antigravity", "Claude Code", "VS Code", "Cursor"] {
            let original=match client {
    "Codex"=>"# keep\n[mcp_servers.other]\nurl = 'https://example.org'\n",
    "VS Code"=>"{\n// keep\n\"servers\":{\"other\":{\"command\":\"keep\"},},\n\"inputs\":[],\n}",
    _=>r#"{"mcpServers":{"other":{"command":"keep"}},"inputs":[]}"#
   };
            for kind in ["dev", "preview", "project"] {
                let (key, want) = definition(
                    client,
                    kind,
                    "/tmp/project A",
                    Path::new("/Applications/AIR BASE"),
                )
                .unwrap();
                let (state, after) = edit(client, original, key, &want).unwrap();
                assert_eq!(state, "absent");
                assert!(after.contains("keep") && after.contains("other"));
                let (state, removed) = edit(client, &after, key, &want).unwrap();
                assert_eq!(state, "registered", "{client} {kind}");
                assert!(
                    removed.contains("keep") && removed.contains("other") && !removed.contains(key)
                );
                assert_eq!(
                    edit(client, &after, key, &json!({"url":"different"}))
                        .unwrap()
                        .0,
                    "conflict"
                );
                assert_eq!(edit(client, &removed, key, &want).unwrap().0, "absent");
                assert_eq!(edit(client, "", key, &want).unwrap().0, "absent");
            }
        }
    }
    #[test]
    fn preserve_unknown_and_stale() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config");
        fs::write(&file, "changed").unwrap();
        assert!(save(&file, "old", "test").is_err());
        assert_eq!(read(&file).unwrap(), "changed");
        assert!(path(dir.path(), "other").is_err());
        assert!(json_edit("{bad", "Cursor", "air-dev-mcp", &json!({"url":URL})).is_err());
        assert!(json_edit(
            r#"{"servers":{},"servers":{}}"#,
            "VS Code",
            "test",
            &json!({"url":URL})
        )
        .is_err());
        assert_eq!(
            toml_edit_config(
                "[mcp_servers.air_dev_public]\nurl='https://mcp.air-base-hub.com/mcp'\nother=true",
                "air_dev_public",
                &json!({"url":URL})
            )
            .unwrap()
            .0,
            "conflict"
        );
    }
}

mod agents;
mod public;
pub use agents::manage as manage_agents;
