//! Local AIR EDA projection. No project-supplied address, credentials or upload.
use anyhow::{ensure, Context, Result};
use serde_json::{json, Map, Value};
use std::process::Command;
use url::Url;

fn key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 160
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}
fn get(path: &str) -> Result<Value> {
    let r = Command::new(if cfg!(target_os = "macos") {
        "/usr/bin/curl"
    } else {
        "curl"
    })
    .args([
        "-q",
        "--noproxy",
        "*",
        "--fail",
        "--silent",
        "--max-time",
        "12",
        "--max-filesize",
        "33554432",
        "--globoff",
    ])
    .arg(format!("http://127.0.0.1:18080/api/v1/projects{path}"))
    .output()?;
    ensure!(
        r.status.success(),
        "AIR EDA のローカル API (18080) で設計を開いてください"
    );
    Ok(serde_json::from_slice(&r.stdout)?)
}
fn pick(o: &Value, fields: &str) -> Value {
    Value::Object(
        fields
            .split_whitespace()
            .filter_map(|k| o.get(k).map(|v| (k.to_string(), v.clone())))
            .collect(),
    )
}
fn rows(o: &Value, fields: &str) -> Result<Value> {
    Ok(Value::Array(
        o.as_array()
            .context("Invalid AIR EDA data")?
            .iter()
            .map(|v| pick(v, fields))
            .collect(),
    ))
}
pub fn projects() -> Result<Value> {
    rows(&get("")?, "id name")
}
pub fn export(id: &str) -> Result<Value> {
    ensure!(key(id), "Invalid project ID");
    project(|path| get(&format!("/{id}{path}")))
}
fn project(load: impl Fn(&str) -> Result<Value>) -> Result<Value> {
    let p = load("")?;
    let mut h = pick(&load("/hierarchy")?, "top_module_id modules instances");
    h["modules"] = rows(
        &h["modules"],
        "id name interface_version port_count component_count instance_count",
    )?;
    let items = h["modules"].as_array().context("Modules")?;
    ensure!((1..=64).contains(&items.len()), "シート数は1〜64です");
    let (mut modules, mut sheets, mut symbols, mut footprints) =
        (Map::new(), Map::new(), Map::new(), Map::new());
    let mut credits = vec![];
    for item in items {
        let id = item["id"]
            .as_str()
            .filter(|x| key(x))
            .context("Invalid module")?;
        let path = format!("/modules/{id}");
        let mut m = pick(
            &load(&path)?,
            "id name interface_version ports components nets layout instances",
        );
        m["components"] = rows(&m["components"], "id refdes value footprint_ref symbol_ref")?;
        m["nets"] = rows(&m["nets"], "name endpoints")?;
        if m.get("ports").is_some() {
            m["ports"] = rows(&m["ports"], "id name direction signal_type width required")?;
        }
        m["layout"] = pick(
            &m["layout"],
            "components labels label_mirrors no_connects page wires instances",
        );
        for c in m["components"].as_array().context("Components")? {
            if let Some(k) = c["symbol_ref"]
                .as_str()
                .filter(|k| !k.is_empty() && !symbols.contains_key(*k))
            {
                let lib = &p["library"]["components"][k];
                ensure!(lib["symbol"].is_object(), "Missing symbol {k}");
                symbols.insert(k.to_string(),json!({"symbol":pick(&lib["symbol"],"designator_prefix name pins primitives units")}));
                if let Some(a) = lib.get("attribution") {
                    credits.push(a.clone())
                }
            }
        }
        modules.insert(id.to_string(), m);
        sheets.insert(
            id.to_string(),
            pick(
                &load(&(path + "/sheet"))?,
                "symbols wires junctions annotation_contacts labels pin_anchors hierarchy",
            ),
        );
    }
    let mut b = pick(&p["board"], "outline layer_count");
    for (k,f) in [
        ("parts","id component_id component_path source_key refdes footprint_ref x y layer rotation flipped"),
        ("traces","id layer width net_name x1 y1 x2 y2"),("vias","id x y diameter drill net_name"),
        ("zones","id layer net_name outline clearance edge_clearance thermal_relief spoke_width")]{
        b[k]=rows(&p["board"][k],f)?;
    }
    b["footprints"] = json!([]);
    for part in b["parts"].as_array().context("Parts")? {
        let k = part["footprint_ref"].as_str().context("Footprint")?;
        let fp = &p["library"]["footprints"][k];
        ensure!(fp.is_object(), "Missing footprint {k}");
        footprints.insert(
            k.to_string(),
            pick(fp, "width height origin body pads silk attribution"),
        );
    }
    let d = json!({"version":1,"name":p["name"],"modules":modules,"sheets":sheets,"symbols":symbols,"footprints":footprints,"credits":credits,"hierarchy":h,"board":b,
        "render":pick(&load("/board/render-model")?,"part_transforms copper_graphics pours silk mask outline outline_path pour_entries"),
        "pads":pick(&load("/board/pads")?,"pads part_transforms"),
        "connectivity":pick(&load("/board/connectivity")?,"nets open_connections part_transforms")});
    ensure!(
        p == load("")?,
        "生成中に設計が変更されました。再生成してください"
    );
    let raw = d.to_string().to_lowercase();
    ensure!(
        raw.len() <= 8388608
            && ![
                "/users/",
                "/home/",
                "file:",
                "bearer ",
                "private key",
                "github_pat_",
                "ghp_",
                "\"token\":",
                "\"password\":",
                "\"secret\":",
                "\"history\":",
                "\"supplier\":",
                "\"author\":"
            ]
            .iter()
            .any(|x| raw.contains(x)),
        "サイズまたは非公開情報を確認してください"
    );
    Ok(d)
}
pub fn handoff(repo: &str, commit: &str, digest: &str, slug: &str) -> Result<String> {
    let (owner, name) = repo.split_once('/').context("GitHub repository")?;
    ensure!(
        key(owner)
            && key(&name.replace('.', "-"))
            && name != "."
            && name != ".."
            && (slug.is_empty() || key(slug)),
        "GitHub URL または作品 ID を確認してください"
    );
    ensure!(
        commit.len() == 40
            && digest.len() == 64
            && commit
                .bytes()
                .chain(digest.bytes())
                .all(|b| b.is_ascii_hexdigit()),
        "Invalid pin"
    );
    let mut url = Url::parse("https://air-base-hub.com/prepare-design")?;
    url.query_pairs_mut()
        .append_pair("repo", repo)
        .append_pair("commit", commit)
        .append_pair("digest", digest)
        .append_pair("slug", slug);
    Ok(url.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn safe_destination() {
        let c = "a".repeat(40);
        let h = "b".repeat(64);
        assert!(handoff("user/repo", &c, &h, "sample")
            .unwrap()
            .starts_with("https://air-base-hub.com/prepare-design?"));
        for repo in ["../bad", "user/..", "user/path/x", "user/a?b", "user/abc#z"] {
            assert!(handoff(repo, &c, &h, "").is_err())
        }
        assert!(export("../../etc").is_err());
        assert_eq!(
            pick(&json!({"name":"test","token":"no"}), "name"),
            json!({"name":"test"})
        );
    }
}
