//! 螢幕、裁切、一張橫跨多個螢幕。全部是純計算，不碰系統。
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Display {
    /// 重開機或重插後仍然一樣的識別碼。
    pub id: String,
    pub name: String,
    pub main: bool,
    /// 系統的排列座標，y 往下。mac 是點，Windows 是像素。
    pub frame: Rect,
    /// 實際像素。
    pub px: (u32, u32),
    /// 系統回報的實體尺寸，公釐。可能是 0 或亂寫，用 `physical` 取可靠的值。
    pub mm: (f64, f64),
}

impl Display {
    /// 可以拿來計算的實體尺寸。投影機和虛擬螢幕常回報 0，那就當成一般密度的螢幕。
    pub fn physical(&self) -> (f64, f64) {
        let (mut w, mut h) = self.mm;
        // 轉成直的螢幕，有些系統仍回報橫的尺寸
        if (w > h) != (self.frame.w > self.frame.h) && w != h {
            (w, h) = (h, w);
        }
        let ok = |mm: f64, units: f64| mm > 0.0 && (30.0..400.0).contains(&(units / (mm / 25.4)));
        if ok(w, self.frame.w) && ok(h, self.frame.h) {
            (w, h)
        } else {
            (self.frame.w / 110.0 * 25.4, self.frame.h / 110.0 * 25.4)
        }
    }
}

/// 裁切時要留住的點，0 到 1。預設正中央。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Focus {
    pub x: f64,
    pub y: f64,
}

impl Default for Focus {
    fn default() -> Self {
        Focus { x: 0.5, y: 0.5 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Fit {
    /// 圖上會被看到的範圍，單位是圖的像素。
    pub crop: Rect,
    /// 被裁掉的比例。
    pub cut: f64,
    /// 裁的是左右兩邊（否則是上下）。
    pub sides: bool,
    /// 放大倍數，超過 1 就是圖不夠大。
    pub scale: f64,
}

impl Fit {
    /// 放大到看得出糊。
    pub fn soft(&self) -> bool {
        self.scale > 1.15
    }

    /// 「不裁切、不放大就能用」，容許一點點誤差。門檻照設計稿。
    pub fn suits(&self) -> bool {
        self.cut <= 0.03 && self.scale <= 1.05
    }
}

/// 填滿目標，多的裁掉，盡量把焦點留在中間。
pub fn cover(img: (u32, u32), target: (f64, f64), focus: Focus) -> Fit {
    let (w, h) = (img.0 as f64, img.1 as f64);
    let scale = (target.0 / w).max(target.1 / h);
    let (cw, ch) = ((target.0 / scale).min(w), (target.1 / scale).min(h));
    let at = |f: f64, all: f64, part: f64| (f * all - part / 2.0).clamp(0.0, all - part);
    Fit {
        crop: Rect { x: at(focus.x, w, cw), y: at(focus.y, h, ch), w: cw, h: ch },
        cut: 1.0 - (cw * ch) / (w * h),
        sides: cw < w,
        scale,
    }
}

pub fn fit(img: (u32, u32), display: &Display, focus: Focus) -> Fit {
    cover(img, (display.px.0 as f64, display.px.1 as f64), focus)
}

/// 每個螢幕在真實世界的位置，公釐。順序和輸入相同。
///
/// 系統只給排列（點或像素），密度不同的螢幕直接照搬會對不齊。這裡從主螢幕出發，
/// 一個接一個貼上去：共用邊的中點在兩個螢幕上是同一個高度，中間空出 `gap` 公釐的邊框。
pub fn layout(displays: &[Display], gap: f64) -> Vec<Rect> {
    let n = displays.len();
    let mut out: Vec<Option<Rect>> = vec![None; n];
    let Some(first) = displays.iter().position(|d| d.main).or((n > 0).then_some(0)) else { return vec![] };
    let size = |i: usize| displays[i].physical();
    out[first] = Some(Rect { x: 0.0, y: 0.0, w: size(first).0, h: size(first).1 });
    // 兩段區間的空隙；負的表示重疊了多少
    let sep = |a: f64, al: f64, b: f64, bl: f64| (b - (a + al)).max(a - (b + bl));
    for _ in 1..n {
        let (p, u, dx, dy) = (0..n)
            .filter(|&p| out[p].is_some())
            .flat_map(|p| (0..n).map(move |u| (p, u)))
            .filter(|&(_, u)| out[u].is_none())
            .map(|(p, u)| {
                let (a, b) = (displays[p].frame, displays[u].frame);
                (p, u, sep(a.x, a.w, b.x, b.w), sep(a.y, a.h, b.y, b.h))
            })
            .min_by(|a, b| {
                let far = |t: &(usize, usize, f64, f64)| t.2.max(0.0) + t.3.max(0.0);
                // 一樣近時，選共用邊比較長的
                far(a).total_cmp(&far(b)).then(a.2.min(a.3).total_cmp(&b.2.min(b.3)))
            })
            .unwrap();
        let (a, b, at) = (displays[p].frame, displays[u].frame, out[p].unwrap());
        let (w, h) = size(u);
        // 沿著共用邊對齊：取重疊那段的中點，在兩邊各自換算成公釐
        let along = |a0: f64, al: f64, amm: f64, b0: f64, bl: f64, bmm: f64| {
            let c = (a0.max(b0) + (a0 + al).min(b0 + bl)) / 2.0;
            (c - a0) * amm / al - (c - b0) * bmm / bl
        };
        out[u] = Some(if dx >= dy {
            let x = if b.x >= a.x { at.x + at.w + gap } else { at.x - gap - w };
            Rect { x, y: at.y + along(a.y, a.h, at.h, b.y, b.h, h), w, h }
        } else {
            let y = if b.y >= a.y { at.y + at.h + gap } else { at.y - gap - h };
            Rect { x: at.x + along(a.x, a.w, at.w, b.x, b.w, w), y, w, h }
        });
    }
    out.into_iter().map(Option::unwrap).collect()
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Piece {
    pub display: String,
    pub crop: Rect,
    /// 要輸出的像素大小。
    pub px: (u32, u32),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Span {
    pub pieces: Vec<Piece>,
    /// 各螢幕裡最大的放大倍數。
    pub scale: f64,
}

/// 一張圖橫跨所有螢幕，每個螢幕該顯示圖的哪一塊。邊框擋住的部分也算在內。
pub fn span(img: (u32, u32), displays: &[Display], gap: f64, focus: Focus) -> Span {
    let place = layout(displays, gap);
    let min = |f: fn(&Rect) -> f64| place.iter().map(f).fold(f64::INFINITY, f64::min);
    let max = |f: fn(&Rect) -> f64| place.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    let (x0, y0, x1, y1) = (min(|r| r.x), min(|r| r.y), max(|r| r.x + r.w), max(|r| r.y + r.h));
    if place.is_empty() {
        return Span { pieces: vec![], scale: 0.0 };
    }
    let all = cover(img, (x1 - x0, y1 - y0), focus).crop;
    let k = all.w / (x1 - x0); // 每公釐幾個圖像素
    let pieces: Vec<Piece> = displays
        .iter()
        .zip(&place)
        .map(|(d, r)| Piece {
            display: d.id.clone(),
            crop: Rect { x: all.x + (r.x - x0) * k, y: all.y + (r.y - y0) * k, w: r.w * k, h: r.h * k },
            px: d.px,
        })
        .collect();
    let scale = pieces.iter().map(|p| (p.px.0 as f64 / p.crop.w).max(p.px.1 as f64 / p.crop.h)).fold(0.0, f64::max);
    Span { pieces, scale }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(id: &str, main: bool, f: (f64, f64, f64, f64), px: (u32, u32), mm: (f64, f64)) -> Display {
        Display { id: id.into(), name: id.into(), main, frame: Rect { x: f.0, y: f.1, w: f.2, h: f.3 }, px, mm }
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 0.01, "{a} 不等於 {b}");
    }
    /// 設計稿的三個螢幕：14 吋筆電、34 吋超寬、24 吋直立。
    fn desk() -> Vec<Display> {
        vec![
            d("a", true, (0.0, 0.0, 1440.0, 900.0), (2880, 1800), (302.0, 189.0)),
            d("b", false, (1440.0, -300.0, 3440.0, 1440.0), (3440, 1440), (797.0, 334.0)),
            d("c", false, (4880.0, -500.0, 1200.0, 1920.0), (1200, 1920), (518.0, 324.0)), // 直立但回報橫的
        ]
    }

    #[test]
    fn cover_cuts_the_long_side_and_respects_focus() {
        let c = cover((4000, 2000), (1000.0, 1000.0), Focus::default());
        assert_eq!(c.crop, Rect { x: 1000.0, y: 0.0, w: 2000.0, h: 2000.0 });
        assert!(c.sides && !c.suits());
        near(c.cut, 0.5);
        near(c.scale, 0.5);
        // 焦點在最左邊時貼齊邊緣，不會裁到圖外
        assert_eq!(cover((4000, 2000), (1000.0, 1000.0), Focus { x: 0.0, y: 0.9 }).crop.x, 0.0);
        let tall = cover((1000, 2000), (1000.0, 1000.0), Focus { x: 0.5, y: 1.0 });
        assert!(!tall.sides);
        assert_eq!(tall.crop.y, 1000.0);
    }

    #[test]
    fn suits_allows_a_sliver_but_not_upscaling() {
        assert!(cover((3840, 2160), (3840.0, 2160.0), Focus::default()).suits());
        assert!(cover((3840, 2200), (3840.0, 2160.0), Focus::default()).suits());
        let small = cover((1920, 1080), (3840.0, 2160.0), Focus::default());
        assert!(!small.suits() && small.soft());
    }

    #[test]
    fn physical_size_survives_rotation_and_bogus_reports() {
        let s = desk();
        assert_eq!(s[2].physical(), (324.0, 518.0));
        let none = d("p", true, (0.0, 0.0, 1920.0, 1080.0), (1920, 1080), (0.0, 0.0));
        near(none.physical().0, 1920.0 / 110.0 * 25.4);
        let silly = d("p", true, (0.0, 0.0, 1920.0, 1080.0), (1920, 1080), (16.0, 9.0));
        near(silly.physical().0, 1920.0 / 110.0 * 25.4);
    }

    #[test]
    fn layout_lines_up_the_shared_edge_in_millimetres() {
        let s = desk();
        let l = layout(&s, 20.0);
        near(l[1].x, 302.0 + 20.0);
        near(l[2].x, 302.0 + 20.0 + 797.0 + 20.0);
        // a 和 b 共用邊的中點是 y=450：換算成公釐後必須一樣高
        near(l[0].y + 450.0 * 189.0 / 900.0, l[1].y + 750.0 * 334.0 / 1440.0);
        // b 和 c 的中點是 y=420
        near(l[1].y + 720.0 * 334.0 / 1440.0, l[2].y + 920.0 * 518.0 / 1920.0);
    }

    #[test]
    fn layout_handles_left_above_and_gaps() {
        let s = vec![
            d("m", true, (0.0, 0.0, 1000.0, 1000.0), (1000, 1000), (250.0, 250.0)),
            d("l", false, (-1000.0, 0.0, 1000.0, 1000.0), (1000, 1000), (250.0, 250.0)),
            d("u", false, (0.0, -1010.0, 1000.0, 1000.0), (1000, 1000), (250.0, 250.0)), // Windows 上可以留縫
        ];
        let l = layout(&s, 10.0);
        assert_eq!((l[1].x, l[1].y), (-260.0, 0.0));
        assert_eq!((l[2].x, l[2].y), (0.0, -260.0));
        assert!(layout(&[], 10.0).is_empty());
    }

    #[test]
    fn a_straight_line_stays_straight_across_a_span() {
        let s = desk();
        let (img, gap) = ((12000, 5000), 20.0);
        let (sp, place) = (span(img, &s, gap, Focus::default()), layout(&s, gap));
        // 圖上任一點，不管從哪個螢幕換算回公釐，都要落在同一條直線上
        let k = sp.pieces[0].crop.w / place[0].w;
        for (p, r) in sp.pieces.iter().zip(&place) {
            near(p.crop.w / r.w, k);
            near(p.crop.h / r.h, k);
            near(p.crop.x - sp.pieces[0].crop.x, (r.x - place[0].x) * k);
            near(p.crop.y - sp.pieces[0].crop.y, (r.y - place[0].y) * k);
            assert!(p.crop.x >= -0.01 && p.crop.x + p.crop.w <= img.0 as f64 + 0.01);
            assert!(p.crop.y >= -0.01 && p.crop.y + p.crop.h <= img.1 as f64 + 0.01);
        }
        // 邊框那 20 公釐的圖要被跳過，不是擠在一起
        let (a, b) = (&sp.pieces[0].crop, &sp.pieces[1].crop);
        near(b.x - (a.x + a.w), gap * k);
    }
}
