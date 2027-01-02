//! Snapshot based, board-scoped review shared by desktop and read-only MCP.
use super::*;
use std::io::Cursor;

type Set = BTreeSet<String>;
type Map<K, T> = BTreeMap<K, T>;
fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn ids(data: &[u8]) -> Result<Map<String, String>> {
    let mut rd = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(data);
    let header = rd.headers()?.clone();
    let col = header
        .iter()
        .position(|x| matches!(x, "Designator" | "References" | "RefDes" | "参照番号"))
        .context("参照番号の列がありません")?;
    let value = header.iter().position(|x| matches!(x, "Comment" | "Value"));
    let mut out = Map::new();
    for row in rd.records() {
        let row = row?;
        for name in row[col]
            .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
            .filter(|x| !x.is_empty() && !x.starts_with('('))
        {
            let r = name.rsplit('/').next().unwrap();
            ensure!(
                out.insert(
                    r.to_string(),
                    value.map(|i| row[i].to_string()).unwrap_or_default()
                )
                .is_none(),
                "参照番号が重複: {r}"
            );
        }
    }
    Ok(out)
}
fn gerber(data: &[u8]) -> Result<()> {
    let z = zip::ZipArchive::new(Cursor::new(data))?;
    ensure!(z.len() <= 4096, "Gerber ZIP の項目過多");
    let files: Vec<_> = z.file_names().map(str::to_ascii_lowercase).collect();
    for (name, extensions) in [
        ("銅箔", &[".gtl", ".gbl"][..]),
        ("外形", &[".gm1", ".gko", ".gml"][..]),
        ("ドリル", &[".drl", ".xln"][..]),
    ] {
        ensure!(
            files
                .iter()
                .any(|n| extensions.iter().any(|e| n.ends_with(e))),
            "{name} が見つかりません"
        );
    }
    Ok(())
}
fn file(base: &Path, rel: &str) -> Result<Vec<u8>> {
    read(&within(base, rel)?, 32 * 1024 * 1024)
}
fn board(base: &Path, m: &Manifest, c: &Value, key: &str) -> Result<Value> {
    let f = &c["files"];
    let plan = &c["plan"];
    let mut findings = vec![];
    let mut report = |kind: &str, r: &str, msg: String| {
        findings.push(json!({"kind":kind,"reference":r,"message":msg}))
    };
    for note in arr(&c["recognition"]["notes"]) {
        report("mechanical", "", s(note).to_string());
    }
    let mut hashes = Map::new();
    let mut assembly = Map::new();
    let mut cpl = Map::new();
    let mut excluded = Map::new();
    let mut design = Map::new();
    let mut eda = Value::Null;
    let mut mech = Value::Null;
    for (role, ext) in [
        ("board", ".air-eda.zip"),
        ("bom", ".csv"),
        ("mech", ".mech.json"),
        ("step", ".step"),
        ("cad", ".sc"),
        ("shell", ".step"),
        ("gerber", ".zip"),
        ("assembly", ".csv"),
        ("cpl", ".csv"),
        ("excluded", ".csv"),
        ("print", ".3mf"),
    ] {
        let rel = if matches!(role, "gerber" | "assembly" | "cpl" | "excluded" | "print") {
            s(&plan[role])
        } else {
            s(&f[role])
        };
        if rel.is_empty() {
            if matches!(role, "board" | "bom" | "assembly" | "cpl" | "gerber") {
                report("production", "", format!("{role} 未選択"))
            }
            continue;
        }
        let parsed = (|| -> Result<()> {
            let lower = rel.to_lowercase();
            ensure!(
                lower.ends_with(ext) || (ext == ".step" && lower.ends_with(".stp")),
                "形式不一致"
            );
            let data = file(base, rel)?;
            ensure!(!data.is_empty(), "空ファイル");
            hashes.insert(role, digest(&data));
            match role {
                "board" => {
                    if let Err(e) = archive::check(&data) {
                        report("archive", "", format!("AIR EDA 再取込不可: {e}"));
                    }
                    eda = design::eda(&data)?;
                }
                "mech" => mech = serde_json::from_slice(&data)?,
                "bom" => design = ids(&data)?,
                "assembly" => assembly = ids(&data)?,
                "cpl" => cpl = ids(&data)?,
                "excluded" => excluded = ids(&data)?,
                "gerber" => gerber(&data)?,
                "print" => {
                    let z = zip::ZipArchive::new(Cursor::new(data))?;
                    ensure!(
                        z.file_names().any(|x| x.ends_with(".model")),
                        "3MF モデルなし"
                    );
                }
                _ => {}
            }
            Ok(())
        })();
        if let Err(e) = parsed {
            report("production", "", format!("{role} を確認: {e}"))
        }
    }
    if let Some(step) = hashes.get("step") {
        if step != s(&mech["step_sha256"]) {
            report("mechanical", "", "基板 STEP と機構情報を再出力".into())
        }
    }
    let mut refs = Map::new();
    let mut pins = Map::new();
    for p in arr(&eda["parts"]) {
        let r = s(&p["refdes"]);
        if r.is_empty() {
            continue;
        }
        ensure!(refs.insert(r, p).is_none(), "基板内で参照番号が重複: {r}");
    }
    for r in design.keys() {
        if !refs.contains_key(r.as_str()) {
            report("bom", r, "設計 BOM にだけ存在".into())
        }
    }
    let mut components = Map::new();
    for p in arr(&eda["components"]) {
        let r = s(&p["refdes"]);
        components.insert(r, p);
        if !refs.contains_key(r) {
            report("bom", r, "回路にあり基板にない部品".into())
        }
        if let Some(v) = design.get(r) {
            if !v.is_empty() && v != s(&p["value"]) {
                report("bom", r, "回路と設計 BOM の値が不一致".into())
            }
        }
    }
    for net in arr(&eda["pins"]) {
        pins.insert(s(&net["key"]), s(&net["net"]));
    }
    let mut parts = vec![];
    let units = plan["units"].as_u64().unwrap_or(1);
    ensure!((1..=1000000).contains(&units), "台数を確認");
    let mut orders: Map<String, (u64, Option<u64>, Option<u64>, Vec<String>)> = Map::new();
    for (&r, p) in &refs {
        if !design.contains_key(r) {
            report("bom", r, "設計 BOM に未掲載".into())
        }
        if !s(&plan["assembly"]).is_empty() && !s(&plan["cpl"]).is_empty() {
            let a = assembly.contains_key(r);
            let b = cpl.contains_key(r);
            let ex = excluded.contains_key(r);
            if ex && (a || b) {
                report("production", r, "実装と除外の指定が重複".into())
            }
            if !ex && (!a || !b) {
                report("production", r, "実装 BOM・CPL または除外指定を確認".into())
            }
            if let (Some(v), Some(d)) = (assembly.get(r), design.get(r)) {
                if !v.is_empty() && !d.is_empty() && v != d {
                    report("production", r, "実装 BOM と設計 BOM の値が不一致".into())
                }
            }
        }
        let g = arr(&mech["parts"])
            .iter()
            .find(|g| g["refdes"] == p["refdes"]);
        let quote = &plan["quotes"][r];
        let old = &c["baseline"]["parts"][r];
        let value = components
            .get(r)
            .map(|v| s(&v["value"]))
            .unwrap_or_default();
        if !c["baseline"].is_null() {
            if old.is_null() {
                report("change", r, "追加部品。実装・開口と調達を確認".into())
            } else {
                if s(&old["value"]) != value {
                    report(
                        "change",
                        r,
                        format!("定数 {} → {value}。回路・調達を確認", s(&old["value"])),
                    )
                }
                if old["fp"] != p["footprint_ref"] {
                    report("change", r, "ランド・周辺部品・筐体を再確認".into())
                }
                if [
                    ("x", "x"),
                    ("y", "y"),
                    ("angle", "rotation"),
                    ("side", "layer"),
                ]
                .iter()
                .any(|(a, b)| {
                    old[*a].as_f64() != p[*b].as_f64() || old[*a].as_str() != p[*b].as_str()
                }) {
                    report(
                        "change",
                        r,
                        format!(
                            "位置・向き変更。{} を確認",
                            c["rules"][r]["target"]
                                .as_str()
                                .unwrap_or("周辺部品・機構出力")
                        ),
                    )
                }
            }
        }
        if let Some(q) = quote.as_object() {
            if !s(&quote["mpn"]).is_empty() {
                if s(&quote["footprint"]) != s(&p["footprint_ref"])
                    || s(&quote["footprint"]).is_empty()
                {
                    report("supply", r, "代替ランドの互換性を確認".into())
                }
                match (
                    quote["height"].as_f64(),
                    g.and_then(|x| x["height_mm"].as_f64()),
                ) {
                    (Some(h), Some(prev)) if h > prev => report(
                        "supply",
                        r,
                        format!("代替品が {:.2} mm 高い。筐体との隙間を再確認", h - prev),
                    ),
                    (Some(_), Some(_)) => {}
                    _ => report("supply", r, "代替品の高さが未照合".into()),
                }
                report("supply", r, "代替品の電気定格とピン互換性は未検証".into())
            }
            let id = format!(
                "{} / {}",
                s(&quote["supplier"]),
                quote["mpn"].as_str().filter(|x| !x.is_empty()).unwrap_or(r)
            );
            let cost = quote["yen"].as_u64();
            let stock = quote["stock"].as_u64();
            let entry = orders.entry(id).or_insert((0, cost, stock, vec![]));
            if (entry.1, entry.2) != (cost, stock) {
                report("supply", r, "同じ調達品の単価・在庫に矛盾".into());
                entry.1 = None;
                entry.2 = None;
            }
            entry.0 += units
                + q.get("spare")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    .min(1000000);
            entry.3.push(r.to_owned());
        }
        parts.push(json!({"ref":r,"value":value,"footprint":p["footprint_ref"],"height":g.map(|x|&x["height_mm"]),"dependency":c["rules"][r]["target"],"quote":quote}));
    }
    for r in assembly
        .keys()
        .chain(cpl.keys())
        .chain(excluded.keys())
        .collect::<SetRef>()
    {
        if !refs.contains_key(r.as_str()) {
            report("production", r, "製造資料にのみ存在".into())
        }
    }
    let mut purchases = vec![];
    for (id, (qty, price, stock, rs)) in orders {
        if stock.is_some_and(|v| v < qty) {
            report(
                "supply",
                &rs.join(", "),
                format!("在庫が {} 個不足", qty - stock.unwrap()),
            )
        }
        purchases.push(json!({"id":id,"qty":qty,"stock":stock,"subtotal":price.and_then(|n|n.checked_mul(qty)),"refs":rs}));
    }
    let mut scenarios = vec![];
    for x in &m.modules {
        let image = x
            .depends_on
            .iter()
            .filter_map(|id| {
                m.modules
                    .iter()
                    .find(|t| &t.id == id && t.provider == "code" && t.path.ends_with(".bin"))
            })
            .map(|t| t.path.as_str())
            .next()
            .unwrap_or("");
        if x.provider != "air-sim"
            || x.path != s(&plan["scenario"])
            || image != s(&plan["firmware"])
            || !x.depends_on.iter().any(|id| {
                m.modules
                    .iter()
                    .any(|t| &t.id == id && t.path == s(&f["board"]))
            })
        {
            continue;
        }
        let valid = simulation_args(base, m, x).is_ok();
        scenarios.push(json!({"id":x.id,"file":x.path,"valid":valid}));
        if !valid {
            report("firmware", "", "Virtual Platform の入力を確認".into())
        }
    }
    let mut firmware = Map::new();
    for name in ["firmware", "scenario"] {
        let path = s(&plan[name]);
        if path.is_empty() {
            continue;
        }
        if !(path.ends_with(if name == "firmware" { ".bin" } else { ".json" })) {
            report("firmware", "", format!("{name} 形式を確認"));
            continue;
        }
        match file(base, path) {
            Ok(b) if !b.is_empty() => {
                firmware.insert(name, digest(&b));
            }
            _ => report("firmware", "", format!("{name} 入力なし")),
        }
    }
    let stamp = json!({"files":hashes,"firmware":firmware,"pins":pins,"offset":c["offset"],"rotation":c["rotation"]});
    let prev = &plan["stamp"];
    if !prev.is_null() {
        if prev["files"] != stamp["files"]
            || prev["offset"] != stamp["offset"]
            || prev["rotation"] != stamp["rotation"]
        {
            report(
                "production",
                "",
                "照合基準から設計・出力または配置が変化。製造資料を再確認".into(),
            )
        }
        if prev["pins"] != stamp["pins"] {
            report(
                "firmware",
                "",
                "信号割り当てが変化。GPIO 定義・接続先・シナリオを確認".into(),
            )
        }
        if prev["firmware"] != stamp["firmware"] {
            report(
                "firmware",
                "",
                "ファームウェアまたはシナリオ変更。仮想試験を再実行".into(),
            )
        }
    } else {
        report("baseline", "", "製造・信号の比較基準なし".into())
    }
    for mapping in arr(&plan["bindings"]) {
        let pin = s(&mapping["pin"]);
        if pins.get(pin).copied() != Some(s(&mapping["net"])) {
            report(
                "firmware",
                pin,
                format!(
                    "{} の期待信号 {} と不一致",
                    s(&mapping["symbol"]),
                    s(&mapping["net"])
                ),
            )
        }
    }
    Ok(
        json!({"id":key,"name":c["name"],"stamp":stamp,"recognition":c["recognition"],"findings":findings,"parts":parts,"bindings":arr(&plan["bindings"]),"orders":purchases,"scenarios":scenarios,"counts":{"pcb":refs.len(),"assembly":assembly.len(),"cpl":cpl.len(),"excluded":excluded.len()},"scope":"Review only. No manufacturing approval, firmware execution or geometry verification."}),
    )
}
type SetRef<'a> = BTreeSet<&'a String>;
pub fn review(base: &Path, m: &Manifest) -> Result<Value> {
    let root = m
        .extra
        .get("product")
        .context("製品概要で設計元を設定してください")?;
    let mut seen = Set::new();
    let mut boards = vec![];
    ensure!(arr(&root["boards"]).len() < 32, "基板数の上限は32枚です");
    for (i, c) in std::iter::once(root)
        .chain(arr(&root["boards"]))
        .enumerate()
    {
        let key = if i == 0 { "main" } else { s(&c["id"]) };
        ensure!(
            !key.is_empty() && seen.insert(key.to_owned()),
            "基板ID重複または不足"
        );
        boards.push(board(base, m, c, key)?)
    }
    let mut declaration = intent::state(base, root);
    if let Some(state) = declaration
        .as_object_mut()
        .filter(|s| s.contains_key("affected"))
    {
        state.remove("proposal");
        let mut seeds: Set = arr(&state["affected"])
            .iter()
            .map(|v| s(v).to_owned())
            .collect();
        for b in &boards {
            for issue in arr(&b["findings"]).iter().filter(|i| i["kind"] == "change") {
                seeds.insert(format!("{}:{}", s(&b["id"]), s(&issue["reference"])));
            }
        }
        state.insert(
            "affected".into(),
            json!(intent::propagate(arr(&state["links"]), seeds)),
        );
    }
    let findings = boards.iter().flat_map(|b| arr(&b["findings"]));
    let task = if findings.clone().any(|f| f["kind"] == "archive") {
        "pcb"
    } else if findings.clone().any(|f| f["kind"] == "bom") {
        "bom"
    } else if boards.len() > 1 {
        "multiboard"
    } else {
        "review"
    };
    Ok(json!({"guidance":intent::guidance(task),"boards":boards,"intent":declaration}))
}
