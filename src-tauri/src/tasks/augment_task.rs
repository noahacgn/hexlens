use std::time::Instant;

use chrono::Utc;
use image::RgbaImage;
use tracing::{debug, info};

use crate::capture::preprocess::{
    collapse_tiled_ocr_text, crop_relative, detect_augment_rarity, prepare_ocr_normalized,
    prepare_ocr_tiled_line,
};
use crate::models::{
    AppConfig, AugmentDataset, AugmentRarity, AugmentSlotRegion, RecognitionRunResult,
    SlotRecognitionResult,
};
use crate::ocr::matcher::match_augment;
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
        dataset: &AugmentDataset,
        window_title: String,
        from_sample: bool,
    ) -> Result<RecognitionRunResult, OcrError> {
        run_with_regions(
            image,
            &config.augment_regions,
            dataset,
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
        // 2) 白底黑字平铺成完整文本行（专攻“盲盒”等 2 字短标题）；
        // 3) 2K 原始字号尺度（h=56）兜底。
        let mut best_raw = String::new();
        let mut best_match = None;
        let mut best_score = 0.0f32;

        for pass in 0..3 {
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
}
