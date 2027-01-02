//! Local-only associations between public showcases and private design folders.
use super::*;

pub fn resolve(repo: &str) -> Result<Option<String>> {
    let file = home()?.join(".airbase-desktop/showcase-links.json");
    if !file.try_exists()? {
        return Ok(None);
    }
    let links: BTreeMap<String, String> = serde_json::from_slice(&read(&file, 65536)?)?;
    let Some(id) = links.get(&github(repo)?.to_ascii_lowercase()) else {
        return Ok(None);
    };
    registered(&catalog()?, id).map(Some)
}

fn registered(c: &Connection, id: &str) -> Result<String> {
    let mut stmt = c.prepare("SELECT path FROM recent WHERE id=?")?;
    let mut rows = stmt.query([id])?;
    let path: String = rows.next()?.context("対応する設計が未登録です")?.get(0)?;
    ensure!(rows.next()?.is_none(), "同じ設計が複数登録されています");
    let dir = root(&path)?;
    ensure!(dir == Path::new(&path), "登録フォルダーが変更されています");
    let (project, rev) = load(&dir)?;
    ensure!(
        !rev.is_empty() && project.id == id,
        "設計 ID が一致しません"
    );
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_unique_registered_identity_can_open() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().canonicalize().unwrap();
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE recent(path TEXT,id TEXT)")
            .unwrap();
        fs::create_dir(path.join(".airbase")).unwrap();
        let file = path.join(".airbase/project.json");
        let id = Uuid::new_v4().to_string();
        let data = json!({"id":id,"title":"Board","slug":"board","modules":[],"parts":[]});
        fs::write(&file, data.to_string()).unwrap();
        assert!(registered(&c, &id).is_err());
        c.execute("INSERT INTO recent VALUES(?,?)", params![path.to_str(), id])
            .unwrap();
        assert_eq!(registered(&c, &id).unwrap(), path.to_str().unwrap());
        fs::write(
            &file,
            data.to_string().replace(&id, &Uuid::new_v4().to_string()),
        )
        .unwrap();
        assert!(registered(&c, &id).is_err());
        fs::write(&file, data.to_string()).unwrap();
        c.execute("INSERT INTO recent VALUES('other',?)", [&id])
            .unwrap();
        assert!(registered(&c, &id).is_err());
    }
}

/// Query text stays on the desktop. Never forward local paths, origin or credentials.
pub fn public_catalog() -> Result<Value> {
    let out = std::process::Command::new(if cfg!(target_os = "macos") {
        "/usr/bin/curl"
    } else {
        "curl"
    })
    .args([
        "-q",
        "-fsS",
        "--max-time",
        "12",
        "--max-filesize",
        "4194304",
        "https://air-base-hub.com/community/assets.php",
    ])
    .output()?;
    ensure!(
        out.status.success() && out.stdout.len() <= 4194304,
        "公開カタログに接続できません"
    );
    let data: Value = serde_json::from_slice(&out.stdout)?;
    ensure!(
        data["version"] == 1 && data["items"].is_array(),
        "カタログの形式を確認してください"
    );
    Ok(data)
}
pub fn catalog_url(id: &str) -> Result<String> {
    let base = "https://air-base-hub.com/community/";
    if id.is_empty() {
        return Ok(base.into());
    }
    let (kind, key) = id.split_once(':').context("Invalid asset ID")?;
    ensure!(
        matches!(
            kind,
            "project" | "design" | "eda" | "tool" | "device" | "simulation"
        ) && (1..=128).contains(&key.len())
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        "Invalid asset ID"
    );
    Ok(format!("{base}#{id}"))
}
#[test]
fn restrict_public_links() {
    assert!(catalog_url("design:demo")
        .unwrap()
        .ends_with("#design:demo"));
    for s in [
        "tool:",
        "eda:../secret",
        "design:demo?x",
        "https://example.com",
        "project:a#x",
    ] {
        assert!(catalog_url(s).is_err());
    }
}
