use super::*;
use std::{
    env,
    process::{Command, Stdio},
};
use url::Url;
pub fn home() -> Result<PathBuf> {
    Ok(env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .context("Home directory unavailable")?
        .into())
}

pub(crate) fn output(cmd: &mut Command) -> Result<String> {
    let out = cmd
        .stdin(Stdio::null())
        .output()
        .context("外部ツールの起動に失敗しました。インストールと PATH を確認してください")?;
    ensure!(
        out.status.success(),
        "{} failed ({})",
        cmd.get_program().to_string_lossy(),
        out.status
    );
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
fn git(base: &Path) -> Result<Command> {
    ensure!(base.join(".git").exists(), "Git ルートを選択してください");
    let mut g = Command::new("git");
    g.current_dir(base)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "protocol.ext.allow=never",
            "-c",
            "protocol.file.allow=never",
        ]);
    Ok(g)
}
pub fn github(raw: &str) -> Result<String> {
    let pair = raw
        .strip_prefix("https://github.com/")
        .or_else(|| raw.strip_prefix("git@github.com:"))
        .context("GitHub の owner/repo URL が必要です")?;
    let pair = pair.trim_end_matches('/');
    let pair = pair.strip_suffix(".git").unwrap_or(pair);
    ensure!(
        pair.len() < 180
            && pair.split('/').count() == 2
            && pair.split('/').all(|s| !matches!(s, "" | "." | "..")
                && !s.starts_with('-')
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))),
        "不正な GitHub URL"
    );
    Ok(format!("https://github.com/{pair}"))
}
pub fn remote(base: &Path) -> Result<String> {
    github(&output(git(base)?.args(["remote", "get-url", "origin"]))?)
}
pub fn status(base: &Path) -> Value {
    let Ok(mut g) = git(base) else {
        return Value::Null;
    };
    match output(g.args([
        "status",
        "--porcelain=v1",
        "--branch",
        "--no-renames",
        "--ignore-submodules=all",
    ])) {
        Ok(s) => {
            json!({"branch":s.lines().next().unwrap_or("").trim_start_matches("## "),"changes":s.lines().skip(1).count()})
        }
        Err(_) => json!({"error":"Git 状態を取得できません"}),
    }
}
pub fn clone_repo(parent: &Path, raw: &str) -> Result<PathBuf> {
    let url = github(raw)?;
    let dest = parent.join(url.rsplit('/').next().unwrap());
    ensure!(!dest.try_exists()?, "同名のフォルダが既にあります");
    output(
        Command::new("git")
            .current_dir(parent)
            .env("GIT_TERMINAL_PROMPT", "0")
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "protocol.allow=never",
                "-c",
                "protocol.https.allow=always",
                "clone",
                "--",
                &url,
            ])
            .arg(&dest),
    )?;
    Ok(dest)
}
pub fn sync(base: &Path, op: &str, tag: &str) -> Result<String> {
    let origin = remote(base)?;
    let mut cmd = git(base)?;
    match op {
        "pull" => {
            ensure!(
                status(base)["changes"] == 0,
                "変更をコミットしてから実行してください"
            );
            output(cmd.args(["pull", "--ff-only", "origin"]))
        }
        "push" => {
            ensure!(
                github(&output(
                    git(base)?.args(["remote", "get-url", "--push", "--all", "origin"])
                )?)? == origin,
                "push の宛先が違います"
            );
            output(cmd.args(["push", "origin", "HEAD"]))
        }
        "release" => {
            ensure!(
                !tag.is_empty()
                    && !tag.starts_with('-')
                    && tag
                        .bytes()
                        .all(|x| x.is_ascii_alphanumeric() || b"-_.".contains(&x)),
                "不正なタグ"
            );
            output(Command::new("gh").current_dir(base).args([
                "release",
                "create",
                tag,
                "--repo",
                origin.trim_start_matches("https://github.com/"),
                "--draft",
                "--verify-tag",
                "--title",
                tag,
                "--generate-notes",
            ]))
        }
        _ => bail!("unsupported operation"),
    }
}
pub fn request(raw: &str) -> Result<Value> {
    let u = Url::parse(raw)?;
    ensure!(
        u.scheme() == air_sdk::LINK_SCHEME
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none(),
        "Invalid link"
    );
    match u.host_str() {
        Some("derive") => {
            let slug = u.path().trim_start_matches('/');
            ensure!(
                valid_source(slug) && u.query().is_none() && u.fragment().is_none(),
                "Invalid source"
            );
            Ok(json!({"source":slug}))
        }
        Some("open") => {
            let repo = github(&format!("https://github.com{}", u.path()))?;
            Ok(json!({"repo":repo}))
        }
        Some("eda") => {
            let path = u
                .query_pairs()
                .find(|(k, _)| k == "folder")
                .context("Missing folder")?
                .1
                .into_owned();
            ensure!(
                Path::new(&path).is_absolute() && path.len() < 4096,
                "Invalid folder"
            );
            Ok(json!({"folder":path}))
        }
        _ => bail!("Unsupported link"),
    }
}
pub fn eda_root(folder: &str) -> Result<PathBuf> {
    let base = root(folder)?;
    ensure!(
        base.join("manifest.json").is_file(),
        "AIR EDA manifest not found"
    );
    Ok(base
        .ancestors()
        .find(|p| p.join(".airbase/project.json").is_file() || p.join(".git").exists())
        .unwrap_or(&base)
        .to_owned())
}
pub fn open_external(target: &str, app: Option<&str>) -> Result<()> {
    let mut c = Command::new(if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    });
    if cfg!(target_os = "macos") {
        if let Some(a) = app {
            c.args(["-a", a]);
        }
    }
    output(c.arg(target))?;
    Ok(())
}
fn valid_source(s: &str) -> bool {
    !matches!(s, "" | "." | "..")
        && s.len() <= 160
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}
pub fn publish(title: &str, description: &str) -> Result<String> {
    publish_from(title, description, "")
}
pub fn publish_from(title: &str, description: &str, source: &str) -> Result<String> {
    ensure!(
        title.chars().count() <= 120 && description.chars().count() <= 500,
        "下書きが長すぎます"
    );
    let mut hub = Url::parse(
        &env::var("AIR_BASE_HUB_URL").unwrap_or_else(|_| "https://air-base-hub.com".into()),
    )?;
    ensure!(
        hub.scheme() == "https"
            || hub.scheme() == "http" && matches!(hub.host_str(), Some("localhost" | "127.0.0.1")),
        "HTTPS またはローカル URL が必要です"
    );
    hub.set_path(air_sdk::PUBLISH_PATH);
    hub.set_query(None);
    if !source.is_empty() {
        ensure!(valid_source(source), "元作品の掲載 URL を確認してください");
        hub.query_pairs_mut().append_pair("from", source);
    }
    hub.set_fragment(Some(
        &url::form_urlencoded::Serializer::new(String::new())
            .append_pair("title", title)
            .append_pair("description", description)
            .finish(),
    ));
    Ok(hub.into())
}
pub(crate) fn eda_origin() -> Result<String> {
    let state = env::var_os("AIR_EDA_DESKTOP_STATE")
        .map(PathBuf::from)
        .unwrap_or(
            home()?
                .join(if cfg!(target_os = "macos") {
                    "Library/Application Support"
                } else {
                    ".config"
                })
                .join("AIR-eda Desktop/active-server.json"),
        );
    let v: Value = serde_json::from_slice(&read(&state, 16384)?)?;
    let origin = v["origin"].as_str().unwrap_or("");
    let port = origin
        .strip_prefix("http://127.0.0.1:")
        .context("Invalid AIR EDA server")?
        .parse::<u16>()?;
    // A crashed desktop can leave a stale active-server.json behind.
    std::net::TcpStream::connect_timeout(
        &([127, 0, 0, 1], port).into(),
        std::time::Duration::from_millis(250),
    )?;
    Ok(format!("http://127.0.0.1:{port}"))
}
fn eda_open(dir: &Path) -> Result<String> {
    if eda_origin().is_err() && cfg!(target_os = "macos") {
        output(Command::new("open").args(["-a", "AIR-eda"]))?;
        for _ in 0..50 {
            if eda_origin().is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200))
        }
    }
    let origin = eda_origin().context("AIR EDA Desktop を起動してください")?;
    let body = output(Command::new("curl").args([
        "-q",
        "--noproxy",
        "*",
        "-fsS",
        "--max-time",
        "20",
        "-H",
        "Content-Type: application/json",
        "--data-binary",
        &json!({"path":dir}).to_string(),
        &format!("{origin}/api/v1/local/folders/open"),
    ]))?;
    let v: Value = serde_json::from_str(&body)?;
    let mut u = Url::parse(&origin)?;
    u.query_pairs_mut().append_pair(
        "project",
        v["id"].as_str().context("AIR EDA project ID missing")?,
    );
    open_external(u.as_str(), None)?;
    Ok(u.into())
}
pub fn simulation_args(base: &Path, m: &Manifest, x: &Module) -> Result<Vec<String>> {
    let path = within(base, &x.path)?;
    ensure!(path.is_file(), "入力ファイルがありません");
    let deps = x
        .depends_on
        .iter()
        .map(|d| module(m, d))
        .collect::<Result<Vec<_>>>()?;
    let archives = deps
        .iter()
        .filter(|d| d.provider == "air-eda" && d.path.ends_with(".zip"))
        .count();
    let images = deps
        .iter()
        .filter(|d| d.provider == "code" && d.path.ends_with(".bin"))
        .count();
    ensure!(
        archives <= 1 && images <= 1,
        "基板 ZIP とファームウェアの入力は各1つまでです"
    );
    let archive = if x.provider == "air-eda" {
        x
    } else {
        deps.iter()
            .find(|d| d.provider == "air-eda" && d.path.ends_with(".zip"))
            .context("依存先に AIR EDA ZIP を指定してください")?
    };
    ensure!(archive.path.ends_with(".zip"), "AIR EDA の ZIP が必要です");
    let zip = within(base, &archive.path)?;
    ensure!(zip.is_file(), "ZIP not found");
    let zip = zip.to_string_lossy().into_owned();
    if x.provider == "air-eda" {
        return Ok(vec!["inspect".into(), zip]);
    }
    ensure!(x.provider == "air-sim", "シナリオを選択してください");
    let name = path.to_string_lossy().into_owned();
    if x.path.ends_with(".air-sim.json") {
        let config: Value = serde_json::from_slice(&read(&path, 16384)?)?;
        ensure!(
            config == json!({"esp32":"gpio"}),
            "対応していない仮想環境です"
        );
        return Ok(vec![
            "web".into(),
            "--archive".into(),
            zip,
            "--esp32".into(),
            "gpio".into(),
        ]);
    }
    if x.path.ends_with(".sync.json") || x.path.ends_with("-sync.json") {
        let mut args = vec!["web".into(), "--archive".into(), zip, "--sync".into(), name];
        if path.file_name().is_some_and(|n| n == "gpio-sync.json") {
            args.extend(["--esp32".into(), "gpio".into()]);
        }
        return Ok(args);
    }
    let bin = deps
        .iter()
        .find(|d| d.provider == "code" && d.path.ends_with(".bin"))
        .context("依存先に .bin を指定してください")?;
    let flash = within(base, &bin.path)?;
    ensure!(flash.is_file(), "Firmware not found");
    Ok(vec![
        "run".into(),
        zip,
        "--scenario".into(),
        name,
        "--flash".into(),
        flash.to_string_lossy().into_owned(),
    ])
}
pub fn launch(base: &Path, m: &Manifest, id: &str, simulate: bool) -> Result<String> {
    let x = module(m, id)?;
    let p = within(base, &x.path)?;
    ensure!(p.exists(), "対象がありません");
    let file = p.to_str().context("UTF-8 path required")?;
    if simulate || x.provider == "air-sim" {
        let mut args = simulation_args(base, m, x)?;
        let _snapshot = current_design(&mut args)?;
        let mut cmd = products::sim_cmd()?;
        cmd.args(&args);
        if args[0] == "web" {
            eprintln!("http://127.0.0.1:5198/ · Ctrl+C to stop");
            ensure!(cmd.status()?.success(), "air-sim failed");
            return Ok("終了しました".into());
        }
        return output(&mut cmd);
    }
    match x.provider.as_str() {
        "air-eda" if p.is_dir() || p.file_name().unwrap() == "manifest.json" => {
            return eda_open(if p.is_dir() { &p } else { p.parent().unwrap() })
        }
        "air-eda" if file.ends_with(".zip") => open_external(file, Some("AIR-eda"))?,
        "solidcraft" if file.ends_with(".sc") => open_external(file, Some("SolidCraft"))?,
        "code" => open_external(file, Some("Visual Studio Code"))?,
        _ => bail!("対応する設計ファイルを選択してください"),
    };
    Ok("開きました".into())
}

/// Discover neutral exchange files inside tracked folders without rewriting
/// the manifest or changing any dependency or BOM identifiers.
pub fn cad_files(base: &Path, module: &Module) -> Result<Vec<String>> {
    let path = within(base, &module.path)?;
    let mut entries = Vec::new();
    if path.is_dir() {
        files(base, &path, &mut entries)?;
    } else if path.is_file() {
        entries.push(module.path.clone());
    }
    entries.retain(|name| {
        matches!(
            name.rsplit_once('.')
                .map(|(_, ext)| ext.to_ascii_lowercase())
                .as_deref(),
            Some("step" | "stp" | "sc" | "dxf")
        )
    });
    entries.sort();
    Ok(entries)
}

pub fn open_cad(base: &Path, module: &Module, rel: &str) -> Result<String> {
    let path = within(base, rel)?;
    ensure!(
        path.is_file() && cad_files(base, module)?.iter().any(|v| v == rel),
        "登録された設計データのファイルを選んでください"
    );
    if rel.to_ascii_lowercase().ends_with(".dxf") {
        ensure!(cfg!(target_os = "macos"), "Finder は macOS 専用です");
        output(Command::new("open").arg("-R").arg(path))?;
        Ok("Finder で図面を選択しました".into())
    } else {
        open_external(
            path.to_str().context("UTF-8 path required")?,
            Some("SolidCraft"),
        )?;
        Ok(format!("SolidCraft に渡しました · {rel}"))
    }
}

/// Keep the snapshot alive until air-sim has exited. Its own manifest and
/// checksums are passed through unchanged for validation by Virtual Platform.
pub struct SimInput(tempfile::NamedTempFile);
pub fn current_design(args: &mut [String]) -> Result<Option<SimInput>> {
    let i = if args.first().is_some_and(|v| v == "web") {
        2
    } else {
        1
    };
    let path = args.get_mut(i).context("missing archive")?;
    let mut z = zip::ZipArchive::new(std::fs::File::open(&*path)?)?;
    if !z.file_names().any(|p| p.starts_with("history/")) {
        return Ok(None);
    }
    ensure!(z.len() <= 10000, "too many EDA entries");
    let mut temp = SimInput(tempfile::Builder::new().suffix(".air-eda.zip").tempfile()?);
    let mut out = zip::ZipWriter::new(temp.0.as_file_mut());
    let mut size = 0u64;
    for j in 0..z.len() {
        let item = z.by_index_raw(j)?;
        if item.name().starts_with("history/") {
            continue;
        }
        size = size.saturating_add(item.size().max(item.compressed_size()));
        ensure!(
            size <= 256 * 1024 * 1024 && item.enclosed_name().is_some(),
            "invalid EDA archive"
        );
        out.raw_copy_file(item)?;
    }
    out.finish()?;
    *path = temp
        .0
        .path()
        .to_str()
        .context("UTF-8 path required")?
        .to_owned();
    Ok(Some(temp))
}
