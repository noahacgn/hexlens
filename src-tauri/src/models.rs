use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct RelativeBox {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl RelativeBox {
    pub fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        let (min_x, max_x) = if x1 <= x2 { (x1, x2) } else { (x2, x1) };
        let (min_y, max_y) = if y1 <= y2 { (y1, y2) } else { (y2, y1) };
        Self {
            x1: min_x.clamp(0.0, 1.0),
            y1: min_y.clamp(0.0, 1.0),
            x2: max_x.clamp(0.0, 1.0),
            y2: max_y.clamp(0.0, 1.0),
        }
    }

    pub fn normalized(&self) -> Self {
        Self::new(self.x1, self.y1, self.x2, self.y2)
    }

    pub fn width(&self) -> f32 {
        (self.x2 - self.x1).max(0.0)
    }

    pub fn height(&self) -> f32 {
        (self.y2 - self.y1).max(0.0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AugmentSlotRegion {
    pub index: usize,
    pub name_box: RelativeBox,
    pub icon_box: RelativeBox,
    pub badge_anchor: [f32; 2],
}

pub fn default_augment_regions() -> Vec<AugmentSlotRegion> {
    // 基于云顶之弈 S19 国服独立客户端 16:9 实机标定（中心对称 x = 0.276 / 0.500 / 0.724）
    vec![
        AugmentSlotRegion {
            index: 0,
            name_box: RelativeBox::new(0.210, 0.486, 0.342, 0.525),
            icon_box: RelativeBox::new(0.240, 0.335, 0.312, 0.450),
            badge_anchor: [0.276, 0.256],
        },
        AugmentSlotRegion {
            index: 1,
            name_box: RelativeBox::new(0.434, 0.486, 0.566, 0.525),
            icon_box: RelativeBox::new(0.464, 0.335, 0.536, 0.450),
            badge_anchor: [0.500, 0.256],
        },
        AugmentSlotRegion {
            index: 2,
            name_box: RelativeBox::new(0.658, 0.486, 0.790, 0.525),
            icon_box: RelativeBox::new(0.688, 0.335, 0.760, 0.450),
            badge_anchor: [0.724, 0.256],
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ArmoryRegion {
    /// 武器库整个卡片区的水平与垂直范围（覆盖 3 / 4 / 5 张并排卡片）
    pub panel_box: RelativeBox,
    /// 卡片内装备名称文字带的垂直与水平范围（支持双行长装备名）
    pub name_band: RelativeBox,
    /// 悬浮评级徽章锚定 Y 坐标（相对屏幕高度）
    pub badge_y: f32,
}

pub fn default_armory_region() -> ArmoryRegion {
    // 基于云顶之弈 S19 国服独立客户端 16:9 实机标定（4 槽中心 0.3117 / 0.4372 / 0.5628 / 0.6883，
    // 卡宽 0.1156、间距 0.1255，面板范围同时覆盖 3 / 4 / 5 选 1 布局）
    ArmoryRegion {
        panel_box: RelativeBox::new(0.180, 0.830, 0.820, 0.978),
        name_band: RelativeBox::new(0.180, 0.896, 0.820, 0.960),
        badge_y: 0.796,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub hotkey: String,
    pub overlay_duration_secs: u64,
    pub show_annotation: bool,
    pub show_debug_boxes: bool,
    pub auto_sync_on_startup: bool,
    pub minimize_to_tray: bool,
    pub proxy_url: String,
    pub mirror_base_url: String,
    pub process_names: Vec<String>,
    pub window_titles: Vec<String>,
    pub augment_regions: Vec<AugmentSlotRegion>,
    pub armory_region: ArmoryRegion,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            hotkey: crate::hotkey::DEFAULT_HOTKEY.to_string(),
            overlay_duration_secs: 12,
            show_annotation: true,
            show_debug_boxes: false,
            auto_sync_on_startup: true,
            minimize_to_tray: true,
            proxy_url: String::new(),
            mirror_base_url: String::new(),
            process_names: vec![
                "TFTTencentClient-Win64-Shipping.exe".to_string(),
                "TFTTencentClient.exe".to_string(),
                "TFTClient-Win64-Shipping.exe".to_string(),
                "League of Legends.exe".to_string(),
            ],
            window_titles: vec![
                "云顶之弈".to_string(),
                "TFTTencentClient".to_string(),
                "Teamfight Tactics".to_string(),
                "League of Legends (TM) Client".to_string(),
            ],
            augment_regions: default_augment_regions(),
            armory_region: default_armory_region(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum AugmentRarity {
    Silver,
    Gold,
    Prismatic,
    Unknown,
}

impl Default for AugmentRarity {
    fn default() -> Self {
        Self::Unknown
    }
}

impl AugmentRarity {
    pub fn from_str_loose(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "silver" | "1" | "白银" => Self::Silver,
            "gold" | "2" | "黄金" => Self::Gold,
            "prismatic" | "3" | "棱彩" => Self::Prismatic,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AugmentRecord {
    pub api_name: String,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub tier: String,
    #[serde(default)]
    pub rarity: AugmentRarity,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub rounds: Vec<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AugmentDataset {
    pub source: String,
    pub tft_set: String,
    #[serde(default)]
    pub patch_version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub updated_ms: i64,
    pub synced_at: String,
    pub augments: Vec<AugmentRecord>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum ItemCategory {
    Artifact,
    Radiant,
    Craftable,
    Emblem,
    Support,
    Component,
    Other,
}

impl Default for ItemCategory {
    fn default() -> Self {
        Self::Other
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemRecord {
    pub api_name: String,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub tier: String,
    #[serde(default)]
    pub tier_score: f32,
    #[serde(default)]
    pub category: ItemCategory,
    pub avg_place: f32,
    pub top4_rate: f32,
    pub win_rate: f32,
    pub frequency: f32,
    pub sample_count: u64,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemDataset {
    pub source: String,
    pub tft_set: String,
    #[serde(default)]
    pub patch_version: String,
    #[serde(default)]
    pub rank_filter: String,
    #[serde(default)]
    pub updated_ms: i64,
    pub synced_at: String,
    #[serde(default)]
    pub games_count: u64,
    pub items: Vec<ItemRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetSummary {
    pub source: String,
    pub tft_set: String,
    pub patch_version: String,
    pub author: String,
    pub updated_ms: i64,
    pub synced_at: String,
    pub total_count: usize,
    pub tier_counts: TierCounts,
    pub is_seed_fallback: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetsSummary {
    pub augments: DatasetSummary,
    pub items: DatasetSummary,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TierCounts {
    pub s: usize,
    pub a: usize,
    pub b: usize,
    pub c: usize,
    pub d: usize,
}

impl AugmentDataset {
    pub fn summary(&self, is_seed_fallback: bool) -> DatasetSummary {
        let mut counts = TierCounts::default();
        for aug in &self.augments {
            match aug.tier.as_str() {
                "S" => counts.s += 1,
                "A" => counts.a += 1,
                "B" => counts.b += 1,
                "C" => counts.c += 1,
                "D" => counts.d += 1,
                _ => {}
            }
        }
        DatasetSummary {
            source: self.source.clone(),
            tft_set: self.tft_set.clone(),
            patch_version: self.patch_version.clone(),
            author: self.author.clone(),
            updated_ms: self.updated_ms,
            synced_at: self.synced_at.clone(),
            total_count: self.augments.len(),
            tier_counts: counts,
            is_seed_fallback,
        }
    }
}

impl ItemDataset {
    pub fn summary(&self, is_seed_fallback: bool) -> DatasetSummary {
        let mut counts = TierCounts::default();
        for item in &self.items {
            match item.tier.as_str() {
                "S" => counts.s += 1,
                "A" => counts.a += 1,
                "B" => counts.b += 1,
                "C" => counts.c += 1,
                "D" => counts.d += 1,
                _ => {}
            }
        }
        DatasetSummary {
            source: self.source.clone(),
            tft_set: self.tft_set.clone(),
            patch_version: self.patch_version.clone(),
            author: self.rank_filter.clone(),
            updated_ms: self.updated_ms,
            synced_at: self.synced_at.clone(),
            total_count: self.items.len(),
            tier_counts: counts,
            is_seed_fallback,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DatasetBundle {
    pub augments: AugmentDataset,
    pub items: ItemDataset,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WindowRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlotRecognitionResult {
    pub slot_index: usize,
    pub raw_ocr: String,
    pub detected_rarity: AugmentRarity,
    pub matched_name: Option<String>,
    pub api_name: Option<String>,
    pub tier: String,
    pub rarity: AugmentRarity,
    #[serde(default)]
    pub item_category: Option<ItemCategory>,
    #[serde(default)]
    pub avg_place: Option<f32>,
    #[serde(default)]
    pub top4_rate: Option<f32>,
    #[serde(default)]
    pub win_rate: Option<f32>,
    #[serde(default)]
    pub frequency: Option<f32>,
    pub tags: Vec<String>,
    pub rounds: Vec<String>,
    pub description: String,
    pub confidence: f32,
    pub name_box: RelativeBox,
    pub badge_anchor: [f32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecognitionRunResult {
    pub task_id: String,
    pub timestamp: String,
    pub elapsed_ms: u64,
    pub window_title: String,
    pub image_width: u32,
    pub image_height: u32,
    pub slots: Vec<SlotRecognitionResult>,
    pub from_sample: bool,
    #[serde(default)]
    pub notice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayPayload {
    pub visible: bool,
    pub run_id: u64,
    pub task_id: String,
    pub show_annotation: bool,
    pub show_debug_boxes: bool,
    pub duration_secs: u64,
    pub slots: Vec<SlotRecognitionResult>,
    #[serde(default)]
    pub notice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalibrationSnapshot {
    pub data_url: String,
    pub width: u32,
    pub height: u32,
    pub source_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemStatus {
    pub ocr_available: bool,
    pub ocr_language: String,
    pub available_ocr_languages: Vec<String>,
    pub game_window_found: bool,
    pub game_window_title: Option<String>,
    pub game_window_rect: Option<WindowRect>,
    pub storage_mode: String,
    pub storage_dir: String,
    pub hotkey: String,
    pub hotkey_active: bool,
    pub hotkey_error: Option<String>,
    pub is_elevated: bool,
}
