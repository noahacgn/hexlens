pub mod augment_task;
pub mod item_task;

use std::time::Instant;

use chrono::Utc;
use image::RgbaImage;
use tracing::info;

use crate::models::{AppConfig, DatasetBundle, RecognitionRunResult, SlotRecognitionResult};
use crate::ocr::OcrError;
use crate::tasks::augment_task::AugmentRecognitionTask;
use crate::tasks::item_task::{detect_armory_slots, run_on_slots};

/// 可扩展视觉识别任务接口：统一承接强化符文与装备武器库评级任务
pub trait RecognitionTask: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn execute_on_image(
        &self,
        image: &RgbaImage,
        config: &AppConfig,
        datasets: &DatasetBundle,
        window_title: String,
        from_sample: bool,
    ) -> Result<RecognitionRunResult, OcrError>;
}

fn has_confident_matches(slots: &[SlotRecognitionResult]) -> bool {
    let strong = slots
        .iter()
        .filter(|s| s.matched_name.is_some() && s.confidence >= 0.68)
        .count();
    let medium = slots
        .iter()
        .filter(|s| s.matched_name.is_some() && s.confidence >= 0.56)
        .count();
    strong >= 1 || medium >= 2
}

/// 智能自动识别：单次快捷键自动区分底部装备武器库（3/4/5选1）与强化符文选择界面（3选1）。
/// 若当前画面既非武器库也非强化符文，则返回空结果与轻量提示，避免弹出无意义的“未匹配”徽章；
/// 当开启“调试识别框”时保留尝试过的调试框以便排查坐标。
pub fn recognize_auto(
    image: &RgbaImage,
    config: &AppConfig,
    datasets: &DatasetBundle,
    window_title: String,
    from_sample: bool,
) -> Result<RecognitionRunResult, OcrError> {
    let start = Instant::now();

    // 1. 先做极低开销（<1ms）的底部武器库卡槽视觉探测
    let armory_slots = detect_armory_slots(image, &config.armory_region);
    let mut attempted_armory: Option<RecognitionRunResult> = None;

    if !armory_slots.is_empty() {
        let item_res = run_on_slots(
            image,
            &armory_slots,
            &datasets.items,
            window_title.clone(),
            from_sample,
        )?;
        if has_confident_matches(&item_res.slots) {
            return Ok(item_res);
        }
        attempted_armory = Some(item_res);
    }

    // 2. 尝试强化符文识别
    let aug_task = AugmentRecognitionTask;
    let aug_res =
        aug_task.execute_on_image(image, config, datasets, window_title.clone(), from_sample)?;
    if has_confident_matches(&aug_res.slots) {
        return Ok(aug_res);
    }

    // 3. 均未命中有效选择界面
    let elapsed_ms = start.elapsed().as_millis() as u64;
    let (img_w, img_h) = image.dimensions();
    info!("自动识别未检测到强化符文或装备武器库 ({}ms)", elapsed_ms);

    let debug_slots = if config.show_debug_boxes {
        attempted_armory.map(|r| r.slots).unwrap_or(aug_res.slots)
    } else {
        Vec::new()
    };

    Ok(RecognitionRunResult {
        task_id: "none".to_string(),
        timestamp: Utc::now().to_rfc3339(),
        elapsed_ms,
        window_title,
        image_width: img_w,
        image_height: img_h,
        slots: debug_slots,
        from_sample,
        notice: Some("未检测到强化符文或装备武器库".to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::seed::{load_seed_dataset, load_seed_items_dataset};
    use crate::ocr::check_ocr_status;
    use image::Rgba;

    #[test]
    fn recognize_auto_handles_empty_board_with_and_without_debug_boxes() {
        if !check_ocr_status().available {
            return;
        }
        let plain = RgbaImage::from_pixel(1280, 720, Rgba([60, 82, 95, 255]));
        let datasets = DatasetBundle {
            augments: load_seed_dataset(),
            items: load_seed_items_dataset(),
        };

        let mut cfg = AppConfig::default();
        cfg.show_debug_boxes = false;
        let res = recognize_auto(&plain, &cfg, &datasets, "普通棋盘".into(), true)
            .expect("auto recognize empty");
        assert_eq!(res.task_id, "none");
        assert!(res.slots.is_empty());
        assert!(res.notice.is_some());

        cfg.show_debug_boxes = true;
        let res_dbg = recognize_auto(&plain, &cfg, &datasets, "普通棋盘".into(), true)
            .expect("auto recognize empty debug");
        assert_eq!(res_dbg.task_id, "none");
        assert_eq!(res_dbg.slots.len(), 3);
        assert!(res_dbg.notice.is_some());
    }

    #[test]
    fn recognize_auto_routes_real_samples_correctly_if_present() {
        if !check_ocr_status().available {
            return;
        }
        let datasets = DatasetBundle {
            augments: load_seed_dataset(),
            items: load_seed_items_dataset(),
        };
        let cfg = AppConfig::default();

        if let Ok(item_path) = std::env::var("HEXLENS_ITEM_SAMPLE_IMAGE") {
            let img = image::open(&item_path).expect("open item sample").to_rgba8();
            let res = recognize_auto(&img, &cfg, &datasets, "武器库实机".into(), true)
                .expect("auto item");
            assert_eq!(res.task_id, "item");
            assert_eq!(res.slots.len(), 4);
            assert!(res.notice.is_none());
            let names: Vec<&str> = res
                .slots
                .iter()
                .filter_map(|s| s.matched_name.as_deref())
                .collect();
            assert_eq!(names, vec!["卢登的激荡", "虚空护手", "黄昏圣盾", "探索者的护臂"]);
        }

        if let Ok(aug_path) = std::env::var("HEXLENS_SAMPLE_IMAGE") {
            let img = image::open(&aug_path).expect("open aug sample").to_rgba8();
            let res = recognize_auto(&img, &cfg, &datasets, "符文实机".into(), true)
                .expect("auto augment");
            assert_eq!(res.task_id, "augment");
            assert_eq!(res.slots.len(), 3);
            assert!(res.notice.is_none());
            assert!(res.slots.iter().filter(|s| s.matched_name.is_some()).count() >= 2);
        }
    }
}
