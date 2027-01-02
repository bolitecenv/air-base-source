// Reject unsafe names and common private fields at the native boundary too.
use anyhow::{ensure, Result};
use serde_json::Value;
pub fn check(path: &str, kind: &str, raw: &str) -> Result<()> {
    ensure!(
        path.len() <= 90
            && path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            && !path.starts_with('.')
            && !path.contains(".."),
        "公開ファイル名を確認してください"
    );
    let d: Value = serde_json::from_str(raw)?;
    let good = match kind {
        "manifest" => {
            path == "design.json"
                && raw.len() <= 524288
                && d["version"] == 2
                && d["boards"].is_array()
        }
        "view" => {
            path.ends_with(".view.json")
                && raw.len() <= 8388608
                && d["version"] == 1
                && d["board"].is_object()
                && d["modules"].is_object()
        }
        "system" | "product" => {
            path == format!("{kind}-bom.json") && d["version"] == 1 && d["items"].is_array()
        }
        _ => false,
    };
    ensure!(good, "不正な公開形式");
    let text = d.to_string().to_lowercase();
    // AIR EDA source_key identifiers use @ followed by the numeric instance index.
    let possible_email = text.split('@').skip(1).any(|suffix| {
        let host = suffix
            .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '-' && ch != '.')
            .next()
            .unwrap_or("");
        host.contains('.') || host.chars().any(|c| c.is_ascii_alphabetic())
    });
    ensure!(
        !possible_email
            && ![
                "/users/",
                "/home/",
                "file:",
                "bearer ",
                "private key",
                "github_pat_",
                "ghp_",
                "gho_",
                "akia",
                "\"token\":",
                "\"password\":",
                "\"secret\":",
                "\"history\":",
                "\"supplier\":",
                "\"author\":",
                "\"cost\":",
                "\"price\":",
                "\"stock\":",
                "\"memo\":",
                "\"unit_price\":"
            ]
            .iter()
            .any(|s| text.contains(s)),
        "個人情報・秘密情報の疑いがあります"
    );
    Ok(())
}
#[test]
fn blocks_unreviewable() {
    let d = r#"{"version":1,"items":[]}"#;
    assert!(check("system-bom.json", "system", d).is_ok());
    assert!(check(
        "main.view.json",
        "view",
        r#"{"version":1,"modules":{},"board":{"source_key":"u6@0"}}"#
    )
    .is_ok());
    assert!(check(
        "system-bom.json",
        "system",
        r#"{"version":1,"items":["demo@example.com"]}"#
    )
    .is_err());
    for name in [
        "../system-bom.json",
        "design.json",
        ".env",
        "system-bom.json/",
    ] {
        assert!(check(name, "system", d).is_err());
    }
    assert!(check(
        "system-bom.json",
        "system",
        r#"{"version":1,"items":[{"price":1}]}"#
    )
    .is_err());
}
