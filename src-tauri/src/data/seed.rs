use crate::models::AugmentDataset;

const SEED_JSON: &str = include_str!("../../assets/seed_augments.json");

pub fn load_seed_dataset() -> AugmentDataset {
    serde_json::from_str(SEED_JSON).expect("内置 S19 种子数据 JSON 必须有效")
}
