//! Bounded read-only checks of AIR EDA v1 archives. Never extract paths.
use super::*;
use std::io::{Cursor, Read};
const MAX: usize = 64 * 1024 * 1024;
type Files = BTreeMap<String, String>;

fn validate(files: &Files) -> Result<String> {
    let m: Value = serde_json::from_str(
        files
            .get("manifest.json")
            .context("manifest.json がありません")?,
    )?;
    ensure!(
        m["format"] == "air-eda-project" && m["format_version"] == 1,
        "AIR EDA 形式・版が不明です"
    );
    let id = m["project_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("project_id 不足")?;
    let index = m["files"].as_object().context("manifest.json files 不足")?;
    ensure!(!index.contains_key("manifest.json"), "manifest 自己参照");
    for (name, expected) in index {
        let raw = files
            .get(name)
            .with_context(|| format!("ZIP 内のファイル不足 {name}"))?;
        ensure!(
            expected.as_str() == Some(digest(raw.as_bytes()).as_str()),
            "ZIP 内 SHA-256 不一致 {name}。AIR EDA から再出力してください"
        );
        if name.ends_with(".json") {
            serde_json::from_str::<Value>(raw)
                .with_context(|| format!("JSON 形式エラー {name}"))?;
        }
    }
    ensure!(
        files.len() == index.len() + 1,
        "manifest 未登録のファイルがあります"
    );
    Ok(id.to_owned())
}

pub fn check(data: &[u8]) -> Result<Value> {
    ensure!(data.len() <= MAX, "ZIP が64 MiBを超えています");
    let mut zip = zip::ZipArchive::new(Cursor::new(data))?;
    ensure!(zip.len() <= 20000, "ZIP 項目数超過");
    // ZipArchive can collapse duplicate names. Count original directory records too.
    let mut dir = data
        .get(zip.central_directory_start() as usize..)
        .context("ZIP 目録不正")?;
    for _ in 0..zip.len() {
        ensure!(
            dir.starts_with(b"PK\x01\x02") && dir.len() >= 46,
            "ZIP 目録不正"
        );
        let len = |i: usize| u16::from_le_bytes([dir[i], dir[i + 1]]) as usize;
        dir = dir
            .get(46 + len(28) + len(30) + len(32)..)
            .context("ZIP 目録不正")?;
    }
    ensure!(!dir.starts_with(b"PK\x01\x02"), "ZIP 項目名重複");
    let mut remaining = MAX;
    let mut files = Files::new();
    let mut snapshots: BTreeMap<String, Files> = BTreeMap::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let name = f.name().to_owned();
        ensure!(
            !f.is_symlink()
                && f.enclosed_name().is_some()
                && !name.contains(['\\', ':'])
                && !name
                    .trim_end_matches('/')
                    .split('/')
                    .any(|s| matches!(s, "" | "." | "..")),
            "ZIP パス不正"
        );
        if f.is_dir() {
            continue;
        }
        ensure!(f.size() <= remaining as u64, "ZIP 展開上限超過");
        let mut raw = String::new();
        (&mut f)
            .take(remaining as u64 + 1)
            .read_to_string(&mut raw)?;
        remaining = remaining
            .checked_sub(raw.len())
            .context("ZIP 展開上限超過")?;
        let old = match name
            .strip_prefix("history/")
            .and_then(|p| p.split_once('/'))
        {
            Some((version, path)) => snapshots
                .entry(version.into())
                .or_default()
                .insert(path.into(), raw),
            None => files.insert(name, raw),
        };
        ensure!(old.is_none(), "ZIP 項目名重複");
    }
    let index = files.remove("history/index.json");
    let project = validate(&files)?;
    let history: Vec<Value> = serde_json::from_str(index.as_deref().unwrap_or("[]"))?;
    for (i, meta) in history.iter().enumerate() {
        let n = i + 1;
        ensure!(
            meta["version"] == n && meta["parent"] == if i == 0 { Value::Null } else { json!(i) },
            "履歴の連番不正 v{n}"
        );
        let snap = snapshots
            .remove(&format!("v{n}"))
            .context("履歴ファイル不足")?;
        let mut encoded = serde_json::to_vec_pretty(&snap)?;
        encoded.push(b'\n');
        ensure!(
            meta["content_hash"] == digest(&encoded),
            "履歴ハッシュ不一致 v{n}"
        );
        ensure!(validate(&snap)? == project, "異なるプロジェクト履歴 v{n}");
    }
    ensure!(snapshots.is_empty(), "未登録の履歴");
    Ok(
        json!({"integrity":"ok","files":files.len()-1,"history":history.len(),"sha256":digest(data),"scope":"Archive integrity only. Verify import with AIR EDA."}),
    )
}
