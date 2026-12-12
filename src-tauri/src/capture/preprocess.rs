use std::sync::OnceLock;

use image::imageops::FilterType;
use image::{Rgba, RgbaImage};

use crate::models::{AugmentRarity, RelativeBox};

/// 锚点插值通道使用的结构锚点汉字（在当前 S19 强化符文词库中零出现，且 Windows OCR 识别极稳定）
pub const ANCHOR_CHAR: char = '页';
const ANCHOR_GLYPH_W: u32 = 24;
const ANCHOR_GLYPH_H: u32 = 24;
const MAX_ANCHORED_SEGMENTS: usize = 24;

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

/// 装备名称专用清晰白底黑字预处理：
/// 紧裁真实墨迹包围盒（兼容 1 行短名与 2 行超长光明装备名），按实际行高归一化至 Windows OCR 黄金字号。
pub fn prepare_ocr_focused_text(crop: &RgbaImage, single_line_target_h: u32) -> RgbaImage {
    let Some((focused, glyph_h)) = extract_focused_ink(crop) else {
        return RgbaImage::from_pixel(64, 64, Rgba([255, 255, 255, 255]));
    };

    let (fw, fh) = focused.dimensions();
    // 若实际文字高宽比较高且相对裁剪框偏高，说明是双行折行装备名（如“光明版斯特拉克的挑战护手”），放大目标高度保留双行清晰度
    let is_multiline = crop.height() > 0
        && (glyph_h as f32 / crop.height() as f32) > 0.56
        && (fw as f32 / fh.max(1) as f32) < 4.8;
    let target_h = if is_multiline {
        single_line_target_h.saturating_mul(2).max(48)
    } else {
        single_line_target_h.max(20)
    };

    let scale = (target_h as f32 / fh.max(1) as f32).clamp(0.4, 3.0);
    let nw = ((fw as f32 * scale).round() as u32).max(1);
    let nh = ((fh as f32 * scale).round() as u32).max(1);
    let scaled = image::imageops::resize(&focused, nw, nh, FilterType::CatmullRom);

    let pad_x = 40u32;
    let pad_y = 28u32;
    let mut out = RgbaImage::from_pixel(
        scaled.width() + pad_x * 2,
        scaled.height() + pad_y * 2,
        Rgba([255, 255, 255, 255]),
    );
    image::imageops::overlay(&mut out, &scaled, pad_x as i64, pad_y as i64);
    out
}

/// 提取干净白底黑字的紧裁文字条与真实墨迹高度，滤除 S19 暗紫点阵噪点。
fn extract_focused_ink(crop: &RgbaImage) -> Option<(RgbaImage, u32)> {
    let (w, h) = crop.dimensions();
    if w == 0 || h == 0 {
        return None;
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

    if ink_count < 10 || max_x <= min_x || max_y <= min_y {
        return None;
    }

    let glyph_h = max_y - min_y + 1;
    let margin = 2u32;
    let cx1 = min_x.saturating_sub(margin);
    let cy1 = min_y.saturating_sub(margin);
    let cx2 = (max_x + 1 + margin).min(w);
    let cy2 = (max_y + 1 + margin).min(h);
    let focused =
        image::imageops::crop_imm(&gray_img, cx1, cy1, (cx2 - cx1).max(1), (cy2 - cy1).max(1))
            .to_image();
    Some((focused, glyph_h))
}

fn prepare_ocr_tiled_line_ex(
    crop: &RgbaImage,
    copies: u32,
    target_glyph_h: u32,
    gap: u32,
) -> RgbaImage {
    let Some((focused, _)) = extract_focused_ink(crop) else {
        return RgbaImage::from_pixel(64, 64, Rgba([255, 255, 255, 255]));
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

/// 通道 3（专攻纯横画/极简笔画标题，如“一二二三”、“一，二，五！”）：
/// Windows OCR 文本行检测器会将连续纯横杠字形误判为分割线而整行丢弃。
/// 本通道将白底黑字按字符列切分（自动合并左右结构偏旁），并在每个字符两侧插入
/// 几何生成的结构锚点汉字“页”（如 `页一页二页二页三页`），强制保持连续中文文本行上下文。
pub fn prepare_ocr_anchored_line(crop: &RgbaImage) -> RgbaImage {
    let Some((focused, glyph_h)) = extract_focused_ink(crop) else {
        return RgbaImage::from_pixel(64, 64, Rgba([255, 255, 255, 255]));
    };

    let segs = segment_char_columns(&focused, glyph_h);
    if segs.is_empty() || segs.len() > MAX_ANCHORED_SEGMENTS {
        return RgbaImage::from_pixel(64, 64, Rgba([255, 255, 255, 255]));
    }

    let fh = focused.height();
    let max_seg_w = segs.iter().map(|(s, e)| e - s).max().unwrap_or(1);
    // “一二二三”等全横画标题垂直包围盒偏矮，用字宽估算标准字身高度避免过度拉伸
    let ref_h = glyph_h
        .max(((max_seg_w as f32) * 0.95).round() as u32)
        .max(1);
    let scale = (ANCHOR_GLYPH_H as f32 / ref_h as f32).clamp(0.35, 2.5);

    let mut parts = Vec::with_capacity(segs.len());
    for (s, e) in segs {
        let sub = image::imageops::crop_imm(&focused, s, 0, (e - s).max(1), fh).to_image();
        let nw = ((sub.width() as f32 * scale).round() as u32).max(1);
        let nh = ((sub.height() as f32 * scale).round() as u32).max(1);
        parts.push(image::imageops::resize(
            &sub,
            nw,
            nh,
            FilterType::CatmullRom,
        ));
    }

    let anchor = render_anchor_glyph();
    let (aw, ah) = anchor.dimensions();
    let max_part_h = parts.iter().map(RgbaImage::height).max().unwrap_or(ah);
    let line_h = ah.max(max_part_h);

    let pad_x = 40u32;
    let pad_y = 28u32;
    let gap = 4u32;
    let parts_w: u32 = parts.iter().map(RgbaImage::width).sum();
    let total_w =
        pad_x * 2 + aw * (parts.len() as u32 + 1) + parts_w + gap * (parts.len() as u32 * 2);
    let total_h = pad_y * 2 + line_h;

    let mut out = RgbaImage::from_pixel(total_w, total_h, Rgba([255, 255, 255, 255]));
    let mut x = pad_x;
    for part in &parts {
        let ay = pad_y + (line_h - ah) / 2;
        image::imageops::overlay(&mut out, anchor, x as i64, ay as i64);
        x += aw + gap;

        let py = pad_y + (line_h - part.height()) / 2;
        image::imageops::overlay(&mut out, part, x as i64, py as i64);
        x += part.width() + gap;
    }
    let ay = pad_y + (line_h - ah) / 2;
    image::imageops::overlay(&mut out, anchor, x as i64, ay as i64);
    out
}

/// 剥离锚点插值通道引入的分隔锚点字符：
/// - 单个锚点（分隔/首尾）或连续 2 个锚点（中间某字漏识）均剥离；
/// - 连续 k >= 3 个锚点说明原词本身包含锚点字，按 `(k - 1) / 2` 无损还原。
pub fn strip_anchored_ocr_text(raw: &str, anchor: char) -> String {
    let chars: Vec<char> = raw.trim().chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0usize;

    while i < chars.len() {
        if chars[i] == anchor {
            let mut j = i;
            while j < chars.len() && chars[j] == anchor {
                j += 1;
            }
            let run = j - i;
            if run >= 3 {
                for _ in 0..((run - 1) / 2) {
                    out.push(anchor);
                }
            }
            i = j;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }

    out.trim().to_string()
}

/// 基于已标定的标题框几何推导卡片正文描述区（自动适配不同分辨率与宽高比）
pub fn derive_description_box(name_box: RelativeBox) -> RelativeBox {
    let r = name_box.normalized();
    let nw = r.width();
    let nh = r.height();
    RelativeBox::new(
        r.x1 - nw * 0.08,
        r.y2,
        r.x2 + nw * 0.08,
        r.y2 + nh * 4.8,
    )
}

/// 描述区预处理：将多行正文裁剪区归一化至 200px 高度并补充纯黑留白
pub fn prepare_ocr_description(crop: &RgbaImage) -> RgbaImage {
    let (w, h) = crop.dimensions();
    if w == 0 || h == 0 {
        return RgbaImage::from_pixel(64, 64, Rgba([0, 0, 0, 255]));
    }

    let target_h = 200u32;
    let scaled = if (h as i32 - target_h as i32).abs() > 10 {
        let ratio = target_h as f32 / h as f32;
        let nw = ((w as f32 * ratio).round() as u32).max(1);
        image::imageops::resize(crop, nw, target_h, FilterType::CatmullRom)
    } else {
        crop.clone()
    };

    let pad = 24u32;
    let mut canvas = RgbaImage::from_pixel(
        scaled.width() + pad * 2,
        scaled.height() + pad * 2,
        Rgba([0, 0, 0, 255]),
    );
    image::imageops::overlay(&mut canvas, &scaled, pad as i64, pad as i64);
    canvas
}

fn segment_char_columns(focused: &RgbaImage, glyph_h: u32) -> Vec<(u32, u32)> {
    let (fw, fh) = focused.dimensions();
    if fw == 0 || fh == 0 {
        return Vec::new();
    }

    let mut segs: Vec<(u32, u32)> = Vec::new();
    let mut in_seg = false;
    let mut start = 0u32;

    for x in 0..fw {
        let has_ink = (0..fh).any(|y| focused.get_pixel(x, y)[0] < 170);
        if has_ink && !in_seg {
            start = x;
            in_seg = true;
        } else if !has_ink && in_seg {
            segs.push((start, x));
            in_seg = false;
        }
    }
    if in_seg {
        segs.push((start, fw));
    }

    // 贪心按最小间距合并被拆开的左右偏旁（合并后不超过单字最大宽度）
    let max_char_w = (glyph_h as f32 * 1.05).max(8.0);
    let max_gap = (glyph_h as f32 * 0.30).max(2.0);
    loop {
        if segs.len() <= 1 {
            break;
        }
        let mut best_idx: Option<usize> = None;
        let mut best_gap = f32::INFINITY;
        for i in 0..(segs.len() - 1) {
            let gap = segs[i + 1].0.saturating_sub(segs[i].1) as f32;
            let span = (segs[i + 1].1 - segs[i].0) as f32;
            if span <= max_char_w && gap <= max_gap && gap < best_gap {
                best_gap = gap;
                best_idx = Some(i);
            }
        }
        if let Some(i) = best_idx {
            segs[i].1 = segs[i + 1].1;
            segs.remove(i + 1);
        } else {
            break;
        }
    }

    segs
}

/// 几何栅格化 24×24 抗锯齿锚点汉字“页”（纯线段距离场，零外部字体依赖，全局仅计算一次）
fn render_anchor_glyph() -> &'static RgbaImage {
    static GLYPH: OnceLock<RgbaImage> = OnceLock::new();
    GLYPH.get_or_init(|| {
        const STROKES: &[(f32, f32, f32, f32, f32)] = &[
            (1.5, 2.2, 22.5, 2.2, 1.35),   // 顶横
            (11.8, 2.2, 10.2, 6.8, 1.30),  // 短撇
            (4.2, 7.0, 19.8, 7.0, 1.35),   // 框顶
            (4.2, 7.0, 4.2, 16.5, 1.35),   // 框左
            (19.8, 7.0, 19.8, 16.5, 1.35), // 框右
            (12.0, 10.2, 11.4, 15.8, 1.35),// 中竖
            (11.4, 15.8, 8.2, 19.8, 1.35), // 左撇上段
            (8.2, 19.8, 2.2, 22.3, 1.30),  // 左撇下段
            (13.2, 16.4, 21.8, 22.2, 1.35),// 右点
        ];

        let mut img = RgbaImage::from_pixel(
            ANCHOR_GLYPH_W,
            ANCHOR_GLYPH_H,
            Rgba([255, 255, 255, 255]),
        );
        for y in 0..ANCHOR_GLYPH_H {
            for x in 0..ANCHOR_GLYPH_W {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let mut cov = 0.0f32;
                for &(x1, y1, x2, y2, hw) in STROKES {
                    let d = dist_to_segment(px, py, x1, y1, x2, y2);
                    cov = cov.max((hw + 0.5 - d).clamp(0.0, 1.0));
                }
                let ink = ((1.0 - cov) * 255.0).round() as u8;
                img.put_pixel(x, y, Rgba([ink, ink, ink, 255]));
            }
        }
        img
    })
}

fn dist_to_segment(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let l2 = dx * dx + dy * dy;
    if l2 <= 1e-6 {
        return (px - x1).hypot(py - y1);
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / l2).clamp(0.0, 1.0);
    (px - (x1 + t * dx)).hypot(py - (y1 + t * dy))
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

    #[test]
    fn strips_anchored_separators_and_preserves_literal_anchors() {
        assert_eq!(strip_anchored_ocr_text("页一页二页二页三页", ANCHOR_CHAR), "一二二三");
        assert_eq!(strip_anchored_ocr_text("页盲页盒页", ANCHOR_CHAR), "盲盒");
        assert_eq!(strip_anchored_ocr_text("页页", ANCHOR_CHAR), "");
        assert_eq!(strip_anchored_ocr_text("页", ANCHOR_CHAR), "");
        // 中间字符漏识形成双锚点，不应误输出锚点字
        assert_eq!(strip_anchored_ocr_text("页手页气页不页页+页", ANCHOR_CHAR), "手气不+");
        // 原词本身包含锚点字时形成连续 3/5 个锚点，应无损还原
        assert_eq!(strip_anchored_ocr_text("页页页条页", ANCHOR_CHAR), "页条");
        assert_eq!(strip_anchored_ocr_text("页台页页页", ANCHOR_CHAR), "台页");
        assert_eq!(strip_anchored_ocr_text("页页页页页", ANCHOR_CHAR), "页页");
    }

    #[test]
    fn derives_description_box_below_name_box() {
        let name_box = RelativeBox::new(0.434, 0.486, 0.566, 0.525);
        let desc = derive_description_box(name_box);
        assert!(desc.x1 < name_box.x1);
        assert!(desc.x2 > name_box.x2);
        assert!((desc.y1 - name_box.y2).abs() < 1e-5);
        assert!(desc.y2 > 0.68 && desc.y2 < 0.75);
    }

    #[test]
    fn segments_horizontal_strokes_without_merging_distinct_chars() {
        // 模拟 4 个宽度 20px、间距 4px 的纯横画字符（高度 18px）
        let mut img = RgbaImage::from_pixel(100, 22, Rgba([255, 255, 255, 255]));
        for i in 0..4u32 {
            let x0 = 4 + i * 24;
            for x in x0..(x0 + 20) {
                for y in 9..13 {
                    img.put_pixel(x, y, Rgba([0, 0, 0, 255]));
                }
            }
        }
        let segs = segment_char_columns(&img, 18);
        assert_eq!(segs.len(), 4);
    }

    #[test]
    fn merges_split_left_right_radicals() {
        // 模拟 2 个汉字：第一个字被拆为 10px + 2px空隙 + 12px（总宽 24 <= 26*1.05），第二个字宽 24px
        let mut img = RgbaImage::from_pixel(70, 30, Rgba([255, 255, 255, 255]));
        for &(x0, x1) in &[(4u32, 14u32), (16u32, 28u32), (32u32, 56u32)] {
            for x in x0..x1 {
                for y in 2..28 {
                    img.put_pixel(x, y, Rgba([0, 0, 0, 255]));
                }
            }
        }
        let segs = segment_char_columns(&img, 26);
        assert_eq!(segs, vec![(4, 28), (32, 56)]);
    }
}
