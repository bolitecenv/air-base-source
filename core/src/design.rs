//! Read-only design sources. Never extract archive paths to disk.
use super::*;
use std::io::Read;

pub fn sources(base: &Path) -> Result<Vec<String>> {
    let mut paths = vec![];
    files(base, base, &mut paths)?;
    paths.retain(|s| {
        let s = s.to_lowercase();
        [
            ".air-eda.zip",
            ".mech.json",
            ".sc",
            ".step",
            ".stp",
            ".csv",
            ".zip",
            ".3mf",
            ".bin",
            ".scenario.json",
            "scenario.json",
            ".sync.json",
            "-sync.json",
            ".air-sim.json",
            "spec.md",
        ]
        .iter()
        .any(|x| s.ends_with(x))
    });
    paths.sort();
    Ok(paths)
}

pub fn design_bytes(base: &Path, rel: &str) -> Result<Vec<u8>> {
    let path = within(base, rel)?;
    ensure!(sources(base)?.iter().any(|x| x == rel), "解析対象外です");
    read(&path, 32 * 1024 * 1024)
}

pub fn eda(data: &[u8]) -> Result<Value> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data))?;
    ensure!(archive.len() <= 16000, "アーカイブが大きすぎます");
    let mut budget = 32 * 1024 * 1024usize;
    let mut board = Value::Null;
    let mut pins = vec![];
    let mut components = Vec::new();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i)?;
        let name = f.name().to_owned();
        let sheet = name.starts_with("schematic/")
            && name.ends_with(".json")
            && name.matches('/').count() == 1;
        if name != "board.json" && !sheet {
            continue;
        }
        ensure!(f.size() <= budget as u64, "EDA 展開上限を超えました");
        let mut bytes = vec![];
        (&mut f).take((budget + 1) as u64).read_to_end(&mut bytes)?;
        budget = budget.checked_sub(bytes.len()).context("EDA 展開上限")?;
        let v: Value = serde_json::from_slice(&bytes)?;
        if sheet {
            if let Some(c) = v["components"].as_array() {
                let refs: BTreeMap<_, _> = c
                    .iter()
                    .filter_map(|p| Some((p["id"].as_str()?, p["refdes"].as_str()?)))
                    .collect();
                if let Some(nets) = v["nets"].as_array() {
                    for net in nets {
                        if let Some(ends) = net["endpoints"].as_array() {
                            for end in ends {
                                if let (Some(r), Some(pin), Some(name)) = (
                                    end["component_id"].as_str().and_then(|id| refs.get(id)),
                                    end["pin"].as_str(),
                                    net["name"].as_str(),
                                ) {
                                    pins.push(json!({"key":format!("{r}.{pin}"),"net":name}))
                                }
                            }
                        }
                    }
                }
                components.extend(c.iter().cloned());
            }
        } else {
            ensure!(board.is_null(), "board.json 重複");
            board = json!({"parts":v["parts"],"outline":v["outline"],"layers":v["layer_count"],"routing":digest(&serde_json::to_vec(&(&v["traces"],&v["vias"],&v["zones"]))?)});
        }
    }
    ensure!(board["parts"].is_array(), "board.json がありません");
    board["pins"] = json!(pins);
    board["components"] = json!(components);
    Ok(board)
}

/// Read the declarative CAD document only. Never evaluate formulas or load
/// referenced files, cached geometry, scripts or embedded STEP attachments.
pub(crate) fn document(data: &[u8]) -> Result<(Value,String)> {
    let doc = if data.starts_with(b"PK") {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(data))?;
        let mut bytes = vec![];
        z.by_name("document.json")?
            .take(8_388_609)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 8_388_608, "CAD document too large");
        bytes
    } else {
        data.to_vec()
    };
    let v: Value = serde_json::from_slice(&doc)?;
    Ok((v,digest(&doc)))
}
pub fn solidcraft(data: &[u8]) -> Result<Value> {
    let (v,hash)=document(data)?;
    let mut params = BTreeMap::new();
    for x in v["params"].as_array().into_iter().flatten() {
        if x["model"] == true {
            continue;
        }
        if let (Some(n), Some(e)) = (x["name"].as_str(), x["expr"].as_str()) {
            params.insert(n, e);
        }
    }
    let features: Vec<_> = v["features"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["name"].as_str())
        .take(5000)
        .collect();
    Ok(json!({"hash":hash,"params":params,"features":features}))
}
