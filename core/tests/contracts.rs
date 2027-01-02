use airbase::*;
use serde_json::{json, Value};
use std::{fs, process::Command};
use tempfile::tempdir;
#[test]
fn scan_is_read_only_and_ids_survive_moves() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    fs::create_dir(d.join("board")).unwrap();
    fs::write(
        d.join("board/manifest.json"),
        r#"{"format":"air-eda-project","files":{}}"#,
    )
    .unwrap();
    for path in [
        "arm.sc",
        "view.glb",
        "model.stl",
        "sdkconfig",
        "gpio-sync.json",
        "README.md",
    ] {
        fs::write(d.join(path), "").unwrap()
    }
    let (m, rev) = load(d).unwrap();
    assert_eq!(m.modules.len(), 6);
    assert!(!d.join(".airbase").exists());
    assert_eq!(m.extra["visibility"], "private");
    save(d, &m, &rev).unwrap();
    assert!(save(d, &m, &rev).is_err());
    let other = tempdir().unwrap();
    fs::rename(d.join(".airbase"), other.path().join(".airbase")).unwrap();
    assert_eq!(load(other.path()).unwrap().0.id, m.id);
}
#[test]
fn legacy_fields_and_locks() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    fs::create_dir(d.join(".airbase")).unwrap();
    let f = d.join(".airbase/project.json");
    fs::write(&f,r#"{"schema_version":"1.0","title":"Demo","slug":"robot","primary_mcu":"ESP","custom":{"team":1}}"#).unwrap();
    let (m, r) = load(d).unwrap();
    save(d, &m, &r).unwrap();
    let (saved, _) = load(d).unwrap();
    assert_eq!(saved.extra["custom"]["team"], 1);
    assert!(save(d, &m, &r).is_err());
    assert!(!d.join(".airbase/project.json.lock").exists());
}
#[test]
fn unsafe_paths_and_profiles() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    for raw in [
        "../secret",
        "/abs",
        "a/../.git",
        ".git/config",
        ".airbase/project.json",
        "c:\\secret",
        "a//b",
    ] {
        assert!(within(d, raw).is_err(), "{raw}")
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/tmp", d.join("escape")).unwrap();
        assert!(within(d, "escape/secret").is_err());
        std::os::unix::fs::symlink("/tmp", d.join(".airbase")).unwrap();
        assert!(load(d).is_err());
    }
}
#[test]
fn dependencies_bom_and_missing_inputs() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    for p in ["a.sc", "b.sc", "c.sc"] {
        fs::write(d.join(p), "v1").unwrap()
    }
    let (mut m, _) = load(d).unwrap();
    m.modules[1].depends_on = vec!["a-sc".into()];
    m.modules[2].depends_on = vec!["b-sc".into()];
    let before = hashes(d, &m).unwrap();
    fs::write(d.join("a.sc"), "v2").unwrap();
    let after = hashes(d, &m).unwrap();
    assert!(before.iter().all(|(id, h)| after[id] != *h));
    let part = Part {
        module: "b-sc".into(),
        mpn: "GM25".into(),
        qty: 2,
        spare: 1,
        supplier: "vendor".into(),
        unit: String::new(),
        reference: String::new(),
        original_supplier: String::new(),
        purchase_url: String::new(),
    };
    m.parts = vec![part.clone(), part];
    assert_eq!(bom(&m, 3).unwrap()["mbom"][0]["qty"], 14);
    m.parts[1].reference = "line 2".into();
    assert_eq!(bom(&m, 3).unwrap()["mbom"].as_array().unwrap().len(), 2);
    m.parts[1].reference.clear();
    m.parts[1].unit = "袋".into();
    assert_eq!(bom(&m, 3).unwrap()["mbom"].as_array().unwrap().len(), 2);
    let third = hashes(d, &m).unwrap();
    assert_ne!(after["c-sc"], third["c-sc"]);
    assert_eq!(after["a-sc"], third["a-sc"]);
    fs::remove_file(d.join("a.sc")).unwrap();
    assert!(hashes(d, &m).unwrap().values().all(String::is_empty));
    m.modules[0].depends_on = vec!["c-sc".into()];
    assert!(validate(d, &m).is_err());
    m.modules[0].depends_on = vec!["unknown".into()];
    assert!(validate(d, &m).is_err());
}
#[test]
fn hub_links_are_data() {
    let sample: Value =
        serde_json::from_str(include_str!("../../sdk/protocols/links.json")).unwrap();
    assert_eq!(
        request(sample["open"].as_str().unwrap()).unwrap()["repo"],
        sample["github"]
    );
    assert_eq!(
        request(sample["eda"].as_str().unwrap()).unwrap()["folder"],
        sample["folder"]
    );
    let url = publish(
        sample["title"].as_str().unwrap(),
        sample["description"].as_str().unwrap(),
    )
    .unwrap();
    assert_eq!(
        url.split_once("/publish#").unwrap().1,
        sample["draft"]
            .as_str()
            .unwrap()
            .split_once("/publish#")
            .unwrap()
            .1
    );

    assert_eq!(
        github("git@github.com:demo/arm.git").unwrap(),
        "https://github.com/demo/arm"
    );
    assert_eq!(
        request("airbase://open/demo/arm").unwrap()["repo"],
        "https://github.com/demo/arm"
    );
    assert_eq!(
        request("airbase://eda/?folder=%2Ftmp%2FMy%20PCB").unwrap()["folder"],
        "/tmp/My PCB"
    );
    for uri in [
        "airbase://open/missing",
        "airbase://open/demo/a%2Fb",
        "airbase://execute/repo/arg",
        "https://open/demo/foo",
    ] {
        assert!(request(uri).is_err())
    }
    let link = publish("テスト A", "description & #").unwrap();
    let u = url::Url::parse(&link).unwrap();
    assert_eq!(u.path(), "/publish");
    assert!(u.query().is_none());
    assert!(u.fragment().unwrap().contains("description+%26+%23"));
}
#[test]
fn virtual_platform_contract() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    for path in [
        "robot.air-eda.zip",
        "gpio-sync.json",
        "motor.scenario.json",
        "fw.bin",
    ] {
        fs::write(d.join(path), "").unwrap()
    }
    let (mut m, _) = load(d).unwrap();
    for x in &mut m.modules {
        if x.provider == "air-sim" {
            x.depends_on = vec!["robot-air-eda-zip".into(), "fw-bin".into()]
        }
    }
    fs::write(d.join("demo.air-sim.json"), r#"{"esp32":"gpio"}"#).unwrap();
    let mut guest = module(&m, "gpio-sync-json").unwrap().clone();
    guest.path = "demo.air-sim.json".into();
    let args = simulation_args(d, &m, &guest).unwrap();
    assert_eq!(&args[3..], ["--esp32", "gpio"]);
    fs::write(d.join("demo.air-sim.json"), r#"{"esp32":"other"}"#).unwrap();
    assert!(simulation_args(d, &m, &guest).is_err());
    for (id, action) in [
        ("gpio-sync-json", "web"),
        ("motor-scenario-json", "run"),
        ("robot-air-eda-zip", "inspect"),
    ] {
        let args = simulation_args(d, &m, module(&m, id).unwrap()).unwrap();
        assert_eq!(args[0], action);
        assert!(args.iter().any(|a| a.ends_with("robot.air-eda.zip")));
    }
}
#[test]
fn mcp_only_permits_registered_modules() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    fs::write(d.join("arm.sc"), "").unwrap();
    let (m, r) = load(d).unwrap();
    save(d, &m, &r).unwrap();
    let q = |name: &str, id: &str| {
        mcp::reply(
            d,
            &json!({"id":1,"method":"tools/call","params":{"name":name,"arguments":{"id":id}}}),
        )
        .unwrap()["result"]
            .clone()
    };
    assert_eq!(q("airbase_cad", "arm-sc")["isError"], false);
    assert_eq!(q("airbase_cad", "../secret")["isError"], true);
    assert_eq!(q("push", "arm-sc")["isError"], true);
    assert!(mcp::reply(d, &json!({"method":"notifications/initialized"})).is_none());
}
#[test]
fn catalog_and_git_are_local() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    let home = tempdir().unwrap();
    for args in [
        vec!["init", "-q"],
        vec!["remote", "add", "origin", "git@github.com:test/board.git"],
    ] {
        assert!(Command::new("git")
            .current_dir(d)
            .args(args)
            .status()
            .unwrap()
            .success())
    }
    let run = |args: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_airbase"))
            .env("HOME", home.path())
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "{:?}", o.stderr);
        serde_json::from_slice::<Value>(&o.stdout).unwrap()
    };
    let info = run(&["register", d.to_str().unwrap()]);
    assert_eq!(info["remote"], "https://github.com/test/board");
    assert_eq!(run(&["list"])[0]["id"], info["manifest"]["id"]);
    assert!(sync(d, "pull", "").is_err());
    assert!(clone_repo(d, "file:///tmp/test").is_err());
}

#[test]
fn working_copy_keeps_public_source_only() {
    assert_eq!(request("airbase://derive/sample").unwrap(), json!({"source":"sample"}));
    assert!(request("airbase://derive/a/b").is_err());
    assert!(publish_from("A", "B", "x&publish").is_err());
    assert!(publish_from("My build", "B", "sample").unwrap().contains("/publish?from=sample#title=My+build"));
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("firmware")).unwrap();
    fs::write(dir.path().join("firmware/main.cpp"), "int main(){}").unwrap();
    fs::write(dir.path().join("check.cpp"), "").unwrap();
    assert_eq!(detect(dir.path()).unwrap().len(), 1);
}

#[test]
fn cad_index_is_scoped_to_the_module() {
    let tmp = tempdir().unwrap();
    let base = tmp.path();
    fs::create_dir_all(base.join("cad/sub")).unwrap();
    for path in ["cad/p.STEP","cad/sub/q.stp","cad/r.dxf","cad/a.sc","cad/z.sc.bak","other.step","cad/x.cpp"] {
        fs::write(base.join(path), "").unwrap();
    }
    let x=Module {id:"cad".into(),path:"cad".into(),provider:"code".into(),depends_on:vec![]};
    #[cfg(unix)]
    std::os::unix::fs::symlink(base.join("other.step"), base.join("cad/link.step")).unwrap();
    assert_eq!(cad_files(base,&x).unwrap(),["cad/a.sc","cad/p.STEP","cad/r.dxf","cad/sub/q.stp"]);
    for rel in ["other.step","cad/link.step","cad/../other.step","cad/x.cpp"] {
        assert!(open_cad(base,&x,rel).is_err());
    }
}
