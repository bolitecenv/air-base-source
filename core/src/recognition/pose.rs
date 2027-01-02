use super::*;
pub type Point = [f64; 3];
pub type Matrix = [Point; 4];
pub const ID: Matrix = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 0., 0.]];
pub fn apply(m: Matrix, p: Point) -> Point {
    std::array::from_fn(|i| m[3][i] + (0..3).map(|j| m[j][i] * p[j]).sum::<f64>())
}
fn combine(a: Matrix, b: Matrix) -> Matrix {
    let mut linear = b;
    linear[3] = [0.; 3];
    [
        apply(linear, a[0]),
        apply(linear, a[1]),
        apply(linear, a[2]),
        apply(b, a[3]),
    ]
}
fn matrix(o: &Value) -> Option<Matrix> {
    let m: [[f64; 4]; 4] = serde_json::from_value(o["transform"].clone()).ok()?;
    for i in 0..4 {
        if (m[i][3] - if i == 3 { 1. } else { 0. }).abs() > 1e-6 {
            return None;
        }
    }
    let r: Matrix = m.map(|a| [a[0], a[1], a[2]]);
    for i in 0..3 {
        for j in 0..3 {
            let dot = (0..3).map(|k| r[i][k] * r[j][k]).sum::<f64>();
            if (dot - if i == j { 1. } else { 0. }).abs() > 1e-5 {
                return None;
            }
        }
    }
    let det = (0..3)
        .map(|i| {
            r[0][i]
                * (r[1][(i + 1) % 3] * r[2][(i + 2) % 3] - r[2][(i + 1) % 3] * r[1][(i + 2) % 3])
        })
        .sum::<f64>();
    (det > 0.99999).then_some(r)
}
pub fn angles(r: Matrix) -> Point {
    let y = (-r[0][2]).clamp(-1., 1.).asin();
    let (x, z) = if y.cos().abs() > 1e-8 {
        (r[1][2].atan2(r[2][2]), r[0][1].atan2(r[0][0]))
    } else {
        (0., (-r[1][0]).atan2(r[1][1]))
    };
    [x, y, z].map(|v| v.to_degrees())
}
// SolidCraft stores row vectors. Parent refers to a component, which may
// itself occur several times. Preserve the full path of occurrence IDs.
pub fn instances(doc: &Value, component: u64) -> Option<Vec<(String, Matrix)>> {
    let mut index: BTreeMap<u64, Vec<&Value>> = BTreeMap::new();
    for o in list(&doc["occurrences"])
        .iter()
        .filter(|o| o["suppressed"] != true)
    {
        index.entry(o["component"].as_u64()?).or_default().push(o)
    }
    let mut pending = vec![(component, String::new(), ID, 0)];
    let mut result = vec![];
    let mut budget = 1024;
    while let Some((id, path, m, d)) = pending.pop() {
        if id == 0 {
            result.push((path, m));
            continue;
        }
        if d > 40 {
            return None;
        }
        for o in index.get(&id)? {
            if budget == 0 {
                return None;
            }
            budget -= 1;
            pending.push((
                o["parent"].as_u64()?,
                format!("-{}{}", o["id"].as_u64()?, path),
                combine(m, matrix(o)?),
                d + 1,
            ));
        }
    }
    result.sort_by(|a, b| a.0.cmp(&b.0));
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parent_rotation_and_vertical_child() {
        let doc = json!({"occurrences":[
            {"id":5,"component":4,"parent":2,"transform":[[1,0,0,0],[0,0,1,0],[0,-1,0,0],[3,0,0,1]]},
            {"id":3,"component":2,"parent":0,"transform":[[0,1,0,0],[-1,0,0,0],[0,0,1,0],[10,20,30,1]]}
        ]});
        let v = instances(&doc, 4).unwrap();
        assert_eq!(v[0].0, "-3-5");
        assert_eq!(v[0].1[3], [10., 23., 30.]);
        assert_eq!(angles(v[0].1), [90., 0., 90.]);
        assert_eq!(apply(v[0].1, [0., 5., 0.]), [10., 23., 35.]);
    }
    #[test]
    fn reject_cycles_mirrors_and_scales() {
        let mut doc = json!({"occurrences":[{"id":1,"component":2,"parent":2,"transform":[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]]}]});
        assert!(instances(&doc, 2).is_none());
        doc["occurrences"][0]["parent"] = json!(0);
        for factor in [-1, 2] {
            doc["occurrences"][0]["transform"][0][0] = json!(factor);
            assert!(instances(&doc, 2).is_none());
        }
    }
}
