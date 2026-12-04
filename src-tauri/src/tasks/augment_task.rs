use std::time::Instant;

use chrono::Utc;
use image::RgbaImage;
use tracing::{debug, info};

use crate::capture::preprocess::{
    crop_relative, detect_augment_rarity, prepare_ocr_high_contrast, prepare_ocr_padded,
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
        // 首选高对比度白底黑字增强，若置信度不足则回退原色放大图再试一次
        let enhanced = prepare_ocr_high_contrast(&name_crop);
        let text_a = session.recognize(&enhanced)?;
        let match_a = match_augment(&text_a, detected_rarity, &dataset.augments);

        let (raw_ocr, best_match) = match match_a {
            Some(ref m) if m.confidence >= 0.88 => (text_a, match_a),
            _ => {
                let padded = prepare_ocr_padded(&name_crop);
                let text_b = session.recognize(&padded)?;
                let match_b = match_augment(&text_b, detected_rarity, &dataset.augments);

                let score_a = match_a.as_ref().map(|m| m.confidence).unwrap_or(0.0);
                let score_b = match_b.as_ref().map(|m| m.confidence).unwrap_or(0.0);

                if score_b > score_a || (score_a == 0.0 && text_a.is_empty() && !text_b.is_empty()) {
                    (text_b, match_b)
                } else {
                    (text_a, match_a)
                }
            }
        };

        debug!(
            "槽位 {} OCR='{}', 识别阶位={:?}, 匹配={:?}",
            idx,
            raw_ocr,
            detected_rarity,
            best_match.as_ref().map(|m| (&m.record.name, m.confidence))
        );

        let slot = if let Some(matched) = best_match {
            SlotRecognitionResult {
                slot_index: idx,
                raw_ocr,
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
                raw_ocr,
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
        let img = image::open(&path).expect("open sample").to_rgba8();
        let dataset = crate::data::seed::load_seed_dataset();
        let regions = default_augment_regions();
        let res = run_with_regions(&img, &regions, &dataset, "Sample".into(), true)
            .expect("ocr run");
        println!("Elapsed: {} ms", res.elapsed_ms);
        for slot in &res.slots {
            println!(
                "Slot {}: raw='{}' rarity={:?} matched={:?} tier={} conf={:.2}",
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
