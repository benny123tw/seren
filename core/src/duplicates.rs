//! 找出同一張圖的不同版本：檔案完全一樣、縮小過、重新壓縮過、換過格式。裁切過的找不到。
use crate::store::Image;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Group {
    /// 建議留的在第一個：像素最多，其次檔案最大，再來最早加入。
    pub images: Vec<i64>,
}

pub(crate) fn same(a: &Image, b: &Image) -> bool {
    if a.hash == b.hash {
        return true;
    }
    let (ra, rb) = (a.width as f64 / a.height as f64, b.width as f64 / b.height as f64);
    if (ra / rb - 1.0).abs() > 0.02 || a.average.distance(b.average) > 0.03 {
        return false;
    }
    let (mean, worst) = a.print.compare(&b.print);
    mean < 0.012 && worst < 0.06
}

/// `keep` 是使用者說過「兩張都留」的配對，小的編號在前。
pub fn find(images: &[Image], keep: &[(i64, i64)]) -> Vec<Group> {
    // 照亮度排好，只跟亮度相近的比，一萬張也不會慢
    let mut by_light: Vec<&Image> = images.iter().collect();
    by_light.sort_by(|a, b| a.average.l.total_cmp(&b.average.l));
    let mut root: HashMap<i64, i64> = images.iter().map(|i| (i.id, i.id)).collect();
    fn top(root: &mut HashMap<i64, i64>, mut i: i64) -> i64 {
        while root[&i] != i {
            let up = root[&root[&i]];
            root.insert(i, up);
            i = up;
        }
        i
    }
    for (n, a) in by_light.iter().enumerate() {
        for b in by_light[n + 1..].iter().take_while(|b| b.average.l - a.average.l <= 0.03) {
            if !keep.contains(&(a.id.min(b.id), a.id.max(b.id))) && same(a, b) {
                let (x, y) = (top(&mut root, a.id), top(&mut root, b.id));
                root.insert(x.max(y), x.min(y));
            }
        }
    }
    let mut groups: HashMap<i64, Vec<&Image>> = HashMap::new();
    for i in images {
        groups.entry(top(&mut root, i.id)).or_default().push(i);
    }
    let mut out: Vec<(i64, Group)> = groups
        .into_iter()
        .filter(|(_, g)| g.len() > 1)
        .map(|(k, mut g)| {
            let area = |i: &Image| i.width as u64 * i.height as u64;
            g.sort_by(|a, b| area(b).cmp(&area(a)).then(b.bytes.cmp(&a.bytes)).then(a.added.cmp(&b.added)).then(a.id.cmp(&b.id)));
            (k, Group { images: g.iter().map(|i| i.id).collect() })
        })
        .collect();
    out.sort_by_key(|g| g.0);
    out.into_iter().map(|g| g.1).collect()
}
