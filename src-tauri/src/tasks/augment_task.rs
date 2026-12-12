use std::time::Instant;

use chrono::Utc;
use image::RgbaImage;
use tracing::{debug, info};

use crate::capture::preprocess::{
    collapse_tiled_ocr_text, crop_relative, derive_description_box, detect_augment_rarity,
    prepare_ocr_anchored_line, prepare_ocr_description, prepare_ocr_normalized,
    prepare_ocr_tiled_line, strip_anchored_ocr_text, ANCHOR_CHAR,
};
use crate::models::{
    AppConfig, AugmentDataset, AugmentRarity, AugmentSlotRegion, DatasetBundle,
    RecognitionRunResult, SlotRecognitionResult,
};
use crate::ocr::matcher::{match_augment, match_augment_by_description};
use crate::ocr::{OcrError, OcrSession};
use crate::tasks::RecognitionTask;

pub struct AugmentRecognitionTask;

impl RecognitionTask for AugmentRecognitionTask {
    fn id(&self) -> &'static str {
        "augment"
    }

    fn display_name(&self) -> &'static str {
        "强化符文评级"
    }

    fn execute_on_image(
        &self,
        image: &RgbaImage,
        config: &AppConfig,
        datasets: &DatasetBundle,
        window_title: String,
        from_sample: bool,
    ) -> Result<RecognitionRunResult, OcrError> {
        run_with_regions(
            image,
            &config.augment_regions,
            &datasets.augments,
            window_title,
            from_sample,
        )
    }
}

pub fn run_with_regions(
    image: &RgbaImage,
    regions: &[AugmentSlotRegion],
    dataset: &AugmentDataset,
    window_title: String,
    from_sample: bool,
) -> Result<RecognitionRunResult, OcrError> {
    let start = Instant::now();
    let session = OcrSession::new_zh()?;
    let (img_w, img_h) = image.dimensions();
    let mut slots = Vec::with_capacity(regions.len());

    for (idx, region) in regions.iter().enumerate() {
        let icon_crop = crop_relative(image, region.icon_box);
        let detected_rarity = detect_augment_rarity(&icon_crop);

        let name_crop = crop_relative(image, region.name_box);

        // 惰性多通道自适应：
        // 1) 1080p 黄金字号归一化（h=38, CatmullRom）；
        // 2) 白底黑字平铺成完整文本行（专攻“盲盒”等 2 字短标题与罗马数字后缀）；
        // 3) 字符切分 + 几何锚点“页”插值（专攻“一二二三”“一，二，五！”等纯横画/极简笔画标题）；
        // 4) 2K 原始字号尺度（h=56）兜底；
        // 5) 若标题全通道置信度仍低于 0.72，惰性裁剪卡片正文描述区进行描述匹配兜底。
        let mut best_raw = String::new();
        let mut best_match = None;
        let mut best_score = 0.0f32;

        for pass in 0..4 {
            let text = match pass {
                0 => {
                    let img = prepare_ocr_normalized(&name_crop, 38);
                    session.recognize(&img)?
                }
                1 => {
                    let img = prepare_ocr_tiled_line(&name_crop, 3);
                    let tiled_raw = session.recognize(&img)?;
                    collapse_tiled_ocr_text(&tiled_raw, 3)
                }
                2 => {
                    let img = prepare_ocr_anchored_line(&name_crop);
                    let anchored_raw = session.recognize(&img)?;
                    strip_anchored_ocr_text(&anchored_raw, ANCHOR_CHAR)
                }
                _ => {
                    let img = prepare_ocr_normalized(&name_crop, 56);
                    session.recognize(&img)?
                }
            };

            let matched = match_augment(&text, detected_rarity, &dataset.augments);
            let score = matched.as_ref().map(|m| m.confidence).unwrap_or(0.0);

            if score > best_score || (best_score == 0.0 && best_raw.is_empty() && !text.is_empty())
            {
                best_score = score;
                best_raw = text;
                best_match = matched;
            }

            if best_score >= 0.90 {
                debug!(
                    "槽位 {} 在第 {} 通道高置信命中 ({:.2})",
                    idx,
                    pass + 1,
                    best_score
                );
                break;
            }
        }

        if best_score < 0.72 {
            let desc_box = derive_description_box(region.name_box);
            let desc_crop = crop_relative(image, desc_box);
            let desc_img = prepare_ocr_description(&desc_crop);
            let desc_text = session.recognize(&desc_img)?;
            if let Some(desc_match) =
                match_augment_by_description(&desc_text, detected_rarity, &dataset.augments)
            {
                if desc_match.confidence > best_score {
                    debug!(
                        "槽位 {} 触发描述区兜底命中: '{}' ({:.2})",
                        idx, desc_match.record.name, desc_match.confidence
                    );
                    if best_raw.is_empty() && !desc_text.is_empty() {
                        best_raw = format!("描述:{desc_text}");
                    }
                    best_match = Some(desc_match);
                }
            }
        }

        debug!(
            "槽位 {} OCR='{}', 识别阶位={:?}, 匹配={:?}",
            idx,
            best_raw,
            detected_rarity,
            best_match.as_ref().map(|m| (&m.record.name, m.confidence))
        );

        let slot = if let Some(matched) = best_match {
            SlotRecognitionResult {
                slot_index: idx,
                raw_ocr: best_raw,
                detected_rarity,
                matched_name: Some(matched.record.name.clone()),
                api_name: Some(matched.record.api_name.clone()),
                tier: matched.record.tier.clone(),
                rarity: if matched.record.rarity != AugmentRarity::Unknown {
                    matched.record.rarity
                } else {
                    detected_rarity
                },
                item_category: None,
                avg_place: None,
                top4_rate: None,
                win_rate: None,
                frequency: None,
                tags: matched.record.tags.clone(),
                rounds: matched.record.rounds.clone(),
                description: matched.record.description.clone(),
                confidence: matched.confidence,
                name_box: region.name_box,
                badge_anchor: region.badge_anchor,
            }
        } else {
            SlotRecognitionResult {
                slot_index: idx,
                raw_ocr: best_raw,
                detected_rarity,
                matched_name: None,
                api_name: None,
                tier: "?".to_string(),
                rarity: detected_rarity,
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
        "强化符文识别完成 ({}ms): {:?}",
        elapsed_ms,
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
        task_id: "augment".to_string(),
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
    use crate::models::default_augment_regions;
    use crate::ocr::check_ocr_status;

    #[test]
    fn windows_ocr_smoke_on_sample_if_present() {
        let status = check_ocr_status();
        println!(
            "OCR status: available={}, lang={}, all={:?}",
            status.available, status.language_tag, status.available_languages
        );
        let sample_path = std::env::var("HEXLENS_SAMPLE_IMAGE").ok();
        let Some(path) = sample_path else {
            return;
        };
        let orig = image::open(&path).expect("open sample").to_rgba8();
        let dataset = crate::data::seed::load_seed_dataset();
        let regions = default_augment_regions();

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
            let res = run_with_regions(&img, &regions, &dataset, label.into(), true)
                .expect("ocr run");
            println!("=== {} ({}x{}, {} ms) ===", label, res.image_width, res.image_height, res.elapsed_ms);
            for slot in &res.slots {
                println!(
                    "  Slot {}: raw='{}' rarity={:?} matched={:?} tier={} conf={:.2}",
                    slot.slot_index,
                    slot.raw_ocr,
                    slot.detected_rarity,
                    slot.matched_name,
                    slot.tier,
                    slot.confidence
                );
            }
        }
    }

    #[test]
    fn windows_ocr_anchored_pass_recognizes_horizontal_only_title() {
        if !check_ocr_status().available {
            return;
        }
        // 在暗底上纯几何绘制“一二二三”四个纯横画汉字，验证锚点插值通道不依赖外部图片即可稳定识别
        let mut crop = image::RgbaImage::from_pixel(260, 60, image::Rgba([8, 6, 20, 255]));
        let fg = image::Rgba([238, 232, 206, 255]);
        let mut draw_bar = |x0: u32, x1: u32, y0: u32, y1: u32| {
            for y in y0..y1 {
                for x in x0..x1 {
                    crop.put_pixel(x, y, fg);
                }
            }
        };
        // 一
        draw_bar(42, 74, 28, 33);
        // 二
        draw_bar(82, 110, 19, 24);
        draw_bar(78, 114, 38, 43);
        // 二
        draw_bar(122, 150, 19, 24);
        draw_bar(118, 154, 38, 43);
        // 三
        draw_bar(160, 190, 17, 22);
        draw_bar(163, 187, 28, 33);
        draw_bar(158, 192, 39, 44);

        let session = OcrSession::new_zh().expect("init zh ocr");
        let anchored_img = prepare_ocr_anchored_line(&crop);
        let anchored_raw = session.recognize(&anchored_img).expect("ocr anchored");
        let stripped = strip_anchored_ocr_text(&anchored_raw, ANCHOR_CHAR);
        assert_eq!(stripped, "一二二三", "raw={anchored_raw}");
    }
}
