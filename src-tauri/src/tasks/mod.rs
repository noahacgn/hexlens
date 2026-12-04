pub mod augment_task;

use image::RgbaImage;

use crate::models::{AppConfig, AugmentDataset, RecognitionRunResult};
use crate::ocr::OcrError;

/// 可扩展视觉识别任务接口：首版实现强化符文，后续装备评级可直接新增 Task 实现接入
pub trait RecognitionTask: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn execute_on_image(
        &self,
        image: &RgbaImage,
        config: &AppConfig,
        dataset: &AugmentDataset,
        window_title: String,
        from_sample: bool,
    ) -> Result<RecognitionRunResult, OcrError>;
}
