use crate::{
    color::Tone,
    display::{Focus, cover},
    duplicates::same,
    store::Image,
};
use jiff::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sort {
    #[default]
    Light,
    Hue,
    Added,
    Used,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Hue {
    Gray,
    Step(u8),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub hue: Option<Hue>,
    pub tone: Option<Tone>,
    pub suits: Option<(u32, u32)>,
    pub unused: bool,
    pub fresh: bool,
    pub text: String,
}

impl Filter {
    pub fn matches(&self, i: &Image, now: Timestamp) -> bool {
        let text = self.text.trim().to_lowercase();
        self.hue.is_none_or(|h| i.average.hue_bucket() == if let Hue::Step(n) = h { Some(n) } else { None })
            && self.tone.is_none_or(|t| i.average.tone() == t)
            && self.suits.is_none_or(|(w, h)| cover((i.width, i.height), (w as f64, h as f64), Focus::default()).suits())
            && !(self.unused && i.used > 0)
            && !(self.fresh && i.added < now - (60 * 24).hours())
            && (text.is_empty() || i.name().to_lowercase().contains(&text))
    }
}

pub fn search<'a>(images: &'a [Image], filter: &Filter, sort: Sort, now: Timestamp) -> Vec<&'a Image> {
    let mut out: Vec<&Image> = images.iter().filter(|i| filter.matches(i, now)).collect();
    out.sort_by(|a, b| {
        let by = match sort {
            Sort::Light => a.average.l.total_cmp(&b.average.l),
            Sort::Hue => {
                let (x, y) = (a.average.hue_bucket().is_none(), b.average.hue_bucket().is_none());
                let hue = |i: &Image| if x { i.average.l } else { (i.average.hue() + 0.05) % 1.0 };
                x.cmp(&y).then(hue(a).total_cmp(&hue(b)))
            }
            Sort::Added => b.added.cmp(&a.added),
            Sort::Used => b.used.cmp(&a.used).then(b.used_at.cmp(&a.used_at)),
        };
        by.then(a.id.cmp(&b.id))
    });
    out
}

pub fn near(images: &[Image], id: i64, most: usize) -> Vec<i64> {
    let Some(me) = images.iter().find(|i| i.id == id) else { return vec![] };
    let far = |i: &Image| {
        let (a, b) = (me.average, i.average);
        (a.l - b.l).powi(2) + 2.0 * ((a.a - b.a).powi(2) + (a.b - b.b).powi(2))
    };
    let mut all: Vec<_> = images.iter().filter(|i| i.id != id).map(|i| (far(i), i)).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
    let mut out: Vec<&Image> = vec![];
    for (_, i) in all {
        if out.len() == most {
            break;
        }
        if !same(me, i) && !out.iter().any(|o| same(o, i)) {
            out.push(i);
        }
    }
    out.iter().map(|i| i.id).collect()
}
