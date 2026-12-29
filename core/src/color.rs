//! 顏色一律用 OKLab 算：平均、排序、分色相和比相似都比 RGB 接近眼睛的感覺。
use image::RgbImage;
use serde::{Deserialize, Serialize};
use std::{f32::consts::TAU, sync::LazyLock};

static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let c = i as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    })
});

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

/// 暗、中間、亮。門檻照設計稿。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tone {
    Dark,
    Mid,
    Light,
}

impl Lab {
    pub fn from_rgb([r, g, b]: [u8; 3]) -> Self {
        let [r, g, b] = [r, g, b].map(|c| LINEAR[c as usize]);
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        Lab {
            l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            a: 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            b: 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        }
    }

    pub fn to_rgb(self) -> [u8; 3] {
        let l = (self.l + 0.396_337_78 * self.a + 0.215_803_76 * self.b).powi(3);
        let m = (self.l - 0.105_561_346 * self.a - 0.063_854_17 * self.b).powi(3);
        let s = (self.l - 0.089_484_18 * self.a - 1.291_485_5 * self.b).powi(3);
        [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
            -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ]
        .map(|c| {
            let c = c.clamp(0.0, 1.0);
            let c = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
            (c * 255.0).round() as u8
        })
    }

    pub fn hex(self) -> String {
        let [r, g, b] = self.to_rgb();
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    pub fn chroma(self) -> f32 {
        self.a.hypot(self.b)
    }

    /// 色相，0 到 1 繞一圈。
    pub fn hue(self) -> f32 {
        (self.b.atan2(self.a) / TAU).rem_euclid(1.0)
    }

    /// 12 段色相（粉紅、紅、橘…紫紅）；幾乎沒有顏色的算灰階，回傳 None。
    pub fn hue_bucket(self) -> Option<u8> {
        (self.chroma() >= 0.03).then(|| (((self.hue() + 0.02) % 1.0) * 12.0) as u8)
    }

    pub fn tone(self) -> Tone {
        match self.l {
            l if l < 0.38 => Tone::Dark,
            l if l < 0.68 => Tone::Mid,
            _ => Tone::Light,
        }
    }

    pub fn distance(self, o: Lab) -> f32 {
        ((self.l - o.l).powi(2) + (self.a - o.a).powi(2) + (self.b - o.b).powi(2)).sqrt()
    }
}

pub fn average(colors: &[Lab]) -> Lab {
    let n = colors.len().max(1) as f32;
    let s = colors.iter().fold(Lab::default(), |s, c| Lab { l: s.l + c.l, a: s.a + c.a, b: s.b + c.b });
    Lab { l: s.l / n, a: s.a / n, b: s.b / n }
}

pub fn pixels(img: &RgbImage) -> Vec<Lab> {
    img.pixels().map(|p| Lab::from_rgb(p.0)).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Swatch {
    pub color: Lab,
    /// 佔整張圖的比例，0 到 1。
    pub share: f32,
}

/// 最多五個主色，佔比大的在前。起點固定，所以同一張圖每次結果都一樣。
pub fn palette(colors: &[Lab]) -> Vec<Swatch> {
    if colors.is_empty() {
        return vec![];
    }
    let step = (colors.len() / 4096).max(1);
    let px: Vec<Lab> = colors.iter().step_by(step).copied().collect();
    // 每次挑離現有中心最遠的當下一個起點，小塊但很醒目的顏色才不會被平均掉
    let mut centers = vec![average(&px)];
    let mut far: Vec<f32> = px.iter().map(|p| p.distance(centers[0])).collect();
    while centers.len() < 5 {
        let (i, d) = far.iter().copied().enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        if d < 0.04 {
            break;
        }
        centers.push(px[i]);
        px.iter().zip(&mut far).for_each(|(p, f)| *f = f.min(p.distance(px[i])));
    }
    let mut counts = vec![0usize; centers.len()];
    for _ in 0..8 {
        let mut sums = vec![(Lab::default(), 0usize); centers.len()];
        for p in &px {
            let k = (0..centers.len()).min_by(|&a, &b| p.distance(centers[a]).total_cmp(&p.distance(centers[b]))).unwrap();
            let (s, n) = &mut sums[k];
            *s = Lab { l: s.l + p.l, a: s.a + p.a, b: s.b + p.b };
            *n += 1;
        }
        for (k, (s, n)) in sums.into_iter().enumerate() {
            counts[k] = n;
            if n > 0 {
                let n = n as f32;
                centers[k] = Lab { l: s.l / n, a: s.a / n, b: s.b / n };
            }
        }
    }
    let mut out: Vec<Swatch> = centers
        .into_iter()
        .zip(counts)
        .filter(|(_, n)| *n > 0)
        .map(|(color, n)| Swatch { color, share: n as f32 / px.len() as f32 })
        .collect();
    out.sort_by(|a, b| b.share.total_cmp(&a.share));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_corner_of_srgb() {
        for r in [0, 1, 40, 128, 254, 255] {
            for g in [0, 77, 255] {
                for b in [0, 13, 200, 255] {
                    let back = Lab::from_rgb([r, g, b]).to_rgb();
                    for (x, y) in [r, g, b].into_iter().zip(back) {
                        assert!(x.abs_diff(y) <= 1, "{r},{g},{b} → {back:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn grays_have_no_hue_and_tones_split_where_the_design_says() {
        assert_eq!(Lab::from_rgb([120, 120, 120]).hue_bucket(), None);
        assert_eq!(Lab::from_rgb([10, 10, 20]).tone(), Tone::Dark);
        assert_eq!(Lab::from_rgb([120, 120, 120]).tone(), Tone::Mid);
        assert_eq!(Lab::from_rgb([240, 240, 230]).tone(), Tone::Light);
        let of = |c| Lab::from_rgb(c).hue_bucket().unwrap();
        // 設計稿的順序：粉紅 紅 橘 黃 黃綠 綠 青綠 青 藍 靛 紫 紫紅
        assert_eq!(of([255, 30, 20]), 1);
        assert_eq!(of([30, 90, 255]), 9);
        assert_eq!(of([40, 200, 60]), 5);
    }

    #[test]
    fn palette_keeps_a_small_vivid_patch_and_is_stable() {
        let mut px = vec![Lab::from_rgb([20, 30, 60]); 950];
        px.extend(vec![Lab::from_rgb([255, 80, 0]); 50]);
        let p = palette(&px);
        assert_eq!(p.len(), 2);
        assert!((p[0].share - 0.95).abs() < 0.01 && (p[1].share - 0.05).abs() < 0.01);
        assert_eq!(p[1].color.hue_bucket(), Lab::from_rgb([255, 80, 0]).hue_bucket());
        assert_eq!(p, palette(&px));
        assert!(palette(&[]).is_empty());
    }
}
