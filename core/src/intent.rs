//! Author-supplied intent takes precedence over reconstruction. No project writes.
use super::*;
use crate::recognition::{geometry, pose};
use air_sdk::design::{self as spec, Design, End, FILE};
const LIMIT: u64 = 1024 * 1024;
pub const HINT:&str="For design changes first call AIR DEV MCP recommend_design_skills with only task=pcb, cad, bom, multiboard or review. Read the returned guides before editing. Keep project data local. Check the ZIP before re-import and compare airbase_part_impact before and after.";
pub fn guidance(task: &str) -> Value {
    let guide = match task {
        "pcb" | "bom" => "air-pcb-integration",
        "cad" => "air-mechanical-integration",
        "multiboard" => "air-multiboard-design",
        "product" => "air-design-intent",
        _ => "air-design-review",
    };
    json!({"tool":"recommend_design_skills","arguments":{"task":task},"uri":format!("skill://{guide}/SKILL.md"),"instructions":HINT})
}
pub fn guide() -> Value {
    json!({"guidance":guidance("product"),"path":FILE,"instructions":include_str!("../skills/air-design-intent/SKILL.md"),"schema":serde_json::from_str::<Value>(spec::SCHEMA).unwrap(),"example":serde_json::from_str::<Value>(spec::EXAMPLE).unwrap()})
}
pub fn exists(base: &Path) -> bool {
    base.join(FILE).symlink_metadata().is_ok()
}
fn parse(base: &Path, draft: Option<&str>) -> Result<(Design, String)> {
    let raw = match draft {
        Some(v) => v.to_owned(),
        None => String::from_utf8(read(&within(base, FILE)?, LIMIT)?)?,
    };
    ensure!(raw.len() <= LIMIT as usize, "air-design.json exceeds 1 MiB");
    let d = spec::parse(&raw).map_err(anyhow::Error::msg)?;
    let mut paths = BTreeSet::new();
    for b in &d.boards {
        for (role, path) in &b.files {
            within(base, path)?;
            let lower = path.to_ascii_lowercase();
            ensure!(
                match role.as_str() {
                    "board" => lower.ends_with(".air-eda.zip"),
                    "mech" => lower.ends_with(".mech.json"),
                    "cad" => lower.ends_with(".sc"),
                    "shell" | "step" => lower.ends_with(".step") || lower.ends_with(".stp"),
                    "bom" => lower.ends_with(".csv"),
                    _ => false,
                },
                "{}: invalid {} extension",
                b.id,
                role
            );
            paths.insert(path);
        }
    }
    ensure!(paths.len() <= 128, "Too many source files");
    Ok((d, digest(raw.as_bytes())))
}
fn project(d: &Design, hash: &str, old: &Value) -> Value {
    let mut rows = vec![];
    for b in &d.boards {
        let prev = if b.id == "main" {
            Some(old)
        } else {
            old["boards"]
                .as_array()
                .and_then(|a| a.iter().find(|x| x["id"] == b.id))
        };
        let mut files = json!({"board":"","cad":"","step":"","shell":"","mech":"","bom":""});
        for (k, v) in &b.files {
            files[k] = json!(v)
        }
        let mut rules = json!({});
        for c in &b.constraints {
            rules[&c.reference] = json!(c);
        }
        let pose = b.pose.as_ref();
        let mut row = json!({"id":b.id,"name":b.name,"files":files,"offset":pose.map(|p|p.offset).unwrap_or_default(),"rotation":pose.map(|p|p.rotation).unwrap_or_default(),"rules":rules,
 "recognition":{"source":FILE,"instance":pose.and_then(|p|p.occurrence.as_ref()),"notes":[],"unplaced":pose.is_none()}});
        if let Some(previous) = prev {
            for key in ["plan", "baseline"] {
                if previous.get(key).is_some() {
                    row[key] = previous[key].clone()
                }
            }
        }
        rows.push(row);
    }
    let mut root = rows.remove(0);
    root["boards"] = json!(rows);
    root["intentHash"] = json!(hash);
    root
}
pub fn initial(base: &Path) -> Result<Value> {
    let (d, h) = parse(base, None)?;
    Ok(project(&d, &h, &Value::Null))
}
pub fn watch(base: &Path) -> String {
    if !exists(base) {
        return String::new();
    }
    let Ok((d, mut key)) = parse(base, None) else {
        return "invalid".into();
    };
    for path in d.boards.iter().flat_map(|b| b.files.values()) {
        let meta = within(base, path)
            .ok()
            .and_then(|p| p.symlink_metadata().ok())
            .map(|m| (m.len(), m.modified().ok()));
        key.push_str(&format!("{meta:?}"));
    }
    digest(key.as_bytes())
}
pub fn state(base: &Path, old: &Value) -> Value {
    if !exists(base) && old.get("intentHash").is_none() {
        if old["files"]["board"]
            .as_str()
            .is_some_and(|p| !p.is_empty())
        {
            return json!({"missing":true,"error":"air-design.json が未作成です。設計意図を記録してください。","guidance":guidance("product"),"watch":watch(base)});
        }
        return Value::Null;
    }
    check(base, old, None)
        .unwrap_or_else(|e| json!({"guidance":guidance("product"),"error":format!("{FILE}: {e}"),"watch":watch(base)}))
}
fn label(e: &End) -> String {
    format!("{}:{}", e.board, e.pin)
}
fn reference(e: &End) -> String {
    format!("{}:{}", e.board, e.pin.split('.').next().unwrap())
}
fn point(v: &Value) -> Option<[f64; 3]> {
    Some([v[0].as_f64()?, v[1].as_f64()?, v[2].as_f64().unwrap_or(0.)])
}
fn transform(p: &spec::Pose) -> pose::Matrix {
    let [a, b, c] = p.rotation.map(f64::to_radians);
    let mut m = pose::ID;
    for v in &mut m[..3] {
        for (i, j, t) in [(1, 2, a), (2, 0, b), (0, 1, c)] {
            let (sn, cs) = t.sin_cos();
            (v[i], v[j]) = (cs * v[i] - sn * v[j], sn * v[i] + cs * v[j]);
        }
    }
    m[3] = p.offset;
    m
}
fn occurrence(doc: &Value, id: &str) -> Option<pose::Matrix> {
    let leaf = id.rsplit('-').next()?.parse::<u64>().ok()?;
    let component = doc["occurrences"]
        .as_array()?
        .iter()
        .find(|o| o["id"] == leaf)?["component"]
        .as_u64()?;
    pose::instances(doc, component)?
        .into_iter()
        .find(|(path, _)| format!("occ{path}") == id)
        .map(|(_, m)| m)
}
fn array(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
pub fn check(base: &Path, old: &Value, draft: Option<&str>) -> Result<Value> {
    let (d, hash) = parse(base, draft)
        .map_err(|e| anyhow::anyhow!("{e} — {HINT} skill://air-design-intent/SKILL.md"))?;
    let mut issues = vec![];
    let mut hashes = BTreeMap::new();
    let mut pins: BTreeMap<String, String> = BTreeMap::new();
    let mut changed = BTreeSet::new();
    let mut features = BTreeMap::new();
    let mut limits = 256 * 1024 * 1024u64;
    let mut cache = BTreeMap::new();
    let mut integrity = BTreeMap::new();
    let mut imports = BTreeMap::new();
    for b in &d.boards {
        let mut pcb = Value::Null;
        let mut cad = Value::Null;
        let mut mech = Value::Null;
        let mut note = |r: &str, msg: String| {
            let key = if r.is_empty() {
                b.id.clone()
            } else {
                format!("{}:{r}", b.id)
            };
            changed.insert(key.clone());
            issues.push(json!({"item":key,"message":msg}));
        };
        if !b.files.contains_key("board") {
            note("", "基板の設計元が未指定です".into());
        }
        if b.files.contains_key("cad") && b.constraints.is_empty() {
            note("", "CAD と基板の対応条件が未登録です".into());
        }
        if b.pose.is_none() {
            note("", "搭載位置が未指定です".into())
        }
        for (role, path) in &b.files {
            let essential = matches!(role.as_str(), "board" | "mech" | "cad");
            if !cache.contains_key(path) {
                let result = (|| -> Result<Value> {
                    let data = read(&within(base, path)?, limits.min(32 * 1024 * 1024))?;
                    ensure!(!data.is_empty(), "空のファイル");
                    limits -= data.len() as u64;
                    hashes.insert(path.clone(), digest(&data));
                    Ok(match role.as_str() {
                        "board" => {
                            let status = archive::check(&data).unwrap_or_else(
                                |err| json!({"integrity":"failed","error":err.to_string()}),
                            );
                            integrity.insert(path.clone(), status);
                            design::eda(&data)?
                        }
                        "cad" => {
                            let doc = design::document(&data)?.0;
                            for f in array(&doc["features"])
                                .iter()
                                .filter(|v| v["type"] == "import" && v["suppressed"] != true)
                                .take(64)
                            {
                                let Some(name) =
                                    f["step_blob"].as_str().filter(|s| s.starts_with("blobs/"))
                                else {
                                    continue;
                                };
                                let Some(component) = f["component"].as_u64() else {
                                    continue;
                                };
                                if let Some(bytes) =
                                    recognition::member(&data, name, limits.min(32 * 1024 * 1024))
                                {
                                    limits -= bytes.len() as u64;
                                    imports.insert((path.clone(), component), digest(&bytes));
                                }
                            }
                            doc
                        }
                        "mech" => serde_json::from_slice(&data)?,
                        _ => Value::Null,
                    })
                })();
                cache.insert(path.clone(), result.map_err(|e| e.to_string()));
            }
            match &cache[path] {
                Ok(v) if essential => match role.as_str() {
                    "board" => pcb = v.clone(),
                    "cad" => cad = v.clone(),
                    _ => mech = v.clone(),
                },
                Err(e) => note("", format!("{path} を読み込めません。{e}")),
                _ => {}
            }
            if let Some(msg) = integrity.get(path).and_then(|v| v["error"].as_str()) {
                note("", format!("{path} の再取込不可　{msg}"));
            }
            if !d.hashes.contains_key(path) {
                note("", format!("設計記録にハッシュがありません　{path}"));
            }
            if d.hashes
                .get(path)
                .is_some_and(|h| hashes.get(path) != Some(h))
            {
                note("", format!("設計記録後に変更されたファイル　{path}"))
            }
        }
        if let Some(step) = b.files.get("step") {
            if !mech.is_null()
                && mech["step_sha256"].as_str() != hashes.get(step).map(String::as_str)
            {
                note("", "機構データと基板 STEP の版を確認".into())
            }
        }
        if !cad.is_null() && cad["units"] != "mm" {
            note("", "CAD の単位を確認".into());
            cad = Value::Null
        }
        if !mech.is_null()
            && (mech["frame"]["units"] != "mm" || mech["schema"] != "air-eda.mechanical/1")
        {
            note("", "機構データの形式を確認".into());
            mech = Value::Null
        }
        if let Some(p) = &b.pose {
            if let Some(id) = &p.occurrence {
                if let (Some(path), Some(step), Some(leaf)) = (
                    b.files.get("cad"),
                    b.files.get("step"),
                    id.rsplit('-').next().and_then(|v| v.parse::<u64>().ok()),
                ) {
                    if let Some(component) = array(&cad["occurrences"])
                        .iter()
                        .find(|o| o["id"] == leaf)
                        .and_then(|o| o["component"].as_u64())
                    {
                        if imports
                            .get(&(path.clone(), component))
                            .is_some_and(|h| Some(h) != hashes.get(step))
                        {
                            note("", "CAD 内の取込 STEP と基板 STEP の内容が異なります。版を確認してください".into())
                        }
                    }
                }
                let expected = transform(p);
                match occurrence(&cad, id) {
                    Some(m)
                        if m.iter()
                            .flatten()
                            .zip(expected.iter().flatten())
                            .all(|(a, b)| (a - b).abs() < 1e-5) => {}
                    Some(_) => note("", format!("{id} の CAD 配置と宣言が不一致")),
                    None => note("", format!("{id} の CAD 搭載情報を確認できません")),
                }
            }
        }
        for p in array(&pcb["pins"]) {
            if let (Some(pin), Some(net)) = (p["key"].as_str(), p["net"].as_str()) {
                let key = format!("{}:{pin}", b.id);
                if pins.get(&key).is_some_and(|old| old != net) {
                    note(pin, "同一端子に複数の信号があります".into());
                    pins.insert(key, String::new());
                } else {
                    pins.insert(key, net.into());
                }
            }
        }
        let sites = geometry::sites(&cad);
        for c in &b.constraints {
            let r = &c.reference;
            features.insert(format!("{}:{r}", b.id), c.feature.clone());
            if !array(&pcb["parts"]).iter().any(|v| v["refdes"] == *r) {
                note(r, "基板の部品を確認できません".into())
            }
            if array(&cad["features"])
                .iter()
                .filter(|v| v["name"] == c.feature && v["suppressed"] != true)
                .count()
                != 1
            {
                note(r, format!("CAD 形状 {} を一意に確認できません", c.feature))
            }
            let mounting = array(&mech["holes"])
                .iter()
                .find(|v| v["mounting"] == true && v["refdes"] == *r)
                .and_then(|v| point(&v["center"]));
            let origin = mounting.or_else(|| {
                array(&mech["parts"])
                    .iter()
                    .find(|v| v["refdes"] == *r)
                    .and_then(|v| point(&v["origin"]))
            });
            if let (Some(p), Some(pt)) = (&b.pose, origin) {
                let actual = pose::apply(transform(p), pt);
                if mounting.is_some() && c.axis.contains('z') {
                    if let Some(z) = geometry::support_z(&sites, &c.feature, c.at) {
                        let gap = (actual[2] - z).abs();
                        if gap > c.tolerance + 1e-6 {
                            note(r, format!(
                                "{} 支持面 Z {z:.3} と取付穴基準 Z {:.3} の差 {gap:.3} mm（許容 {} mm）",
                                c.feature, actual[2], c.tolerance
                            ));
                        }
                    }
                }
                let delta = (0..3)
                    .filter(|&i| c.axis.contains(["x", "y", "z"][i]))
                    .map(|i| (actual[i] - c.at[i]).powi(2))
                    .sum::<f64>()
                    .sqrt();
                if delta > c.tolerance + 1e-6 {
                    note(
                        r,
                        format!(
                            "{} から {:.3} mm のずれ（許容 {} mm）",
                            c.feature, delta, c.tolerance
                        ),
                    )
                }
            } else {
                note(r, "基準位置を未照合".into())
            }
        }
    }
    let mut links = vec![];
    for l in &d.links {
        let mut errors = vec![];
        for e in [&l.from, &l.to] {
            let key = label(e);
            if pins.get(&key) != Some(&e.net) {
                changed.insert(reference(e));
                errors.push(format!(
                    "{key}　期待 {} ／ 回路 {}",
                    e.net,
                    pins.get(&key).map(String::as_str).unwrap_or("未確認")
                ));
            }
        }
        links.push(json!({"id":l.id,"kind":l.kind,"from":l.from,"to":l.to,"errors":errors}));
    }
    let task = if integrity.values().any(|v| v["integrity"] == "failed") {
        "pcb"
    } else if d.boards.len() > 1 {
        "multiboard"
    } else if d.boards.iter().any(|b| !b.files.contains_key("board")) {
        "product"
    } else if d
        .boards
        .iter()
        .any(|b| b.pose.is_none() || (b.files.contains_key("cad") && b.constraints.is_empty()))
    {
        "cad"
    } else {
        "review"
    };
    let affected = propagate(&links, changed);
    let proposal = project(&d, &hash, old);
    let evidence = digest(&serde_json::to_vec(&(&hash, &hashes))?);
    let removed: Vec<_> = array(&old["boards"])
        .iter()
        .filter_map(|v| v["id"].as_str())
        .filter(|id| !d.boards.iter().any(|b| b.id == *id))
        .collect();
    Ok(
        json!({"guidance":guidance(task),"archives":integrity,"watch":watch(base),"evidence":evidence,"digest":hash,"hashes":hashes,"issues":issues,"pending":d.pending,"links":links,"affected":affected,"features":features,"proposal":proposal,"removed":removed,"sync":old["intentHash"]!=hash,"scope":"Declared geometry and pin mappings only. No manufacturing or electrical approval."}),
    )
}
// Review scope propagates through connectors, without asserting electrical continuity.
pub fn propagate(links: &[Value], seeds: BTreeSet<String>) -> BTreeSet<String> {
    let mut graph: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for link in links {
        let key = |e: &Value| {
            format!(
                "{}:{}",
                e["board"].as_str().unwrap_or(""),
                e["pin"].as_str().unwrap_or("").split('.').next().unwrap()
            )
        };
        let a = key(&link["from"]);
        let b = key(&link["to"]);
        graph.entry(a.clone()).or_default().push(b.clone());
        graph.entry(b).or_default().push(a);
    }
    let mut result = seeds;
    let mut queue: Vec<_> = result.iter().cloned().collect();
    for k in graph.keys() {
        if result.contains(k.split(':').next().unwrap()) && result.insert(k.clone()) {
            queue.push(k.clone())
        }
    }
    while let Some(k) = queue.pop() {
        for v in graph.get(&k).into_iter().flatten() {
            if result.insert(v.clone()) {
                queue.push(v.clone())
            }
        }
    }
    result
}
