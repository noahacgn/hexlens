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

export interface ArmoryRegion {
  panel_box: RelativeBox;
  name_band: RelativeBox;
  badge_y: number;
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
  armory_region: ArmoryRegion;
}

export type AugmentRarity = "Silver" | "Gold" | "Prismatic" | "Unknown";

export type ItemCategory =
  | "Artifact"
  | "Radiant"
  | "Craftable"
  | "Emblem"
  | "Support"
  | "Component"
  | "Other";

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

export interface ItemRecord {
  api_name: string;
  name: string;
  aliases: string[];
  tier: string;
  tier_score: number;
  category: ItemCategory;
  avg_place: number;
  top4_rate: number;
  win_rate: number;
  frequency: number;
  sample_count: number;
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

export interface DatasetsSummary {
  augments: DatasetSummary;
  items: DatasetSummary;
}

export interface SyncDatasetsResult {
  summary: DatasetsSummary;
  warning: string | null;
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
  item_category?: ItemCategory | null;
  avg_place?: number | null;
  top4_rate?: number | null;
  win_rate?: number | null;
  frequency?: number | null;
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
  notice?: string | null;
}

export interface OverlayPayload {
  visible: boolean;
  run_id: number;
  task_id: string;
  show_annotation: boolean;
  show_debug_boxes: boolean;
  duration_secs: number;
  slots: SlotRecognitionResult[];
  notice?: string | null;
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

export const ITEM_CATEGORY_LABELS: Record<ItemCategory, string> = {
  Artifact: "神器",
  Radiant: "光明",
  Craftable: "成装",
  Emblem: "纹章",
  Support: "辅助",
  Component: "散件",
  Other: "特殊",
};

export function formatTagLabel(tag: string): string {
  return TAG_LABELS[tag.toLowerCase()] ?? tag;
}

export function formatAvgPlace(avg: number | null | undefined): string {
  if (avg == null || Number.isNaN(avg)) return "--";
  return avg.toFixed(2);
}

export function formatPercent(rate: number | null | undefined, digits = 0): string {
  if (rate == null || Number.isNaN(rate)) return "--";
  return `${(rate * 100).toFixed(digits)}%`;
}
