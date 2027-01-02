//! Read-only proposals for first registration. Never execute CAD expressions.
use super::*;
use std::io::{Cursor, Read};
pub(crate) mod geometry;
pub(crate) mod pose;
use pose::*;
fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn data(base: &Path, path: &str) -> Option<Vec<u8>> {
    read(&within(base, path).ok()?, 32 * 1024 * 1024).ok()
}
pub(crate) fn member(bytes: &[u8], path: &str, limit: u64) -> Option<Vec<u8>> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    let mut b = vec![];
    z.by_name(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut b)
        .ok()?;
    (b.len() as u64 <= limit).then_some(b)
}
fn unique<T>(mut a: Vec<T>) -> Option<T> {
    if a.len() == 1 {
        a.pop()
    } else {
        None
    }
}
fn paired(paths: &[String], p: &str, suffix: &str) -> String {
    let stem = &p[..p.len() - suffix.len()];
    unique(
        paths
            .iter()
            .filter(|x| {
                [".step", ".stp"]
                    .iter()
                    .any(|ext| x.eq_ignore_ascii_case(&format!("{stem}{ext}")))
            })
            .cloned()
            .collect(),
    )
    .unwrap_or_default()
}
struct Board {
    files: Value,
    mech: Value,
    hash: String,
    notes: Vec<String>,
}
fn board(
    base: &Path,
    paths: &[String],
    p: &str,
    steps: &BTreeMap<String, String>,
) -> Option<Board> {
    let mech: Value = serde_json::from_slice(&data(base, p)?).ok()?;
    if mech["schema"] != "air-eda.mechanical/1"
        || mech["frame"]["units"] != "mm"
        || list(&mech["parts"]).is_empty()
        || list(&mech["parts"]).len() > 5000
        || list(&mech["holes"]).len() > 10000
        || s(&mech["project_id"]).is_empty()
    {
        return None;
    }
    let mut notes = vec![];
    let mut options = vec![];
    let signature = |parts: &Value, key: &str| {
        list(parts)
            .iter()
            .map(|x| {
                (
                    s(&x["refdes"]).to_owned(),
                    s(&x[key]).to_owned(),
                    s(&x[if key == "footprint" { "side" } else { "layer" }]).to_owned(),
                )
            })
            .collect::<Vec<_>>()
    };
    let wanted = signature(&mech["parts"], "footprint")
        .into_iter()
        .map(|(r, f, l)| (r, f, l == "bottom"))
        .collect::<BTreeSet<_>>();
    if wanted.len() != list(&mech["parts"]).len()
        || wanted.iter().any(|(name, _, _)| name.is_empty())
    {
        return None;
    }
    for path in paths
        .iter()
        .filter(|x| x.to_ascii_lowercase().ends_with(".air-eda.zip"))
    {
        let Some(b) = data(base, path) else { continue };
        let Some(m) = member(&b, "manifest.json", 2_000_000)
            .and_then(|v| serde_json::from_slice::<Value>(&v).ok())
        else {
            continue;
        };
        if m["format"] != "air-eda-project" || m["project_id"] != mech["project_id"] {
            continue;
        }
        let Ok(v) = design::eda(&b) else { continue };
        let parts = signature(&v["parts"], "footprint_ref")
            .into_iter()
            .map(|(r, f, l)| (r, f, l == "back"))
            .collect::<BTreeSet<_>>();
        if parts == wanted && parts.len() == list(&v["parts"]).len() {
            options.push(path.clone())
        }
    }
    let eda = unique(options).unwrap_or_default();
    if eda.is_empty() {
        notes.push("プロジェクトIDと部品構成から基板の版を一意に選べません".into())
    }
    let same = paired(paths, p, ".mech.json");
    let step = if steps
        .get(&same)
        .is_some_and(|h| h == s(&mech["step_sha256"]))
    {
        same
    } else {
        unique(
            steps
                .iter()
                .filter(|(_, h)| *h == s(&mech["step_sha256"]))
                .map(|(k, _)| k.clone())
                .collect(),
        )
        .unwrap_or_default()
    };
    if step.is_empty() {
        notes.push("機構データと一致する基板 STEP がありません".into())
    }
    let mut candidates = paths
        .iter()
        .filter(|v| {
            v.rsplit('/')
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case("bom.csv"))
        })
        .map(|v| {
            (
                v.split('/')
                    .zip(p.split('/'))
                    .take_while(|(a, b)| a == b)
                    .count(),
                v,
            )
        })
        .collect::<Vec<_>>();
    candidates.sort();
    let bom = if let Some((_, b)) = candidates
        .pop()
        .filter(|(n, _)| !candidates.last().is_some_and(|x| x.0 == *n))
    {
        b.to_string()
    } else {
        notes.push("設計 BOM を選択してください".into());
        String::new()
    };
    Some(Board {
        hash: s(&mech["step_sha256"]).into(),
        files: json!({"board":eda,"mech":p,"step":step,"bom":bom,"cad":"","shell":""}),
        mech,
        notes,
    })
}
struct Candidate {
    proposal: Value,
    rank: u8,
}
fn candidates(
    base: &Path,
    paths: &[String],
    boards: &[Board],
    cad: &str,
) -> Option<Vec<Vec<Candidate>>> {
    let bytes = data(base, cad)?;
    let (doc, hash) = design::document(&bytes).ok()?;
    if doc["units"] != "mm" {
        return None;
    }
    let sites = geometry::sites(&doc);
    let shell = paired(paths, cad, ".sc");
    let mut all = vec![];
    for b in boards {
        let mut found = vec![];
        let mut add = |id: String, m: Matrix, source: &str, rank: u8, notes: Vec<String>| {
            let mut files = b.files.clone();
            files["cad"] = json!(cad);
            files["shell"] = json!(shell);
            let rules = geometry::rules(&b.mech, &sites, m);
            let mut notes = notes;
            if !sites.is_empty() && rules.as_object().is_some_and(|r| r.is_empty()) {
                notes.push(
                    "対応する開口や取付ボスを特定できません。搭載位置を確認してください".into(),
                );
            }
            let proposal = json!({"id":id,"name":b.mech["project_id"],"files":files,"offset":m[3],"rotation":angles(m),"rules":rules,"recognition":{"instance":id,"source":source,"notes":notes,"cadHash":hash,"mechanical":b.mech["mechanical_fingerprint"],"stepHash":b.hash,"design":b.mech["project_id"]}});
            found.push(Candidate { rank, proposal });
        };
        let step = s(&b.files["step"]);
        let mut matched = false;
        for f in list(&doc["features"])
            .iter()
            .filter(|f| f["type"] == "import" && f["suppressed"] != true)
        {
            let Some(component) = f["component"].as_u64() else {
                continue;
            };
            let blob = s(&f["step_blob"]);
            let embedded = if blob.starts_with("blobs/") {
                member(&bytes, blob, 32 * 1024 * 1024).map(|v| digest(&v))
            } else {
                None
            };
            let exact = embedded.as_ref() == Some(&b.hash);
            let filename = s(&f["file"]).rsplit(['/', '\\']).next();
            // Identical exports of distinct designs require an explicit name match.
            if exact
                && boards.iter().filter(|x| x.hash == b.hash).count() > 1
                && (filename != step.rsplit('/').next()
                    || boards
                        .iter()
                        .filter(|x| s(&x.files["step"]).rsplit('/').next() == filename)
                        .count()
                        != 1)
            {
                continue;
            }
            if !exact && boards.iter().any(|x| embedded.as_ref() == Some(&x.hash)) {
                continue;
            }
            if !exact
                && (step.is_empty()
                    || filename != step.rsplit('/').next()
                    || boards
                        .iter()
                        .filter(|x| s(&x.files["step"]).rsplit('/').next() == filename)
                        .count()
                        != 1)
            {
                continue;
            }
            matched = true;
            let Some(poses) = instances(&doc, component) else {
                continue;
            };
            if poses.len() > 32 {
                return None;
            }
            for (path, m) in poses {
                let mut notes = b.notes.clone();
                if !exact {
                    notes.push(if embedded.is_some(){"CAD 内と現在の基板 STEP のハッシュが異なります。取込版を確認してください"}else{"CAD 内の基板 STEP は未照合です。取込版を確認してください"}.into())
                }
                if shell.is_empty() {
                    notes.push("筐体 STEP が未選択です".into())
                }
                add(
                    format!("occ{path}"),
                    m,
                    "SolidCraft アセンブリ",
                    if exact { 3 } else { 2 },
                    notes,
                );
            }
        }
        if !matched && !step.is_empty() {
            let poses = geometry::fit(&b.mech, &sites);
            let mut scored: Vec<_> = poses
                .into_iter()
                .take(33)
                .map(|m| {
                    (
                        geometry::rules(&b.mech, &sites, m)
                            .as_object()
                            .unwrap()
                            .len(),
                        m,
                    )
                })
                .collect();
            scored.sort_by_key(|v| v.0);
            if scored.len() <= 32 {
                let best = scored.pop();
                if let Some((n, m)) = best.filter(|(n, _)| scored.last().is_none_or(|v| v.0 < *n)) {
                    let mut notes = b.notes.clone();
                    notes.push(format!(
                        "取付穴と開口など {n} 点から推定。向きと高さを確認してください"
                    ));
                    add(
                        format!("fit-{}", token(&b.hash)),
                        m,
                        "取付穴とボスの照合",
                        1,
                        notes,
                    );
                }
            }
        }
        all.push(found)
    }
    Some(all)
}
pub fn discover(base: &Path) -> Option<Value> {
    let paths = design::sources(base).ok()?;
    let select = |suffix: &str| {
        paths
            .iter()
            .filter(|p| p.to_ascii_lowercase().ends_with(suffix))
            .collect::<Vec<_>>()
    };
    let mechanical = select(".mech.json");
    if mechanical.is_empty()
        || mechanical.len() > 32
        || select(".sc").len() > 32
        || paths.len() > 512
    {
        return None;
    }
    let steps = paths
        .iter()
        .filter(|p| {
            matches!(
                p.rsplit('.')
                    .next()
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .as_str(),
                "step" | "stp"
            )
        })
        .filter_map(|p| Some((p.clone(), digest(&data(base, p)?))))
        .collect();
    let boards: Vec<_> = mechanical
        .into_iter()
        .filter_map(|p| board(base, &paths, p, &steps))
        .collect();
    let mut groups: Vec<Vec<Vec<Candidate>>> = (0..boards.len()).map(|_| vec![]).collect();
    for cad in select(".sc") {
        if let Some(v) = candidates(base, &paths, &boards, cad) {
            for (group, items) in groups.iter_mut().zip(v) {
                if !items.is_empty() {
                    group.push(items)
                }
            }
        }
    }
    let mut result = vec![];
    let mut ids = BTreeSet::new();
    for (b, mut group) in boards.into_iter().zip(groups) {
        let rank = |v: &Vec<Candidate>| v.iter().map(|x| x.rank).max().unwrap_or_default();
        group.sort_by_key(rank);
        let best = group.pop();
        if let Some(items) = best.filter(|v| group.last().is_none_or(|prev| rank(prev) < rank(v))) {
            for c in items {
                let mut v = c.proposal;
                let key = format!(
                    "{}-{}",
                    &digest(s(&v["files"]["cad"]).as_bytes())[..8],
                    s(&v["id"])
                );
                if !ids.insert(key.clone()) {
                    return None;
                }
                v["id"] = json!(key);
                result.push(v);
            }
        } else {
            let mut notes = b.notes;
            notes.push("配置を一意に決定できません。設計元と位置合わせで指定してください".into());
            result.push(json!({"id":format!("unplaced-{}",&digest(s(&b.files["mech"]).as_bytes())[..10]),"name":b.mech["project_id"],"files":b.files,"offset":[0,0,0],"rotation":[0,0,0],"rules":{},"recognition":{"source":"配置未確定","notes":notes,"unplaced":true}}))
        }
    }
    if result.is_empty() || result.len() > 32 {
        return None;
    }
    // Assemblies in unrelated documents have no shared world frame.
    let frames: BTreeSet<_> = result
        .iter()
        .map(|v| s(&v["files"]["cad"]))
        .filter(|v| !v.is_empty())
        .collect();
    if frames.len() > 1 {
        for b in &mut result {
            b["recognition"]["notes"].as_array_mut()?.push(json!(
                "別の CAD 座標系の基板があります。異なる筐体間の干渉判定は保留します"
            ));
        }
    }
    let mut root = result.remove(0);
    root.as_object_mut()?.remove("id");
    root["boards"] = json!(result);
    (serde_json::to_vec(&root).ok()?.len() < 2_000_000).then_some(root)
}
