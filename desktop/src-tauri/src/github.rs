// Only main-window IPC calls this module. No CLI/MCP upload endpoint.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Stdio},
};
use tauri_plugin_dialog::MessageDialogButtons;
const DIR: &str = "docs/air-base-hub";
fn api(path: &str, body: Value) -> Result<Value> {
    let tool = ["/opt/homebrew/bin/gh", "/usr/local/bin/gh"]
        .into_iter()
        .find(|x| std::path::Path::new(x).exists())
        .unwrap_or("gh");
    let mut cmd = Command::new(tool);
    cmd.args(["api", "--hostname", "github.com", path])
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_PAGER", "cat")
        .stderr(Stdio::null())
        .stdout(Stdio::piped());
    if !body.is_null() {
        cmd.args(["--input", "-"]).stdin(Stdio::piped());
    }
    let mut child = cmd
        .spawn()
        .context("GitHub CLI (gh) をインストールしてください")?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(&serde_json::to_vec(&body)?)?;
    }
    let result = child.wait_with_output()?;
    ensure!(result.status.success(),"GitHub に接続できません。gh auth status、権限、ブランチ保護、最新コミットを確認してください");
    let v: Value = serde_json::from_slice(&result.stdout)?;
    ensure!(
        v["errors"].is_null(),
        "GitHub が操作を拒否しました。再照合してください"
    );
    Ok(v)
}
fn inspect(repo: &str) -> Result<Value> {
    let (owner, name) = repo.split_once('/').context("owner/repo")?;
    let q = r#"query($o:String!,$n:String!){viewer{login} repository(owner:$o,name:$n){nameWithOwner visibility viewerPermission isArchived defaultBranchRef{name target{oid}} object(expression:"HEAD:docs/air-base-hub"){... on Tree{entries{name type oid mode}}}}}"#;
    let v = api(
        "graphql",
        json!({"query":q,"variables":{"o":owner,"n":name}}),
    )?;
    let r = &v["data"]["repository"];
    ensure!(
        r["nameWithOwner"]
            .as_str()
            .is_some_and(|x| x.eq_ignore_ascii_case(repo))
            && r["visibility"] == "PUBLIC"
            && r["isArchived"] == false,
        "公開リポジトリを指定してください"
    );
    let branch = &r["defaultBranchRef"];
    ensure!(
        branch["target"]["oid"].is_string(),
        "初期コミットが必要です"
    );
    Ok(
        json!({"repo":r["nameWithOwner"],"login":v["data"]["viewer"]["login"],"permission":r["viewerPermission"],"branch":branch["name"],"head":branch["target"]["oid"],"entries":r["object"]["entries"]}),
    )
}
fn confirm(app: &tauri::AppHandle, msg: String) -> Result<()> {
    ensure!(
        app.dialog()
            .message(msg)
            .title("GitHub への一般公開")
            .buttons(MessageDialogButtons::OkCancelCustom(
                "公開する".into(),
                "キャンセル".into()
            ))
            .blocking_show(),
        "キャンセルしました"
    );
    Ok(())
}
pub fn run(app: &tauri::AppHandle, op: &str, a: &Value) -> Result<Value> {
    let repo = a["repo"].as_str().context("owner/repo")?;
    publication::handoff(repo, &"0".repeat(40), &"0".repeat(64), "")?;
    let (owner, name) = repo.split_once('/').unwrap();
    if op == "gh_create" {
        let user = api("user", Value::Null)?;
        ensure!(
            user["login"] == owner,
            "ログイン中の本人のアカウントのみ作成可能です"
        );
        confirm(app,format!("{repo} を Public で新規作成します。GitHub の初期 README のみ作成し、設計ファイルは送りません。"))?;
        api(
            "user/repos",
            json!({"name":name,"private":false,"auto_init":true}),
        )?;
    }
    let target = inspect(repo)?;
    if op != "gh_publish" {
        return Ok(target);
    }
    ensure!(
        target == a["target"]
            && matches!(
                target["permission"].as_str(),
                Some("ADMIN" | "WRITE" | "MAINTAIN")
            ),
        "公開先または権限が変わりました。再照合してください"
    );
    let mut files = vec![];
    let mut paths = std::collections::HashSet::new();
    let mut total = 0;
    let mut msg = format!(
        "{} → {repo} / {}\n{DIR}/\n",
        target["login"], target["branch"]
    );
    for file in a["files"].as_array().context("files")? {
        let path = file["path"].as_str().context("path")?;
        let raw = file["raw"].as_str().context("raw")?;
        let kind = file["kind"].as_str().context("kind")?;
        let bytes = if kind == "asset" {
            let data = STANDARD.decode(raw)?;
            ensure!(
                path.len() <= 70
                    && path.split('.').count() == 2
                    && path
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
                    && !path.starts_with('.')
                    && data.len() <= 8388608
                    && !data.is_empty(),
                "資料の形式を確認してください"
            );
            let ext = path.rsplit('.').next().unwrap();
            ensure!(
                match ext {
                    "png" => data.starts_with(b"\x89PNG\r\n\x1a\n"),
                    "jpg" | "jpeg" => data.starts_with(&[255, 216, 255]),
                    "webp" => data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP"),
                    "glb" => data.starts_with(b"glTF"),
                    "md" => std::str::from_utf8(&data).is_ok() && !data.contains(&0),
                    _ => false,
                },
                "非対応の資料です"
            );
            data
        } else {
            airbase::release::check(path, kind, raw)?;
            raw.as_bytes().to_vec()
        };
        total += bytes.len();
        ensure!(
            paths.insert(path.to_ascii_lowercase())
                && paths.len() <= 40
                && total <= 24 * 1024 * 1024,
            "重複またはサイズ上限"
        );
        let hash = format!("{:x}", Sha256::digest(&bytes));
        ensure!(
            file["approved"] == hash && file["hash"] == hash,
            "承認後にデータが変わりました"
        );

        msg.push_str(&format!("\n{path}  {} B  {}…", bytes.len(), &hash[..10]));
        files.push(json!({"path":format!("{DIR}/{path}"),"contents":STANDARD.encode(&bytes)}));
    }
    ensure!(!files.is_empty(), "公開ファイルがありません");
    confirm(
        app,
        format!("{msg}\n\n全世界から閲覧可能になり、Git 履歴に残ります。"),
    )?;
    ensure!(
        inspect(repo)? == target,
        "承認中に変更がありました。再照合してください"
    );
    let q="mutation($input:CreateCommitOnBranchInput!){createCommitOnBranch(input:$input){commit{oid}}}";
    let result = api(
        "graphql",
        json!({"query":q,"variables":{"input":{"branch":{"repositoryNameWithOwner":repo,"branchName":target["branch"]},"expectedHeadOid":target["head"],"message":{"headline":"Update approved AIR BASE public design files"},"fileChanges":{"additions":files}}}}),
    )?;
    let oid = &result["data"]["createCommitOnBranch"]["commit"]["oid"];
    ensure!(oid.is_string(), "GitHub の反映状況を確認してください");
    Ok(oid.clone())
}
