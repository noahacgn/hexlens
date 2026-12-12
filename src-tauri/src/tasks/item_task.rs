use std::time::Instant;

use chrono::Utc;
use image::RgbaImage;
use tracing::{debug, info};

use crate::capture::preprocess::{
    collapse_tiled_ocr_text, crop_relative, prepare_ocr_focused_text, prepare_ocr_normalized,
    prepare_ocr_tiled_line,
};
use crate::models::{
    default_armory_region, ArmoryRegion, AugmentRarity, DatasetBundle, ItemDataset,
    RecognitionRunResult, RelativeBox, SlotRecognitionResult,
};
use crate::ocr::matcher::match_item;
use crate::ocr::{OcrError, OcrSession};
use crate::tasks::RecognitionTask;

#[derive(Debug, Clone, PartialEq)]
pub struct ItemSlotRegion {
    pub index: usize,
    pub card_box: RelativeBox,
    pub name_box: RelativeBox,
    pub badge_anchor: [f32; 2],
}

pub struct ItemRecognitionTask;

impl RecognitionTask for ItemRecognitionTask {
    fn id(&self) -> &'static str {
        "item"
    }

    fn display_name(&self) -> &'static str {
        "装备评级"
    }

    fn execute_on_image(
        &self,
        image: &RgbaImage,
        datasets: &DatasetBundle,
        window_title: String,
        from_sample: bool,
    ) -> Result<RecognitionRunResult, OcrError> {
        let region = default_armory_region();
        run_with_armory_region(
            image,
            &region,
            &datasets.items,
            window_title,
            from_sample,
            true,
        )
    }
}

fn is_dark_armory_bg(r: u8, g: u8, b: u8) -> bool {
    r < 34 && g < 42 && b < 48
}

/// 视觉探测底部武器库卡片区，自动识别当前弹出的是 2/3/4/5 张卡片并返回精确卡槽坐标。
/// 非武器库画面（如强化符文界面、普通备战/战斗画面、常规英雄商店）返回空列表。
pub fn detect_armory_slots(image: &RgbaImage, region: &ArmoryRegion) -> Vec<ItemSlotRegion> {
    let (img_w, img_h) = image.dimensions();
    if img_w < 320 || img_h < 180 {
        return Vec::new();
    }

    let panel = region.panel_box.normalized();
    let name_band = region.name_band.normalized();

    let px1 = ((panel.x1 * img_w as f32).floor() as u32).min(img_w - 1);
    let px2 = ((panel.x2 * img_w as f32).ceil() as u32).clamp(px1 + 1, img_w);
    let py1 = ((panel.y1 * img_h as f32).floor() as u32).min(img_h - 1);
    let py2 = ((panel.y2 * img_h as f32).ceil() as u32).clamp(py1 + 1, img_h);

    let panel_w = px2 - px1;
    let panel_h = py2 - py1;
    if panel_w < 80 || panel_h < 20 {
        return Vec::new();
    }

    // 1. 采样卡片下半部分主体带（图标下方、底边框上方），区分卡片表面与武器库深色背景缝隙
    let body_y1 = (py1 + ((panel_h as f32) * 0.46).round() as u32).min(py2 - 1);
    let body_y2 = (py1 + ((panel_h as f32) * 0.88).round() as u32).clamp(body_y1 + 1, py2);
    let row_step = ((body_y2 - body_y1) / 24).max(1);

    let mut non_dark_ratios = Vec::with_capacity(panel_w as usize);
    for x in px1..px2 {
        let mut total = 0u32;
        let mut non_dark = 0u32;
        let mut y = body_y1;
        while y < body_y2 {
            let p = image.get_pixel(x, y);
            total += 1;
            if !is_dark_armory_bg(p[0], p[1], p[2]) {
                non_dark += 1;
            }
            y += row_step;
        }
        non_dark_ratios.push(non_dark as f32 / total.max(1) as f32);
    }

    // 2. 提取非暗背景的连续列区间，并桥接极窄 1~3px 的局部暗点
    let mut is_card: Vec<bool> = non_dark_ratios.iter().map(|&r| r >= 0.45).collect();
    let max_hole = ((panel_w as f32 * 0.004).round() as usize).clamp(1, 5);
    let mut i = 0usize;
    while i < is_card.len() {
        if !is_card[i] {
            let start = i;
            while i < is_card.len() && !is_card[i] {
                i += 1;
            }
            if start > 0 && i < is_card.len() && (i - start) <= max_hole {
                for flag in &mut is_card[start..i] {
                    *flag = true;
                }
            }
        } else {
            i += 1;
        }
    }

    let mut raw_runs: Vec<(usize, usize)> = Vec::new();
    let mut idx = 0usize;
    while idx < is_card.len() {
        if is_card[idx] {
            let start = idx;
            while idx < is_card.len() && is_card[idx] {
                idx += 1;
            }
            raw_runs.push((start, idx));
        } else {
            idx += 1;
        }
    }

    // 3. 过滤符合合理卡宽比例的候选区间（相对于武器库面板宽，标准 16:9 下卡宽占比约 0.1806）
    let min_card_w = (panel_w as f32 * 0.13).max(24.0);
    let max_card_w = (panel_w as f32 * 0.26).max(min_card_w + 8.0);
    let runs: Vec<(usize, usize)> = raw_runs
        .into_iter()
        .filter(|&(s, e)| {
            let w = (e - s) as f32;
            w >= min_card_w && w <= max_card_w
        })
        .collect();

    if !(2..=5).contains(&runs.len()) {
        return Vec::new();
    }

    // 4. 校验卡宽一致性
    let min_w = runs.iter().map(|(s, e)| e - s).min().unwrap_or(1) as f32;
    let max_w = runs.iter().map(|(s, e)| e - s).max().unwrap_or(1) as f32;
    if max_w / min_w > 1.25 {
        return Vec::new();
    }

    // 5. 校验相邻卡片间隙为深色武器库底板且间距均匀
    let min_gap_px = (panel_w as f32 * 0.004).max(2.0);
    let max_gap_px = (panel_w as f32 * 0.045).max(min_gap_px + 4.0);
    let mut pitches = Vec::with_capacity(runs.len().saturating_sub(1));
    for pair in runs.windows(2) {
        let gap_start = pair[0].1;
        let gap_end = pair[1].0;
        if gap_end <= gap_start {
            return Vec::new();
        }
        let gap_w = (gap_end - gap_start) as f32;
        if gap_w < min_gap_px || gap_w > max_gap_px {
            return Vec::new();
        }
        let dark_mean: f32 = non_dark_ratios[gap_start..gap_end]
            .iter()
            .map(|&r| 1.0 - r)
            .sum::<f32>()
            / gap_w;
        if dark_mean < 0.60 {
            return Vec::new();
        }
        let c0 = (pair[0].0 + pair[0].1) as f32 * 0.5;
        let c1 = (pair[1].0 + pair[1].1) as f32 * 0.5;
        pitches.push(c1 - c0);
    }

    if pitches.len() >= 2 {
        let min_p = pitches.iter().copied().fold(f32::INFINITY, f32::min);
        let max_p = pitches.iter().copied().fold(0.0f32, f32::max);
        if max_p / min_p.max(1.0) > 1.18 {
            return Vec::new();
        }
    }

    // 6. 校验整体水平居中（排除偏右排布的常规英雄商店）
    let group_center = (runs.first().unwrap().0 + runs.last().unwrap().1) as f32 * 0.5;
    let panel_center = panel_w as f32 * 0.5;
    if (group_center - panel_center).abs() > panel_w as f32 * 0.08 {
        return Vec::new();
    }

    // 7. 校验武器库面板上下文（上方深色内衬条或左右深色留白至少满足其一）
    let top_strip_y1 = ((panel.y1 - 0.020).clamp(0.0, 1.0) * img_h as f32).floor() as u32;
    let top_strip_y2 = ((panel.y1 - 0.003).clamp(0.0, 1.0) * img_h as f32).ceil() as u32;
    let top_dark_ratio = if top_strip_y2 > top_strip_y1 {
        let x_step = (panel_w / 60).max(1);
        let y_step = ((top_strip_y2 - top_strip_y1) / 6).max(1);
        let mut tot = 0u32;
        let mut dark = 0u32;
        let mut y = top_strip_y1;
        while y < top_strip_y2 {
            let mut x = px1;
            while x < px2 {
                let p = image.get_pixel(x, y);
                tot += 1;
                if is_dark_armory_bg(p[0], p[1], p[2]) {
                    dark += 1;
                }
                x += x_step;
            }
            y += y_step;
        }
        dark as f32 / tot.max(1) as f32
    } else {
        0.0
    };

    let left_margin_end = runs.first().unwrap().0;
    let right_margin_start = runs.last().unwrap().1;
    let side_sample = ((panel_w as f32 * 0.025).round() as usize).max(4);
    let left_dark = if left_margin_end >= side_sample {
        let s = left_margin_end - side_sample;
        non_dark_ratios[s..left_margin_end]
            .iter()
            .map(|&r| 1.0 - r)
            .sum::<f32>()
            / side_sample as f32
    } else {
        0.0
    };
    let right_dark = if right_margin_start + side_sample <= non_dark_ratios.len() {
        let e = right_margin_start + side_sample;
        non_dark_ratios[right_margin_start..e]
            .iter()
            .map(|&r| 1.0 - r)
            .sum::<f32>()
            / side_sample as f32
    } else {
        0.0
    };

    if top_dark_ratio < 0.55 && (left_dark < 0.60 || right_dark < 0.60) {
        return Vec::new();
    }

    // 8. 组装最终相对坐标卡槽
    runs.into_iter()
        .enumerate()
        .map(|(slot_idx, (s, e))| {
            let cx1 = (px1 as f32 + s as f32) / img_w as f32;
            let cx2 = (px1 as f32 + e as f32) / img_w as f32;
            let card_w_rel = (cx2 - cx1).max(0.01);
            let inset = card_w_rel * 0.045;
            ItemSlotRegion {
                index: slot_idx,
                card_box: RelativeBox::new(cx1, panel.y1, cx2, panel.y2),
                name_box: RelativeBox::new(
                    cx1 + inset,
                    name_band.y1,
                    cx2 - inset,
                    name_band.y2,
                ),
                badge_anchor: [((cx1 + cx2) * 0.5).clamp(0.04, 0.96), region.badge_y.clamp(0.05, 0.98)],
            }
        })
        .collect()
}

/// 当视觉边界在异常主题下未检出时，根据标定面板几何对称生成 3/4/5 槽兜底布局
pub fn fallback_symmetric_slots(region: &ArmoryRegion, count: usize) -> Vec<ItemSlotRegion> {
    let count = count.clamp(2, 5);
    let panel = region.panel_box.normalized();
    let name_band = region.name_band.normalized();
    let pw = panel.width();
    let center_x = (panel.x1 + panel.x2) * 0.5;
    let card_w = pw * 0.1806;
    let pitch = pw * 0.1961;
    let half_span = (count as f32 - 1.0) * 0.5 * pitch;

    (0..count)
        .map(|idx| {
            let cx = center_x - half_span + idx as f32 * pitch;
            let cx1 = (cx - card_w * 0.5).clamp(0.0, 1.0);
            let cx2 = (cx + card_w * 0.5).clamp(0.0, 1.0);
            let inset = card_w * 0.045;
            ItemSlotRegion {
                index: idx,
                card_box: RelativeBox::new(cx1, panel.y1, cx2, panel.y2),
                name_box: RelativeBox::new(
                    cx1 + inset,
                    name_band.y1,
                    cx2 - inset,
                    name_band.y2,
                ),
                badge_anchor: [cx.clamp(0.04, 0.96), region.badge_y.clamp(0.05, 0.98)],
            }
        })
        .collect()
}

pub fn run_with_armory_region(
    image: &RgbaImage,
    region: &ArmoryRegion,
    dataset: &ItemDataset,
    window_title: String,
    from_sample: bool,
    allow_geometric_fallback: bool,
) -> Result<RecognitionRunResult, OcrError> {
    let detected = detect_armory_slots(image, region);
    if !detected.is_empty() {
        return run_on_slots(image, &detected, dataset, window_title, from_sample);
    }

    if !allow_geometric_fallback {
        let (img_w, img_h) = image.dimensions();
        return Ok(RecognitionRunResult {
            task_id: "item".to_string(),
            timestamp: Utc::now().to_rfc3339(),
            elapsed_ms: 0,
            window_title,
            image_width: img_w,
            image_height: img_h,
            slots: Vec::new(),
            from_sample,
            notice: Some("未在武器库区域探测到装备卡片".to_string()),
        });
    }

    // 校准测试等强制装备模式下，若视觉边框未命中则按 4 -> 3 -> 5 槽对称模板尝试，取最高分
    let mut best_res: Option<RecognitionRunResult> = None;
    let mut best_total_score = -1.0f32;
    for count in [4usize, 3, 5] {
        let slots = fallback_symmetric_slots(region, count);
        let res = run_on_slots(image, &slots, dataset, window_title.clone(), from_sample)?;
        let matched_cnt = res.slots.iter().filter(|s| s.matched_name.is_some()).count();
        let total_conf: f32 = res.slots.iter().map(|s| s.confidence).sum();
        if total_conf > best_total_score {
            best_total_score = total_conf;
            best_res = Some(res);
        }
        if matched_cnt == count && total_conf >= count as f32 * 0.85 {
            break;
        }
    }

    Ok(best_res.unwrap())
}

pub fn run_on_slots(
    image: &RgbaImage,
    slot_regions: &[ItemSlotRegion],
    dataset: &ItemDataset,
    window_title: String,
    from_sample: bool,
) -> Result<RecognitionRunResult, OcrError> {
    let start = Instant::now();
    let session = OcrSession::new_zh()?;
    let (img_w, img_h) = image.dimensions();
    let mut slots = Vec::with_capacity(slot_regions.len());

    for (idx, region) in slot_regions.iter().enumerate() {
        let name_crop = crop_relative(image, region.name_box);

        let mut best_raw = String::new();
        let mut best_match = None;
        let mut best_score = 0.0f32;

        // 惰性三通道自适应：
        // 1) 白底黑字聚焦紧裁（自动滤除武器库棕底并兼容 1 行短名与 2 行长光明名）；
        // 2) 白底黑字 3 次平铺（专攻“冕卫”“水银”“拳套”“魔蕴”等 2 字短装备名）；
        // 3) 原始彩色裁剪放大至 88px 兜底。
        for pass in 0..3 {
            let text = match pass {
                0 => {
                    let img = prepare_ocr_focused_text(&name_crop, 26);
                    session.recognize(&img)?
                }
                1 => {
                    let img = prepare_ocr_tiled_line(&name_crop, 3);
                    let tiled_raw = session.recognize(&img)?;
                    collapse_tiled_ocr_text(&tiled_raw, 3)
                }
                _ => {
                    let img = prepare_ocr_normalized(&name_crop, 88);
                    session.recognize(&img)?
                }
            };

            let matched = match_item(&text, &dataset.items);
            let score = matched.as_ref().map(|m| m.confidence).unwrap_or(0.0);

            if score > best_score || (best_score == 0.0 && best_raw.is_empty() && !text.is_empty())
            {
                best_score = score;
                best_raw = text;
                best_match = matched;
            }

            if best_score >= 0.90 {
                debug!(
                    "装备槽位 {} 在第 {} 通道高置信命中 ({:.2})",
                    idx,
                    pass + 1,
                    best_score
                );
                break;
            }
        }

        debug!(
            "装备槽位 {} OCR='{}', 匹配={:?}",
            idx,
            best_raw,
            best_match.as_ref().map(|m| (&m.record.name, m.confidence))
        );

        let slot = if let Some(matched) = best_match {
            SlotRecognitionResult {
                slot_index: idx,
                raw_ocr: best_raw,
                detected_rarity: AugmentRarity::Unknown,
                matched_name: Some(matched.record.name.clone()),
                api_name: Some(matched.record.api_name.clone()),
                tier: matched.record.tier.clone(),
                rarity: AugmentRarity::Unknown,
                item_category: Some(matched.record.category),
                avg_place: Some(matched.record.avg_place),
                top4_rate: Some(matched.record.top4_rate),
                win_rate: Some(matched.record.win_rate),
                frequency: Some(matched.record.frequency),
                tags: Vec::new(),
                rounds: Vec::new(),
                description: matched.record.description.clone(),
                confidence: matched.confidence,
                name_box: region.name_box,
                badge_anchor: region.badge_anchor,
            }
        } else {
            SlotRecognitionResult {
                slot_index: idx,
                raw_ocr: best_raw,
                detected_rarity: AugmentRarity::Unknown,
                matched_name: None,
                api_name: None,
                tier: "?".to_string(),
                rarity: AugmentRarity::Unknown,
                item_category: None,
                avg_place: None,
                top4_rate: None,
                win_rate: None,
                frequency: None,
                tags: Vec::new(),
                rounds: Vec::new(),
                description: String::new(),
                confidence: 0.0,
                name_box: region.name_box,
                badge_anchor: region.badge_anchor,
            }
        };

        slots.push(slot);
    }

    let elapsed_ms = start.elapsed().as_millis() as u64;
    info!(
        "装备评级识别完成 ({}ms, {}槽): {:?}",
        elapsed_ms,
        slots.len(),
        slots
            .iter()
            .map(|s| format!(
                "{}({})",
                s.matched_name.as_deref().unwrap_or("?"),
                s.tier
            ))
            .collect::<Vec<_>>()
    );

    Ok(RecognitionRunResult {
        task_id: "item".to_string(),
        timestamp: Utc::now().to_rfc3339(),
        elapsed_ms,
        window_title,
        image_width: img_w,
        image_height: img_h,
        slots,
        from_sample,
        notice: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::default_armory_region;
    use image::Rgba;

    fn make_synthetic_armory(card_count: usize) -> RgbaImage {
        let (w, h) = (1920u32, 1080u32);
        let mut img = RgbaImage::from_pixel(w, h, Rgba([95, 130, 140, 255]));

        // 底部深色武器库底板 (y = 0.805..0.990, x = 0.17..0.83)
        for y in (h as f32 * 0.805) as u32..(h as f32 * 0.990) as u32 {
            for x in (w as f32 * 0.170) as u32..(w as f32 * 0.830) as u32 {
                img.put_pixel(x, y, Rgba([16, 22, 24, 255]));
            }
        }

        let region = default_armory_region();
        let slots = fallback_symmetric_slots(&region, card_count);
        for slot in slots {
            let x1 = (slot.card_box.x1 * w as f32) as u32;
            let x2 = (slot.card_box.x2 * w as f32) as u32;
            let y1 = (slot.card_box.y1 * h as f32) as u32;
            let y2 = (slot.card_box.y2 * h as f32) as u32;
            for y in y1..y2 {
                for x in x1..x2 {
                    img.put_pixel(x, y, Rgba([72, 60, 36, 255]));
                }
            }
        }
        img
    }

    #[test]
    fn detects_3_4_and_5_armory_cards_dynamically() {
        let region = default_armory_region();
        for count in [3usize, 4, 5] {
            let img = make_synthetic_armory(count);
            let detected = detect_armory_slots(&img, &region);
            assert_eq!(detected.len(), count, "expected {count} cards");
            for (idx, slot) in detected.iter().enumerate() {
                assert_eq!(slot.index, idx);
                assert!(slot.name_box.width() > 0.08);
            }
        }
    }

    #[test]
    fn rejects_non_armory_board_image() {
        let region = default_armory_region();
        let plain = RgbaImage::from_pixel(1920, 1080, Rgba([88, 120, 132, 255]));
        assert!(detect_armory_slots(&plain, &region).is_empty());
    }

    #[test]
    fn windows_ocr_armory_sample_if_present() {
        let Ok(path) = std::env::var("HEXLENS_ITEM_SAMPLE_IMAGE") else {
            return;
        };
        let orig = image::open(&path).expect("open item sample").to_rgba8();
        let dataset = crate::data::seed::load_seed_items_dataset();
        let region = default_armory_region();

        for (label, dims) in [
            ("4K 原图", None),
            ("2K 缩放", Some((2560u32, 1440u32))),
            ("1080p 缩放", Some((1920u32, 1080u32))),
        ] {
            let img = match dims {
                Some((w, h)) => {
                    image::imageops::resize(&orig, w, h, image::imageops::FilterType::Lanczos3)
                }
                None => orig.clone(),
            };
            let detected = detect_armory_slots(&img, &region);
            assert_eq!(detected.len(), 4, "{label}: 应探测到 4 张武器库卡片");
            let res = run_on_slots(&img, &detected, &dataset, label.into(), true)
                .expect("item ocr run");
            println!(
                "=== {} ({}x{}, {} ms) ===",
                label, res.image_width, res.image_height, res.elapsed_ms
            );
            for slot in &res.slots {
                println!(
                    "  Slot {}: raw='{}' matched={:?} tier={} avg={:?} conf={:.2}",
                    slot.slot_index,
                    slot.raw_ocr,
                    slot.matched_name,
                    slot.tier,
                    slot.avg_place,
                    slot.confidence
                );
            }
            let names: Vec<&str> = res
                .slots
                .iter()
                .filter_map(|s| s.matched_name.as_deref())
                .collect();
            assert_eq!(
                names,
                vec!["卢登的激荡", "虚空护手", "黄昏圣盾", "探索者的护臂"],
                "{label}: 4 件神器应全部精确命中"
            );
        }
    }
}
