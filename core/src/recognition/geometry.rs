use super::*;
type Params = BTreeMap<String, f64>;
fn number(v: &Value, params: &Params) -> Option<f64> {
    if let Some(n) = v.as_f64() {
        return Some(n);
    }
    let text = s(v).trim().trim_end_matches("mm").trim();
    if text.len() > 128 {
        return None;
    }
    let term = |t: &str| {
        let t = t.trim();
        params
            .get(t)
            .copied()
            .or_else(|| t.parse::<f64>().ok())
            .filter(|x| x.is_finite() && x.abs() < 1e5)
    };
    for (op, sign) in [(" + ", 1.), (" - ", -1.)] {
        if let Some((a, b)) = text.rsplit_once(op) {
            return Some(number(&json!(a), params)? + sign * term(b)?);
        }
    }
    let t = text.trim_start_matches('-');
    let sign = if t == text { 1. } else { -1. };
    if let Some((a, b)) = t.split_once('*') {
        return Some(sign * term(a)? * term(b)?);
    }
    if let Some((a, b)) = t.split_once('/') {
        let d = term(b)?;
        return (d.abs() > 1e-6).then_some(sign * term(a)? / d);
    }
    Some(sign * term(t)?)
}
#[derive(Clone, Debug)]
pub struct Site {
    kind: &'static str,
    name: String,
    p: Point,
    axis: usize,
    width: f64,
    height: f64,
}
fn slots(f: &Value, cut: &Value, p: &Params) -> Option<Vec<Site>> {
    if f["plane"]["base"]["name"] != "XZ" {
        return None;
    }
    let y = number(&f["plane"]["distance"], p)?;
    let points = list(&f["sketch"]["points"]);
    let point = |v: &Value| -> Option<[f64; 2]> {
        let q = &points.get(usize::try_from(v.as_u64()?).ok()?)?["pos"];
        Some([q[0].as_f64()?, -q[1].as_f64()?])
    };
    let mut sites = vec![];
    let mut edges = vec![];
    for c in list(&f["sketch"]["curves"])
        .iter()
        .filter(|v| v["construction"] != true)
    {
        if !matches!(s(&c["type"]), "arc" | "line") {
            return None;
        }
        edges.push((
            point(&c["a"])?,
            point(&c["b"])?,
            if c["type"] == "arc" {
                Some(point(&c["c"])?)
            } else {
                None
            },
        ));
        if edges.len() > 128 {
            return None;
        }
    }
    while let Some(edge) = edges.pop() {
        let mut group = vec![edge];
        while let Some(i) = edges.iter().position(|(a, b, _)| {
            group
                .iter()
                .any(|(x, y, _)| a == x || a == y || b == x || b == y)
        }) {
            group.push(edges.swap_remove(i))
        }
        let mut lo = [f64::MAX; 2];
        let mut hi = [f64::MIN; 2];
        for (a, b, center) in group {
            for i in 0..2 {
                lo[i] = lo[i].min(a[i]).min(b[i]);
                hi[i] = hi[i].max(a[i]).max(b[i]);
                if let Some(o) = center {
                    // A semicircle extends beyond both tangent points.
                    if (a[i] - b[i]).abs() < 1e-6 && (a[i] - o[i]).abs() < 1e-6 {
                        let r = (a[1 - i] - b[1 - i]).abs() / 2.;
                        lo[i] = lo[i].min(o[i] - r);
                        hi[i] = hi[i].max(o[i] + r);
                    }
                }
            }
        }
        let name = s(&cut["name"]);
        sites.push(Site {
            kind: if name.to_lowercase().contains("usb") {
                "usb"
            } else {
                "slot"
            },
            name: name.into(),
            p: [(hi[0] + lo[0]) / 2., y, (hi[1] + lo[1]) / 2.],
            axis: 1,
            width: hi[0] - lo[0],
            height: hi[1] - lo[1],
        });
    }
    Some(sites)
}
pub fn sites(doc: &Value) -> Vec<Site> {
    let mut params = Params::new();
    for p in list(&doc["params"]) {
        if let Some(v) = number(&p["expr"], &params) {
            params.insert(s(&p["name"]).into(), v);
        }
    }
    let features: Vec<_> = list(&doc["features"])
        .iter()
        .filter(|f| f["suppressed"] != true)
        .collect();
    let mut out = vec![];
    for f in &features {
        if out.len() > 512 || features.len() > 3000 {
            return vec![];
        }
        if f["type"] == "extrude" && f["operation"] == "cut" {
            if let Some(sketch) = features.iter().find(|x| x["id"] == f["sketch"]) {
                out.extend(slots(sketch, f, &params).unwrap_or_default())
            }
        }
        if f["type"] != "cylinder" {
            continue;
        }
        let n = |v: &Value| number(v, &params);
        let Some(mut base) = list(&f["base"])
            .iter()
            .map(n)
            .collect::<Option<Vec<_>>>()
            .and_then(|v| Point::try_from(v).ok())
        else {
            continue;
        };
        let Some(axis) = (0..3).find(|&i| n(&f["axis"][i]).is_some_and(|v| v.abs() == 1.)) else {
            continue;
        };
        let name = s(&f["name"]);
        let key = name.to_lowercase();
        let kind = if f["operation"] == "join" && axis == 2 && n(&f["axis"][2]) == Some(1.) {
            let Some(h) = n(&f["height"]) else { continue };
            base[2] += h;
            "boss"
        } else if f["operation"] == "cut" {
            if key.contains("led") || key.contains("light") {
                "led"
            } else if axis != 2 || key.contains("switch") {
                "switch"
            } else {
                continue;
            }
        } else {
            continue;
        };
        let pat = features
            .iter()
            .find(|x| x["type"] == "pattern" && list(&x["features"]).contains(&f["id"]))
            .map(|v| &v["pattern"]);
        let mut points = vec![base];
        if let Some(pattern) = pat {
            if pattern["type"] != "rectangular" {
                continue;
            }
            for i in 1..=2 {
                let Some(count) = n(&pattern[format!("count{i}")]) else {
                    continue;
                };
                let Some(d) = n(&pattern[format!("spacing{i}")]) else {
                    continue;
                };
                if count.fract() != 0. || count < 1. || count > 64. {
                    points.clear();
                    break;
                }
                let Ok(dir) = serde_json::from_value::<Point>(pattern[format!("dir{i}")].clone())
                else {
                    continue;
                };
                let seed = points.clone();
                for j in 1..count as usize {
                    for a in &seed {
                        points.push(std::array::from_fn(|k| a[k] + j as f64 * d * dir[k]))
                    }
                }
            }
        }
        for p in points {
            out.push(Site {
                kind,
                name: name.into(),
                p,
                axis,
                width: 0.,
                height: 0.,
            })
        }
    }
    out
}
fn xy(v: &Value) -> Option<Point> {
    Some([v[0].as_f64()?, v[1].as_f64()?, 0.])
}
fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
/// Compare a declared mounting point only with its named, unique +Z boss.
pub(crate) fn support_z(sites: &[Site], feature: &str, at: Point) -> Option<f64> {
    let mut matches = sites
        .iter()
        .filter(|s| s.kind == "boss" && s.name == feature && distance(s.p, at) < 0.1);
    let z = matches.next()?.p[2];
    matches.next().is_none().then_some(z)
}

pub fn rules(mech: &Value, sites: &[Site], matrix: Matrix) -> Value {
    let mut rules = json!({});
    let mut used = BTreeSet::new();
    for part in list(&mech["parts"]) {
        let r = s(&part["refdes"]);
        let hole = list(&mech["holes"])
            .iter()
            .find(|h| h["mounting"] == true && h["refdes"] == r);
        let (kind, label) = if hole.is_some() {
            ("boss", "取付ボス")
        } else {
            match s(&part["parametric_family"]) {
                "usb_receptacle" => ("usb", "USB-C 開口"),
                "tactile_switch" => ("switch", "操作穴"),
                "smd_led" => ("led", "導光穴"),
                "pin_header_horizontal" => ("slot", "ヘッダー開口"),
                _ => continue,
            }
        };
        let Some(origin) = xy(hole.map(|h| &h["center"]).unwrap_or(&part["origin"])) else {
            continue;
        };
        let pos = apply(matrix, origin);
        let bounds = serde_json::from_value::<[Point; 2]>(part["body_bounds"].clone()).ok();
        let mut matches = vec![];
        for (index, t) in sites.iter().enumerate() {
            if kind != t.kind && !(kind == "usb" && t.kind == "slot") {
                continue;
            }
            if t.axis != 2 {
                if let Some([a, b]) = bounds {
                    let corners: [Point; 8] = std::array::from_fn(|i| {
                        apply(
                            matrix,
                            std::array::from_fn(|j| if i & (1 << j) == 0 { a[j] } else { b[j] }),
                        )
                    });
                    let lo = corners.iter().map(|p| p[2]).fold(f64::MAX, f64::min);
                    let hi = corners.iter().map(|p| p[2]).fold(f64::MIN, f64::max);
                    if lo > t.p[2] + t.height / 2. + 0.5 || hi < t.p[2] - t.height / 2. - 0.5 {
                        continue;
                    }
                }
            }
            let axis = match t.axis {
                0 => "y",
                1 => "x",
                _ => "xy",
            };
            let mut center = pos;
            if kind == "slot" {
                if let Ok([a, b]) =
                    serde_json::from_value::<[Point; 2]>(part["body_bounds"].clone())
                {
                    center = apply(matrix, std::array::from_fn(|i| (a[i] + b[i]) / 2.));
                }
            }
            let d = match t.axis {
                0 => (center[1] - t.p[1]).abs(),
                1 => (center[0] - t.p[0]).abs(),
                _ => distance(pos, t.p),
            };
            if d > 0.5
                || (kind == "boss" && (pos[2] - t.p[2]).abs() > 0.25)
                || (kind != "boss" && (pos[t.axis] - t.p[t.axis]).abs() > 15.)
                || (t.axis != 2 && (pos[2] - t.p[2]).abs() > 10.)
            {
                continue;
            }
            matches.push((index, t, axis, center));
        }
        let Some((index, t, axis, center)) = unique(matches) else {
            continue;
        };
        if !used.insert(index) {
            rules
                .as_object_mut()
                .unwrap()
                .retain(|_, v| v["site"] != index);
            continue;
        }
        let mut at = t.p;
        // A header's origin is its first pin. Compare the opening to the body centre.
        let delta = center[0] - pos[0];
        at[0] -= delta;
        let mut rule = json!({"target":label,"axis":axis,"at":at,"tolerance":0.2,"feature":t.name,"site":index,"evidence":s(&part["lock_reason"])});
        if t.width > 0. {
            rule["width"] = json!((t.width * 1e6).round() / 1e6);
            rule["height"] = json!(t.height);
            rule["z"] = json!(t.p[2]);
            rule["centerOffset"] = json!(delta)
        }
        rules[r] = rule;
    }
    rules
}
pub fn fit(mech: &Value, sites: &[Site]) -> Vec<Matrix> {
    let holes: Vec<_> = list(&mech["holes"])
        .iter()
        .filter(|v| v["mounting"] == true)
        .filter_map(|v| xy(&v["center"]))
        .collect();
    let bosses: Vec<_> = sites
        .iter()
        .filter(|t| t.kind == "boss")
        .map(|t| t.p)
        .collect();
    if holes.len() < 3 || holes.len() > 32 || bosses.len() > 32 {
        return vec![];
    }
    let a = holes[0];
    let b = holes[1];
    let mut found = vec![];
    if distance(a, b) < 1.
        || !holes
            .iter()
            .any(|c| ((c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])).abs() > 0.01)
    {
        return vec![];
    }
    for &p in &bosses {
        for &q in &bosses {
            if (p[2] - q[2]).abs() > 0.1 || (distance(p, q) - distance(a, b)).abs() > 0.1 {
                continue;
            }
            let theta = (q[1] - p[1]).atan2(q[0] - p[0]) - (b[1] - a[1]).atan2(b[0] - a[0]);
            let (si, co) = theta.sin_cos();
            let mut m = [[co, si, 0.], [-si, co, 0.], [0., 0., 1.], [0.; 3]];
            let origin = apply(m, a);
            m[3] = std::array::from_fn(|i| p[i] - origin[i]);
            let mut used = BTreeSet::new();
            if holes.iter().all(|&h| {
                let u = apply(m, h);
                bosses
                    .iter()
                    .position(|&v| distance(u, v) < 0.1 && (u[2] - v[2]).abs() < 0.1)
                    .is_some_and(|i| used.insert(i))
            }) {
                if !found.contains(&m) {
                    found.push(m)
                }
            }
        }
    }
    found
}

#[test]
fn support_height_needs_a_unique_active_boss_at_the_declared_xy() {
    let mut doc = json!({
        "params":[{"name":"z","expr":"4.3"}],
        "features":[{"type":"cylinder","operation":"join","name":"Mount",
                     "axis":[0,0,1],"height":"z - 1","base":[10,8,1]}]
    });
    let at = [10., 8., 3.8];
    let active = sites(&doc);
    assert_eq!(support_z(&active, "Mount", at), Some(4.3));
    assert_eq!(support_z(&active, "Other", at), None);
    assert_eq!(support_z(&active, "Mount", [12., 8., 3.8]), None);
    assert_eq!(
        support_z(&[active.clone(), active].concat(), "Mount", at),
        None
    );
    doc["features"][0]["suppressed"] = json!(true);
    assert_eq!(support_z(&sites(&doc), "Mount", at), None);
}
