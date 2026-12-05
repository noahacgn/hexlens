export interface RelativeBox {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

export interface AugmentSlotRegion {
  index: number;
  name_box: RelativeBox;
  icon_box: RelativeBox;
  badge_anchor: [number, number];
}

export interface AppConfig {
  hotkey: string;
  overlay_duration_secs: number;
  show_annotation: boolean;
  show_debug_boxes: boolean;
  auto_sync_on_startup: boolean;
  minimize_to_tray: boolean;
  proxy_url: string;
  mirror_base_url: string;
  process_names: string[];
  window_titles: string[];
  augment_regions: AugmentSlotRegion[];
}

export type AugmentRarity = "Silver" | "Gold" | "Prismatic" | "Unknown";

export interface AugmentRecord {
  api_name: string;
  name: string;
  aliases: string[];
  tier: string;
  rarity: AugmentRarity;
  tags: string[];
  rounds: string[];
  description: string;
  icon_url: string;
}

export interface TierCounts {
  s: number;
  a: number;
  b: number;
  c: number;
  d: number;
}

export interface DatasetSummary {
  source: string;
  tft_set: string;
  patch_version: string;
  author: string;
  updated_ms: number;
  synced_at: string;
  total_count: number;
  tier_counts: TierCounts;
  is_seed_fallback: boolean;
}

export interface WindowRect {
  x: number;
  y: number;
  width: number;
  height: number;
  dpi: number;
}

export interface SlotRecognitionResult {
  slot_index: number;
  raw_ocr: string;
  detected_rarity: AugmentRarity;
  matched_name: string | null;
  api_name: string | null;
  tier: string;
  rarity: AugmentRarity;
  tags: string[];
  rounds: string[];
  description: string;
  confidence: number;
  name_box: RelativeBox;
  badge_anchor: [number, number];
}

export interface RecognitionRunResult {
  task_id: string;
  timestamp: string;
  elapsed_ms: number;
  window_title: string;
  image_width: number;
  image_height: number;
  slots: SlotRecognitionResult[];
  from_sample: boolean;
}

export interface OverlayPayload {
  visible: boolean;
  run_id: number;
  show_annotation: boolean;
  show_debug_boxes: boolean;
  duration_secs: number;
  slots: SlotRecognitionResult[];
}

export interface CalibrationSnapshot {
  data_url: string;
  width: number;
  height: number;
  source_label: string;
}

export interface SystemStatus {
  ocr_available: boolean;
  ocr_language: string;
  available_ocr_languages: string[];
  game_window_found: boolean;
  game_window_title: string | null;
  game_window_rect: WindowRect | null;
  storage_mode: string;
  storage_dir: string;
  hotkey: string;
  hotkey_active: boolean;
  hotkey_error: string | null;
  is_elevated: boolean;
}

export const TAG_LABELS: Record<string, string> = {
  econ: "经济",
  combat: "战力",
  items: "装备",
  trait: "羁绊",
  scaling: "成长",
  misc: "功能",
};

export const RARITY_LABELS: Record<AugmentRarity, string> = {
  Silver: "白银",
  Gold: "黄金",
  Prismatic: "棱彩",
  Unknown: "未知",
};

export function formatTagLabel(tag: string): string {
  return TAG_LABELS[tag.toLowerCase()] ?? tag;
}
