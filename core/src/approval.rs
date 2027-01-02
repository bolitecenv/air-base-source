// Same-user, short-lived rendezvous. Only a registered project ID is queued.
// No paths, remote URLs, actions, approval bits or file data are accepted.
use super::*;
use rusqlite::OptionalExtension;
fn init(c: &Connection) -> Result<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS approval_preview(slot INTEGER PRIMARY KEY CHECK(slot=1),nonce TEXT NOT NULL,project TEXT NOT NULL,expires INTEGER NOT NULL,claimed INTEGER NOT NULL DEFAULT 0,receipt TEXT)")?;
    Ok(())
}
fn register(c: &Connection, name: &str) -> Result<String> {
    ensure!(
        !name.trim().is_empty() && name.len() < 512,
        "Specify registered project name or ID"
    );
    let mut q = c.prepare("SELECT id FROM recent WHERE title=?1 OR id=?1 LIMIT 2")?;
    let ids = q
        .query_map([name], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ensure!(
        ids.len() == 1,
        "登録済みプロジェクトの名前または ID を一意に指定してください"
    );
    let token = Uuid::new_v4().to_string();
    c.execute(
        "DELETE FROM approval_preview WHERE expires<=unixepoch()",
        [],
    )?;
    c.execute(
        "INSERT INTO approval_preview(slot,nonce,project,expires) VALUES(1,?1,?2,unixepoch()+90)",
        params![token, ids[0]],
    )
    .context("別の公開準備を処理中です")?;
    Ok(token)
}
fn claim(c: &Connection) -> Result<Option<Value>> {
    let row=c.query_row("UPDATE approval_preview SET claimed=1 WHERE slot=1 AND expires>unixepoch() AND claimed=0 RETURNING nonce,project",[],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).optional()?;
    let Some((nonce, id)) = row else {
        return Ok(None);
    };
    let path = c
        .query_row(
            "SELECT min(path) FROM recent WHERE id=?1 HAVING count(*)=1",
            [&id],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    Ok(Some(
        json!({"approval":nonce,"projectId":id,"localProject":path}),
    ))
}
pub fn poll() -> Result<Option<Value>> {
    let c = catalog()?;
    init(&c)?;
    claim(&c)
}
pub fn acknowledge(nonce: &str, result: &Value) -> Result<Value> {
    let c = catalog()?;
    ensure!(
        matches!(
            result["state"].as_str(),
            Some("approval_ready" | "manual_selection" | "busy" | "error")
        ),
        "Invalid preview"
    );
    let row = json!({"state":result["state"],"commit":result["commit"].as_str(),"changes":result["changes"].as_u64(),"boards":result["boards"].as_u64(),"approved":false,"uploaded":false});
    c.execute("UPDATE approval_preview SET receipt=?1 WHERE nonce=?2 AND claimed=1 AND receipt IS NULL AND expires>unixepoch()",params![row.to_string(),nonce])?;
    Ok(Value::Null)
}
pub fn request_preview(name: &str) -> Result<Value> {
    let c = catalog()?;
    init(&c)?;
    let token = register(&c, name)?;
    let run = || -> Result<Value> {
        let exe = std::env::current_exe()?;
        let bundle = exe.ancestors().nth(3).context("Mac application required")?;
        ensure!(
            bundle.extension().is_some_and(|x| x == "app"),
            "Use the installed AIR BASE.app"
        );
        ensure!(
            std::process::Command::new("/usr/bin/open")
                .arg(bundle)
                .status()?
                .success(),
            "AIR BASE 起動失敗"
        );
        for _ in 0..340 {
            let receipt: Option<String> = c.query_row(
                "SELECT receipt FROM approval_preview WHERE nonce=?1",
                [&token],
                |r| r.get(0),
            )?;
            if let Some(raw) = receipt {
                let result: Value = serde_json::from_str(&raw)?;

                ensure!(
                    result["state"] == "approval_ready",
                    "承認画面は未確認です。AIR BASE を確認してください"
                );
                return Ok(result);
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        bail!("承認画面の表示を確認できませんでした")
    };
    let result = run();
    c.execute("DELETE FROM approval_preview WHERE nonce=?1", [&token])?;
    result
}
#[test]
fn preview_only() {
    let c = Connection::open_in_memory().unwrap();
    init(&c).unwrap();
    c.execute_batch("CREATE TABLE recent(id TEXT,title TEXT,path TEXT);INSERT INTO recent VALUES('a','Sample','/a'),('b','Sample','/b');").unwrap();
    assert!(register(&c, "Sample").is_err());
    assert!(register(&c, "/a").is_err());
    let nonce = register(&c, "a").unwrap();
    assert!(register(&c, "b").is_err());
    let r = claim(&c).unwrap().unwrap();
    assert_eq!(r["approval"], nonce);
    assert_eq!(r["localProject"], "/a");
    assert!(claim(&c).unwrap().is_none());
    c.execute("UPDATE approval_preview SET expires=0,claimed=0", [])
        .unwrap();
    assert!(claim(&c).unwrap().is_none());
    assert!(register(&c, "b").is_ok());
}
