use airbase::*;
use anyhow::{bail, Context, Result};
use serde_json::json;
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().skip(1).collect();
    let arg = |i: usize| {
        a.get(i).map(String::as_str).context("airbase archive-check FILE | design-check|design-guide|scan|register|status|mcp|open|bom|launch|simulate|pull|push|release DIR [MODULE_ID|COUNT|TAG] · clone PARENT URL · list")
    };
    let cmd = arg(0)?;
    if matches!(cmd, "help" | "--help" | "-h") {
        println!("{}\nairbase design-guide | archive-check FILE | design-check DIR | status DIR | mcp DIR",intent::HINT);
        return Ok(());
    }
    if cmd == "archive-check" {
        let bytes = read(std::path::Path::new(arg(1)?), 64 * 1024 * 1024)?;
        println!(
            "{}",
            archive::check(&bytes).with_context(|| format!(
                "{} skill://air-pcb-integration/SKILL.md",
                intent::HINT
            ))?
        );
        return Ok(());
    }
    if cmd == "design-guide" {
        println!("{}", serde_json::to_string_pretty(&intent::guide())?);
        return Ok(());
    }
    if cmd == "list" {
        println!("{}", recent()?);
        return Ok(());
    }
    if cmd == "mcp" && arg(1)? == "--catalog" {
        return mcp::start(&a[1..]);
    }
    let base = root(arg(1)?)?;
    let result = match cmd {
        "design-check" => intent::check(
            &base,
            load(&base)?
                .0
                .extra
                .get("product")
                .unwrap_or(&serde_json::Value::Null),
            None,
        )?,
        "scan" => json!(detect(&base)?),
        "status" => inspect(&base)?,
        "register" => {
            let (mut m, rev) = load(&base)?;
            if m.modules.is_empty() {
                m.modules = detect(&base)?
            }
            save(&base, &m, &rev)?;
            remember(&base, &m)?;
            inspect(&base)?
        }
        "open" => {
            let (m, r) = load(&base)?;
            anyhow::ensure!(!r.is_empty(), "Run register first");
            remember(&base, &m)?;
            open_external("airbase://recent", None)?;
            json!(m.title)
        }
        "mcp" => return mcp::serve(&base),
        "bom" => bom(&load(&base)?.0, a.get(2).map_or(Ok(1), |s| s.parse())?)?,
        "clone" => json!(clone_repo(&base, arg(2)?)?),
        "pull" | "push" | "release" => {
            json!(sync(&base, cmd, a.get(2).map_or("", String::as_str))?)
        }
        "launch" | "simulate" => json!(launch(&base, &load(&base)?.0, arg(2)?, cmd == "simulate")?),
        _ => bail!("Unknown command"),
    };
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
