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

/// 通道 1（首选）：将标题裁剪区使用 CatmullRom 归一化到目标高度（如 38px / 56px）并添加纯黑边距，
/// 避免 Lanczos3 在点阵背景上引入振铃伪影。
pub fn prepare_ocr_normalized(crop: &RgbaImage, target_h: u32) -> RgbaImage {
    let (w, h) = crop.dimensions();
    if w == 0 || h == 0 {
        return RgbaImage::from_pixel(64, 64, Rgba([0, 0, 0, 255]));
    }

    let target_h = target_h.max(24);
    let ratio = target_h as f32 / h as f32;
    let nw = ((w as f32 * ratio).round() as u32).max(1);
    let scaled = if (h as i32 - target_h as i32).abs() > 2 {
        image::imageops::resize(crop, nw, target_h, FilterType::CatmullRom)
    } else {
        crop.clone()
    };

    let pad_x = 44u32;
    let pad_y = 28u32;
    let mut canvas = RgbaImage::from_pixel(
        scaled.width() + pad_x * 2,
        scaled.height() + pad_y * 2,
        Rgba([0, 0, 0, 255]),
    );
    image::imageops::overlay(&mut canvas, &scaled, pad_x as i64, pad_y as i64);
    canvas
}

/// 通道 2（专攻 2 字短标题 / 点阵噪点背景）：
/// 1. 使用峰值亮度 + 低饱和度滤除 S19 暗紫点阵，生成干净白底黑字；
/// 2. 紧裁真实文字包围盒，将字高归一化到 Windows OCR 粗体中文黄金字高（22px，避免上下结构汉字被拆行）；
/// 3. 将紧裁后的文字紧凑平铺 3 次拼成完整文本行，彻底避免 2 字短词被当作图标过滤。
pub fn prepare_ocr_tiled_line(crop: &RgbaImage, copies: u32) -> RgbaImage {
    prepare_ocr_tiled_line_ex(crop, copies, 22, 2)
}

fn prepare_ocr_tiled_line_ex(
    crop: &RgbaImage,
    copies: u32,
    target_glyph_h: u32,
    gap: u32,
) -> RgbaImage {
    let (w, h) = crop.dimensions();
    if w == 0 || h == 0 {
        return RgbaImage::from_pixel(64, 64, Rgba([255, 255, 255, 255]));
    }

    let mut text_lumas = Vec::with_capacity((w * h) as usize);
    for p in crop.pixels() {
        let (_, s, v) = rgb_to_hsv(p[0], p[1], p[2]);
        let luma = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        let score = if s > 0.45 && v < 0.72 { 0.0 } else { luma };
        text_lumas.push(score as u8);
    }

    let mut sorted = text_lumas.clone();
    sorted.sort_unstable();
    let p99 = sorted
        .get(((sorted.len() as f32) * 0.992).min((sorted.len().saturating_sub(1)) as f32) as usize)
        .copied()
        .unwrap_or(220)
        .max(160);

    let low_cut = (p99 as f32 * 0.45).clamp(90.0, 145.0);
    let high_cut = (p99 as f32 * 0.85).max(low_cut + 30.0);

    let mut gray_img = RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]));
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut ink_count = 0u32;

    for y in 0..h {
        for x in 0..w {
            let s_val = text_lumas[(y * w + x) as usize] as f32;
            let t = ((s_val - low_cut) / (high_cut - low_cut)).clamp(0.0, 1.0);
            let ink = ((1.0 - t) * 255.0).round() as u8;
            gray_img.put_pixel(x, y, Rgba([ink, ink, ink, 255]));
            if ink < 170 {
                ink_count += 1;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    let focused = if ink_count >= 10 && max_x > min_x && max_y > min_y {
        let margin = 2u32;
        let cx1 = min_x.saturating_sub(margin);
        let cy1 = min_y.saturating_sub(margin);
        let cx2 = (max_x + 1 + margin).min(w);
        let cy2 = (max_y + 1 + margin).min(h);
        image::imageops::crop_imm(&gray_img, cx1, cy1, (cx2 - cx1).max(1), (cy2 - cy1).max(1))
            .to_image()
    } else {
        gray_img
    };

    let (fw, fh) = focused.dimensions();
    let scale = (target_glyph_h as f32 / fh.max(1) as f32).clamp(0.35, 2.5);
    let nw = ((fw as f32 * scale).round() as u32).max(1);
    let nh = ((fh as f32 * scale).round() as u32).max(1);
    let tile = image::imageops::resize(&focused, nw, nh, FilterType::CatmullRom);

    let copies = copies.max(1);
    let pad_x = 40u32;
    let pad_y = 28u32;
    let total_w = pad_x * 2 + tile.width() * copies + gap * (copies - 1);
    let total_h = pad_y * 2 + tile.height();

    let mut out = RgbaImage::from_pixel(total_w, total_h, Rgba([255, 255, 255, 255]));
    for i in 0..copies {
        let x = pad_x + i * (tile.width() + gap);
        image::imageops::overlay(&mut out, &tile, x as i64, pad_y as i64);
    }
    out
}

/// 若 OCR 结果来自平铺重复行（如“盲盒盲盒盲盒”），提取出现次数最多/最完整的单片文本
pub fn collapse_tiled_ocr_text(raw: &str, copies: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || copies <= 1 {
        return trimmed.to_string();
    }

    // 先检查空格分隔的多个片段
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.len() >= 2 {
        return pick_best_segment(&parts);
    }

    // 无空格（被 collapse_cjk_spaces 拼接成了连续串，如“盲盒盲盒盲盒”）
    let chars: Vec<char> = trimmed.chars().collect();
    let total = chars.len();
    for k in (2..=copies).rev() {
        if total >= k * 2 && total % k == 0 {
            let chunk_len = total / k;
            let segments: Vec<String> = chars
                .chunks(chunk_len)
                .map(|c| c.iter().collect())
                .collect();
            let refs: Vec<&str> = segments.iter().map(String::as_str).collect();
            return pick_best_segment(&refs);
        }
    }

    // 若其中某份多/少识了 1 个字，取近似三分之一长度的前缀/中段里重叠度最高的一段
    if total >= copies * 2 {
        let approx = (total as f32 / copies as f32).round() as usize;
        if approx >= 2 && approx < total {
            let first: String = chars[..approx].iter().collect();
            let mid_start = (total.saturating_sub(approx)) / 2;
            let mid: String = chars[mid_start..mid_start + approx].iter().collect();
            let last: String = chars[total - approx..].iter().collect();
            if first == mid || first == last {
                return first;
            }
            if mid == last {
                return mid;
            }
            return mid;
        }
    }

    trimmed.to_string()
}

fn pick_best_segment(segments: &[&str]) -> String {
    let mut best = segments[0];
    let mut best_count = 0usize;
    for &seg in segments {
        let count = segments.iter().filter(|&&other| other == seg).count();
        if count > best_count || (count == best_count && seg.chars().count() > best.chars().count())
        {
            best_count = count;
            best = seg;
        }
    }
    best.to_string()
}

/// 根据图标高亮区 HSV 色系估计强化符文阶位（白银 / 黄金 / 棱彩），仅作同名消歧辅助
pub fn detect_augment_rarity(icon_crop: &RgbaImage) -> AugmentRarity {
    let mut bright_pixels = 0u32;
    let mut prismatic_votes = 0u32;
    let mut gold_votes = 0u32;
    let mut silver_votes = 0u32;

    for p in icon_crop.pixels() {
        let (h, s, v) = rgb_to_hsv(p[0], p[1], p[2]);
        // 过滤 S19 暗底与暗紫点阵（V ≈ 0.45~0.55），仅统计图标主体高亮像素
        if v < 0.62 {
            continue;
        }
        bright_pixels += 1;

        if s > 0.36 && (22.0..=58.0).contains(&h) {
            gold_votes += 1;
        } else if s > 0.42 && (260.0..=340.0).contains(&h) {
            prismatic_votes += 1;
        } else if s < 0.30 {
            silver_votes += 1;
        }
    }

    if bright_pixels < 30 {
        return AugmentRarity::Unknown;
    }

    let denom = bright_pixels as f32;
    let p_ratio = prismatic_votes as f32 / denom;
    let g_ratio = gold_votes as f32 / denom;
    let s_ratio = silver_votes as f32 / denom;

    if g_ratio > 0.30 {
        AugmentRarity::Gold
    } else if p_ratio > 0.25 {
        AugmentRarity::Prismatic
    } else if s_ratio > 0.45 {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapses_tiled_repeats_cleanly() {
        assert_eq!(collapse_tiled_ocr_text("盲盒盲盒盲盒", 3), "盲盒");
        assert_eq!(collapse_tiled_ocr_text("盲盒 盲盒 盲盒", 3), "盲盒");
        assert_eq!(collapse_tiled_ocr_text("休眠锻炉休眠锻炉休眠锻炉", 3), "休眠锻炉");
    }
}
