use crate::models::{AugmentDataset, ItemDataset};

const SEED_AUGMENTS_JSON: &str = include_str!("../../assets/seed_augments.json");
const SEED_ITEMS_JSON: &str = include_str!("../../assets/seed_items.json");

pub fn load_seed_dataset() -> AugmentDataset {
    serde_json::from_str(SEED_AUGMENTS_JSON).expect("内置 S19 符文种子数据 JSON 必须有效")
}

pub fn load_seed_items_dataset() -> ItemDataset {
    serde_json::from_str(SEED_ITEMS_JSON).expect("内置 S19 装备种子数据 JSON 必须有效")
}
