use image::imageops::FilterType;
use image::{Rgba, RgbaImage};

use crate::models::{AugmentRarity, RelativeBox};

pub fn crop_relative(image: &RgbaImage, region: RelativeBox) -> RgbaImage {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return RgbaImage::new(1, 1);
    }

    let r = region.normalized();
    let x1 = ((r.x1 * w as f32).floor() as u32).min(w.saturating_sub(1));
    let y1 = ((r.y1 * h as f32).floor() as u32).min(h.saturating_sub(1));
    let x2 = ((r.x2 * w as f32).ceil() as u32).clamp(x1 + 1, w);
    let y2 = ((r.y2 * h as f32).ceil() as u32).clamp(y1 + 1, h);

    let cw = (x2 - x1).max(1);
    let ch = (y2 - y1).max(1);
    image::imageops::crop_imm(image, x1, y1, cw, ch).to_image()
}

/// 放大并加边距的原色文字裁剪图（适合清晰亮底或彩色字）
pub fn prepare_ocr_padded(crop: &RgbaImage) -> RgbaImage {
    let (w, h) = crop.dimensions();
    let scale = if h < 48 {
        3
    } else if h < 80 {
        2
    } else {
        1
    };
    let scaled = if scale > 1 {
        image::imageops::resize(crop, w * scale, h * scale, FilterType::CatmullRom)
    } else {
        crop.clone()
    };

    // 采样角落背景色作为填充色，避免边界截断导致 Windows OCR 丢字
    let pad = 20u32;
    let bg = sample_border_color(&scaled);
    let mut canvas = RgbaImage::from_pixel(scaled.width() + pad * 2, scaled.height() + pad * 2, bg);
    image::imageops::overlay(&mut canvas, &scaled, pad as i64, pad as i64);
    canvas
}

/// 高对比度白底黑字增强图：云顶符文标题为深底白字，反转+对比度拉伸后 Windows OCR 更稳定
pub fn prepare_ocr_high_contrast(crop: &RgbaImage) -> RgbaImage {
    let (w, h) = crop.dimensions();
    let scale = if h < 48 {
        3
    } else if h < 80 {
        2
    } else {
        1
    };
    let scaled = if scale > 1 {
        image::imageops::resize(crop, w * scale, h * scale, FilterType::CatmullRom)
    } else {
        crop.clone()
    };

    let pad = 22u32;
    let out_w = scaled.width() + pad * 2;
    let out_h = scaled.height() + pad * 2;
    let mut out = RgbaImage::from_pixel(out_w, out_h, Rgba([255, 255, 255, 255]));

    // 自适应统计高亮像素，将亮文字映射为深黑，暗背景映射为纯白
    let mut lumas = Vec::with_capacity((scaled.width() * scaled.height()) as usize);
    for p in scaled.pixels() {
        let l = (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) as u8;
        lumas.push(l);
    }
    lumas.sort_unstable();
    let p92 = lumas
        .get((lumas.len() as f32 * 0.92) as usize)
        .copied()
        .unwrap_or(200)
        .max(150);
    let low_cut = (p92 as f32 * 0.58).clamp(80.0, 155.0);
    let high_cut = (p92 as f32 * 0.92).max(low_cut + 25.0);

    for (x, y, p) in scaled.enumerate_pixels() {
        let l = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        let t = ((l - low_cut) / (high_cut - low_cut)).clamp(0.0, 1.0);
        // 亮文字 -> 黑(0)，暗背景 -> 白(255)
        let ink = ((1.0 - t) * 255.0).round() as u8;
        out.put_pixel(x + pad, y + pad, Rgba([ink, ink, ink, 255]));
    }

    out
}

fn sample_border_color(img: &RgbaImage) -> Rgba<u8> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Rgba([16, 20, 28, 255]);
    }
    let samples = [
        *img.get_pixel(0, 0),
        *img.get_pixel(w - 1, 0),
        *img.get_pixel(0, h - 1),
        *img.get_pixel(w - 1, h - 1),
    ];
    let r = (samples.iter().map(|p| p[0] as u32).sum::<u32>() / 4) as u8;
    let g = (samples.iter().map(|p| p[1] as u32).sum::<u32>() / 4) as u8;
    let b = (samples.iter().map(|p| p[2] as u32).sum::<u32>() / 4) as u8;
    Rgba([r, g, b, 255])
}

/// 根据图标与边框 HSV 色系估计强化符文阶位（白银 / 黄金 / 棱彩），仅作同名消歧辅助
pub fn detect_augment_rarity(icon_crop: &RgbaImage) -> AugmentRarity {
    let total = (icon_crop.width() * icon_crop.height()) as f32;
    if total < 16.0 {
        return AugmentRarity::Unknown;
    }

    let mut prismatic_votes = 0u32;
    let mut gold_votes = 0u32;
    let mut silver_votes = 0u32;

    for p in icon_crop.pixels() {
        let (h, s, v) = rgb_to_hsv(p[0], p[1], p[2]);
        if v < 0.22 {
            continue;
        }
        // 棱彩：高饱和蓝紫/品红/霓虹青或极亮虹光
        if (s > 0.35 && v > 0.45 && (195.0..=325.0).contains(&h))
            || (v > 0.92 && s > 0.15)
        {
            prismatic_votes += 1;
        } else if s > 0.38 && v > 0.42 && (22.0..=58.0).contains(&h) {
            // 黄金：明显暖黄/金橙色
            gold_votes += 1;
        } else if s < 0.22 && v > 0.42 {
            // 白银：低饱和中性灰白/银色
            silver_votes += 1;
        }
    }

    let p_ratio = prismatic_votes as f32 / total;
    let g_ratio = gold_votes as f32 / total;
    let s_ratio = silver_votes as f32 / total;

    if p_ratio > 0.12 && p_ratio >= g_ratio * 0.9 {
        AugmentRarity::Prismatic
    } else if g_ratio > 0.10 && g_ratio > p_ratio {
        AugmentRarity::Gold
    } else if s_ratio > 0.12 {
        AugmentRarity::Silver
    } else {
        AugmentRarity::Unknown
    }
}

fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;

    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;

    let h = if delta <= f32::EPSILON {
        0.0
    } else if (max - rf).abs() <= f32::EPSILON {
        60.0 * (((gf - bf) / delta).rem_euclid(6.0))
    } else if (max - gf).abs() <= f32::EPSILON {
        60.0 * (((bf - rf) / delta) + 2.0)
    } else {
        60.0 * (((rf - gf) / delta) + 4.0)
    };

    let s = if max <= f32::EPSILON { 0.0 } else { delta / max };
    (h, s, max)
}
