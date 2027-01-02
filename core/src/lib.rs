//! Portable PDM state. All paths supplied by repositories are data, never commands.
use anyhow::{bail, ensure, Context, Result};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};
use uuid::Uuid;
mod bridge;
pub mod archive;
pub mod design;
pub mod intent;
pub mod recognition;
pub mod review;
mod dev_mcp;
pub mod integrations;
pub mod mcp;
pub mod products;
pub mod publication;
pub mod showcase;
pub use integrations::*;

pub use air_sdk::{Manifest, Module, Part};
pub fn root(dir: &str) -> Result<PathBuf> {
    let r = fs::canonicalize(dir)?;
    ensure!(
        r.is_dir() && r.parent().is_some(),
        "プロジェクトフォルダを指定してください"
    );
    Ok(r)
}
pub fn within(base: &Path, rel: &str) -> Result<PathBuf> {
    ensure!(
        !rel.is_empty()
            && !rel.contains(['\\', ':', '\0'])
            && !rel.starts_with('/')
            && !rel
                .split('/')
                .any(|s| matches!(s, "" | "." | ".." | ".git" | ".airbase")),
        "不正な相対パス: {rel}"
    );
    let mut p = base.to_owned();
    for c in Path::new(rel).components() {
        ensure!(matches!(c, Component::Normal(_)), "relative path required");
        p.push(c);
        if let Ok(m) = p.symlink_metadata() {
            ensure!(!m.is_symlink(), "シンボリックリンクは禁止です")
        }
    }
    Ok(p)
}
pub fn read(p: &Path, limit: u64) -> Result<Vec<u8>> {
    use std::io::Read;
    let meta = p.symlink_metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= limit,
        "通常ファイルまたはサイズ上限を確認してください"
    );
    let mut b = Vec::new();
    fs::File::open(p)?.take(limit + 1).read_to_end(&mut b)?;
    ensure!(b.len() as u64 <= limit, "ファイルが大きすぎます");
    Ok(b)
}
fn files(base: &Path, dir: &Path, out: &mut Vec<String>) -> Result<()> {
    ensure!(
        dir.strip_prefix(base)?.components().count() < 48,
        "深すぎるフォルダです"
    );
    for f in fs::read_dir(dir)? {
        let f = f?;
        let n = f.file_name();
        let n = n.to_string_lossy();
        if n.starts_with('.')
            || matches!(
                &*n,
                "target" | "node_modules" | "build" | "dist" | "__pycache__" | "vendor"
            )
        {
            continue;
        }
        let p = f.path();
        let ty = f.file_type()?;
        if ty.is_dir() {
            files(base, &p, out)?
        } else if ty.is_file() {
            ensure!(
                out.len() < 50000,
                "対象が多すぎます。サブフォルダを選んでください"
            );
            out.push(
                p.strip_prefix(base)?
                    .to_str()
                    .context("UTF-8 paths required")?
                    .replace('\\', "/"),
            )
        }
    }
    Ok(())
}
fn token(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(90)
        .collect();
    let t = t.trim_matches('-');
    if t.is_empty() {
        "project".into()
    } else {
        t.into()
    }
}
pub fn detect(base: &Path) -> Result<Vec<Module>> {
    let mut all = vec![];
    files(base, base, &mut all)?;
    all.sort();
    let mut modules = vec![];
    let mut ids = BTreeSet::new();
    for path in all {
        let lower = path.to_ascii_lowercase();
        let name = lower.rsplit('/').next().unwrap();
        let provider = if lower.ends_with(".air-eda.zip") {
            "air-eda"
        } else if name == "manifest.json"
            && read(&base.join(&path), 2_000_000)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .is_some_and(|v| v["format"] == "air-eda-project")
        {
            "air-eda"
        } else if lower.ends_with(".sc") {
            "solidcraft"
        } else if lower.ends_with(".glb") || lower.ends_with(".stl") {
            "model"
        } else if lower.ends_with(".scenario.json")
            || lower.ends_with(".air-sim.json")
            || name == "scenario.json"
            || lower.ends_with(".sync.json")
            || lower.ends_with("-sync.json")
        {
            "air-sim"
        } else if matches!(
            name,
            "platformio.ini"
                | "cargo.toml"
                | "package.json"
                | "cmakelists.txt"
                | "pyproject.toml"
                | "sdkconfig"
        ) || lower.ends_with(".ino")
            || lower.ends_with(".bin")
            || (lower.split('/').any(|s| matches!(s, "firmware" | "src" | "main"))
                && matches!(name.rsplit('.').next(), Some("c" | "cpp" | "rs" | "h" | "hpp")))
        {
            "code"
        } else {
            continue;
        };
        let stem = token(&path);
        let mut id = stem.clone();
        let mut i = 1;
        while !ids.insert(id.clone()) {
            i += 1;
            id = format!("{stem}-{i}")
        }
        modules.push(Module {
            id,
            provider: provider.into(),
            path,
            depends_on: vec![],
        });
    }
    Ok(modules)
}
fn meta(base: &Path) -> Result<PathBuf> {
    let dir = base.join(".airbase");
    if let Ok(m) = dir.symlink_metadata() {
        ensure!(m.is_dir(), ".airbase は通常のフォルダにしてください")
    }
    Ok(dir.join(air_sdk::MANIFEST_FILE))
}
fn digest(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
pub fn load(base: &Path) -> Result<(Manifest, String)> {
    let p = meta(base)?;
    let (mut v, rev) = if p.try_exists()? {
        let b = read(&p, 4_194_304)?;
        (serde_json::from_slice::<Value>(&b)?, digest(&b))
    } else {
        let title = base.file_name().unwrap().to_string_lossy();
        (
            json!({"title":title,"slug":token(&title),"visibility":"private","governance_mode":"local_git","modules":detect(base)?}),
            String::new(),
        )
    };
    if rev.is_empty() {
        if intent::exists(base) {
            if let Ok(product)=intent::initial(base){v["product"]=product}
        } else if let Some(candidate) = recognition::discover(base) {
            v["product"] = candidate;
        }
    }
    ensure!(v.is_object(), "JSON object required");
    let version = v["schema_version"].as_str().unwrap_or("1.0");
    ensure!(matches!(version, "1.0" | "2.0"), "未対応のプロジェクト形式");
    if version == "1.0" && v.get("id").is_none() {
        v["id"] = json!(Uuid::new_v4().to_string());
    }
    v["schema_version"] = json!(air_sdk::VERSION);
    let m: Manifest = serde_json::from_value(v)?;
    validate(base, &m)?;
    Ok((m, rev))
}
pub fn validate(base: &Path, m: &Manifest) -> Result<()> {
    Uuid::parse_str(&m.id)?;
    ensure!(
        m.extra.get("schema_version") == Some(&json!(air_sdk::VERSION))
            && !m.title.trim().is_empty()
            && !m.slug.is_empty(),
        "Invalid manifest"
    );
    let mut ids = BTreeSet::new();
    for x in &m.modules {
        ensure!(
            ids.insert(&x.id)
                && !x.id.is_empty()
                && x.id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b)),
            "ID が重複または不正: {}",
            x.id
        );
        ensure!(
            matches!(
                x.provider.as_str(),
                "air-eda" | "solidcraft" | "air-sim" | "code" | "model"
            ),
            "未対応の製品"
        );
        ensure!(
            x.depends_on.iter().collect::<BTreeSet<_>>().len() == x.depends_on.len(),
            "依存先が重複しています"
        );
        within(base, &x.path)?;
    }
    let mut done = BTreeSet::new();
    while done.len() < ids.len() {
        let before = done.len();
        for x in &m.modules {
            if x.depends_on.iter().all(|d| done.contains(d)) {
                done.insert(x.id.clone());
            }
        }
        ensure!(done.len() > before, "依存先が存在しないか循環しています");
    }
    for p in &m.parts {
        ensure!(
            ids.contains(&p.module) && !p.mpn.trim().is_empty() && p.qty > 0,
            "部品の所属・型番・数量を確認してください"
        )
    }
    Ok(())
}
pub fn save(base: &Path, m: &Manifest, rev: &str) -> Result<()> {
    validate(base, m)?;
    if rev.is_empty() && intent::exists(base) {
        let p=intent::initial(base)?;
        ensure!(m.extra.get("product").is_some_and(|v|v["intentHash"]==p["intentHash"]),"air-design.json が更新されました。再読込してください");
    }
    let p = meta(base)?;
    let dir = p.parent().unwrap();
    fs::create_dir_all(dir)?;
    let temp = dir.join("project.json.lock");
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .context("保存中です。ロックを確認してください")?;
    let result = (|| {
        let old = if p.try_exists()? {
            read(&p, 4_194_304)?
        } else {
            vec![]
        };
        ensure!(
            if rev.is_empty() {
                !p.try_exists()?
            } else {
                digest(&old) == rev
            },
            "他のアプリで変更されました。再読込してください"
        );
        if !old.is_empty() {
            let v: Value = serde_json::from_slice(&old)?;
            if let Some(id) = v.get("id") {
                ensure!(id == &m.id, "ID の変更は禁止です")
            }
        }
        let buf = serde_json::to_vec_pretty(m)?;
        ensure!(buf.len() < 4_194_304, "manifest too large");
        f.write_all(&buf)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&temp, p)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
pub fn module<'a>(m: &'a Manifest, id: &str) -> Result<&'a Module> {
    m.modules
        .iter()
        .find(|x| x.id == id)
        .context("モジュールがありません")
}
pub fn hashes(base: &Path, m: &Manifest) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::<String, String>::new();
    while out.len() < m.modules.len() {
        let prev = out.len();
        for x in &m.modules {
            if out.contains_key(&x.id) || x.depends_on.iter().any(|d| !out.contains_key(d)) {
                continue;
            }
            let p = within(base, &x.path)?;
            if !p.exists() || x.depends_on.iter().any(|d| out[d].is_empty()) {
                out.insert(x.id.clone(), String::new());
                continue;
            }
            let mut h = Sha256::new();
            h.update(serde_json::to_vec(x)?);
            for part in m.parts.iter().filter(|a| a.module == x.id) {
                h.update(serde_json::to_vec(part)?)
            }
            for d in &x.depends_on {
                h.update(out[d].as_bytes())
            }
            let mut inputs = vec![];
            if p.is_dir() {
                files(base, &p, &mut inputs)?
            } else if x.provider == "air-eda" && p.file_name().unwrap() == "manifest.json" {
                let archive: Value = serde_json::from_slice(&read(&p, 2_000_000)?)?;
                let dir = p.parent().unwrap();
                inputs.push(x.path.clone());
                if let Some(list) = archive["files"].as_object() {
                    for f in list.keys() {
                        let src = within(dir, f)?;
                        inputs.push(
                            src.strip_prefix(base)?
                                .to_str()
                                .context("UTF-8")?
                                .to_string(),
                        )
                    }
                }
                if inputs.iter().any(|s| !base.join(s).is_file()) {
                    out.insert(x.id.clone(), String::new());
                    continue;
                }
            } else {
                inputs.push(x.path.clone())
            }
            inputs.sort();
            for path in inputs {
                let file = within(base, &path)?;
                ensure!(file.is_file(), "通常ファイルを指定してください");
                h.update(serde_json::to_vec(&path)?);
                let mut content = Sha256::new();
                std::io::copy(&mut fs::File::open(file)?, &mut content)?;
                h.update(content.finalize());
            }
            out.insert(x.id.clone(), format!("{:x}", h.finalize()));
        }
        ensure!(out.len() > prev, "依存関係を確認してください");
    }
    Ok(out)
}
pub fn bom(m: &Manifest, count: u32) -> Result<Value> {
    ensure!(count > 0, "製造数が必要です");
    let mut totals = BTreeMap::<(&str, &str, &str, &str, &str), u64>::new();
    for p in &m.parts {
        ensure!(p.qty>0 && !p.mpn.trim().is_empty(), "部品の数量・型番を確認してください");
        let unit = if p.unit.is_empty() { "個" } else { &p.unit };
        let n = totals.entry((&p.mpn, &p.supplier, unit, &p.purchase_url, &p.reference)).or_default();
        *n = n
            .checked_add(p.qty as u64 * count as u64 + p.spare as u64)
            .context("数量超過")?
    }
    let rows: Vec<_> = totals
        .into_iter()
        .map(|((mpn, supplier, unit, purchase_url, reference), qty)| json!({"mpn":mpn,"supplier":supplier,"qty":qty,"unit":unit,"purchase_url":purchase_url,"reference":reference}))
        .collect();
    Ok(json!({"ebom":m.parts,"mbom":rows,"units":count}))
}
pub fn catalog() -> Result<Connection> {
    let dir = home()?.join(".airbase-desktop");
    fs::create_dir_all(&dir)?;
    let c = Connection::open(dir.join("catalog.sqlite3"))?;
    c.execute_batch("CREATE TABLE IF NOT EXISTS recent(path TEXT PRIMARY KEY,title TEXT NOT NULL,id TEXT NOT NULL, remote TEXT,opened INTEGER DEFAULT 0)")?;
    Ok(c)
}
pub fn remember(base: &Path, m: &Manifest) -> Result<()> {
    catalog()?.execute(
        "INSERT OR REPLACE INTO recent VALUES(?,?,?,?,CAST(strftime('%s','now') AS INTEGER))",
        params![base.to_str(), m.title, m.id, remote(base).ok()],
    )?;
    Ok(())
}
pub fn recent() -> Result<Value> {
    let c = catalog()?;
    let mut q =
        c.prepare("SELECT path,title,id,remote FROM recent ORDER BY opened DESC,rowid DESC")?;
    let rows=q.query_map([],|r|Ok(json!({"path":r.get::<_,String>(0)?,"title":r.get::<_,String>(1)?,"id":r.get::<_,String>(2)?,"remote":r.get::<_,Option<String>>(3)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!(rows))
}
pub fn inspect(base: &Path) -> Result<Value> {
    let (m, rev) = load(base)?;
    let h = hashes(base, &m)?;
    let stamp = if h.is_empty() || h.values().any(String::is_empty) {
        String::new()
    } else {
        digest(&serde_json::to_vec(&(&h, &m.primary_mcu))?)
    };
    let affected: Vec<_> = h
        .iter()
        .filter(|(id, v)| v.is_empty() || m.reviewed.get(*id) != Some(*v))
        .map(|(id, _)| id)
        .collect();
    Ok(
        json!({"intent":intent::state(base,m.extra.get("product").unwrap_or(&Value::Null)),"sources":design::sources(base).unwrap_or_default(),"path":base,"manifest":m,"revision":rev,"hashes":h,"stamp":stamp,"affected":affected,"git":status(base),"remote":remote(base).ok()}),
    )
}
pub mod release;
pub mod approval;
pub mod client_setup;
