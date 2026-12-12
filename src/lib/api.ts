import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppConfig,
  ArmoryRegion,
  AugmentRecord,
  AugmentSlotRegion,
  CalibrationSnapshot,
  DatasetsSummary,
  ItemRecord,
  OverlayPayload,
  RecognitionRunResult,
  SyncDatasetsResult,
  SystemStatus,
} from "../types/hexlens";

export interface RecognizeImageOptions {
  mode?: "auto" | "augment" | "item";
  regions?: AugmentSlotRegion[];
  armoryRegion?: ArmoryRegion;
  showOnOverlay?: boolean;
}

export const api = {
  getConfig: () => invoke<AppConfig>("get_config"),
  saveConfig: (config: AppConfig) => invoke<SystemStatus>("save_config", { config }),
  updateHotkey: (hotkey: string) => invoke<SystemStatus>("update_hotkey", { hotkey }),
  setHotkeyPaused: (paused: boolean) => invoke<SystemStatus>("set_hotkey_paused", { paused }),
  resetDefaultRegions: () => invoke<AugmentSlotRegion[]>("reset_default_regions"),
  resetDefaultArmoryRegion: () => invoke<ArmoryRegion>("reset_default_armory_region"),

  getSystemStatus: () => invoke<SystemStatus>("get_system_status"),
  getDatasetsSummary: () => invoke<DatasetsSummary>("get_datasets_summary"),
  listAugments: () => invoke<AugmentRecord[]>("list_augments"),
  listItems: () => invoke<ItemRecord[]>("list_items"),
  syncDatasets: () => invoke<SyncDatasetsResult>("sync_datasets"),

  getLastRecognition: () => invoke<RecognitionRunResult | null>("get_last_recognition"),
  triggerRecognition: () => invoke<RecognitionRunResult>("trigger_recognition"),
  hideOverlay: () => invoke<void>("hide_overlay"),
  previewOverlay: (result: RecognitionRunResult) =>
    invoke<void>("preview_overlay", { result }),

  captureCalibrationSnapshot: () =>
    invoke<CalibrationSnapshot>("capture_calibration_snapshot"),
  recognizeImageBase64: (imageBase64: string, options: RecognizeImageOptions = {}) =>
    invoke<RecognitionRunResult>("recognize_image_base64", {
      imageBase64,
      mode: options.mode ?? "auto",
      regions: options.regions ?? null,
      armoryRegion: options.armoryRegion ?? null,
      showOnOverlay: options.showOnOverlay ?? false,
    }),

  restartAsAdmin: () => invoke<void>("restart_as_admin"),
  openWindowsLanguageSettings: () => invoke<void>("open_windows_language_settings"),
  openDataDirectory: () => invoke<void>("open_data_directory"),

  onRecognitionUpdated: (cb: (result: RecognitionRunResult) => void): Promise<UnlistenFn> =>
    listen<RecognitionRunResult>("hexlens://recognition-updated", (e) => cb(e.payload)),

  onDatasetUpdated: (cb: (summary: DatasetsSummary) => void): Promise<UnlistenFn> =>
    listen<DatasetsSummary>("hexlens://dataset-updated", (e) => cb(e.payload)),

  onOverlayUpdate: (cb: (payload: OverlayPayload) => void): Promise<UnlistenFn> =>
    listen<OverlayPayload>("hexlens://overlay-update", (e) => cb(e.payload)),

  onStatusError: (cb: (message: string) => void): Promise<UnlistenFn> =>
    listen<string>("hexlens://error", (e) => cb(e.payload)),
};
