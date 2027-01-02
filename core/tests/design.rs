use airbase::design::*;
use std::io::{Cursor, Write};

fn compressed(files: &[(&str, &str)]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
    for (name, text) in files {
        w.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(text.as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}
#[test]
fn active_eda_only() {
    let v = eda(&compressed(&[
        ("history/v1/board.json", "invalid"),
        ("board.json", r#"{"parts":[{"refdes":"J1"}]}"#),
        ("schematic/a.json", r#"{"components":[{"refdes":"R1"}]}"#),
        ("history/old/schematic/b.json", "not a sheet"),
    ]))
    .unwrap();
    assert_eq!(v["components"][0]["refdes"], "R1");
    assert_eq!(v["parts"][0]["refdes"], "J1");
    assert!(eda(&compressed(&[("history/v1/board.json", "{}")])).is_err());
    assert!(eda(b"not zip").is_err())
}
#[test]
fn cad_extracts_named_parameters_without_evaluation() {
    let v=solidcraft(&compressed(&[("document.json",r#"{"params":[{"name":"pcb_w","expr":"58 mm"},{"name":"x","expr":"y*2","model":true}],"features":[{"name":"Hole"}]}"#),("cache/model.json","invalid")])).unwrap();
    assert_eq!(v["params"]["pcb_w"], "58 mm");
    assert!(v["params"]["x"].is_null());
    assert_eq!(v["features"][0], "Hole");
}
#[test]
fn source_scope() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    for path in ["board.step", "x.txt", ".hidden.csv", "sample.sc"] {
        std::fs::write(base.join(path), b"abc").unwrap()
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(base.join("board.step"), base.join("link.step")).unwrap();
    assert_eq!(sources(base).unwrap(), ["board.step", "sample.sc"]);
    for p in ["../a.step", ".hidden.csv", "x.txt", "link.step"] {
        assert!(design_bytes(base, p).is_err());
    }
}

#[test]
fn zip_integrity_detects_stale_missing_extra_and_history() {
    use airbase::archive::check;
    use sha2::{Digest, Sha256};
    let board = r#"{"parts":[]}"#;
    let manifest =
        serde_json::json!({"project_id":"mock","format":"air-eda-project","format_version":1,
        "files":{"board.json":format!("{:x}",Sha256::digest(board.as_bytes()))}})
        .to_string();
    let m = ("manifest.json", manifest.as_str());
    let b = ("board.json", board);
    assert_eq!(check(&compressed(&[b, m])).unwrap()["integrity"], "ok");
    assert!(check(&compressed(&[("board.json", "{}"), m]))
        .unwrap_err()
        .to_string()
        .contains("SHA-256"));
    for bad in [
        vec![b],
        vec![m],
        vec![b, m, ("extra.json", "{}")],
        vec![b, m, ("history/v1/board.json", board)],
        vec![b, m, ("../escape", "{}")],
    ] {
        assert!(check(&compressed(&bad)).is_err());
    }
}
