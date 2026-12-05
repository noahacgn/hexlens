import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppConfig,
  AugmentRecord,
  AugmentSlotRegion,
  CalibrationSnapshot,
  DatasetSummary,
  OverlayPayload,
  RecognitionRunResult,
  SystemStatus,
} from "../types/hexlens";

export const api = {
  getConfig: () => invoke<AppConfig>("get_config"),
  saveConfig: (config: AppConfig) => invoke<SystemStatus>("save_config", { config }),
  updateHotkey: (hotkey: string) => invoke<SystemStatus>("update_hotkey", { hotkey }),
  setHotkeyPaused: (paused: boolean) => invoke<SystemStatus>("set_hotkey_paused", { paused }),
  resetDefaultRegions: () => invoke<AugmentSlotRegion[]>("reset_default_regions"),

  getSystemStatus: () => invoke<SystemStatus>("get_system_status"),
  getDatasetSummary: () => invoke<DatasetSummary>("get_dataset_summary"),
  listAugments: () => invoke<AugmentRecord[]>("list_augments"),
  syncDataset: () => invoke<DatasetSummary>("sync_dataset"),

  getLastRecognition: () => invoke<RecognitionRunResult | null>("get_last_recognition"),
  triggerRecognition: () => invoke<RecognitionRunResult>("trigger_recognition"),
  hideOverlay: () => invoke<void>("hide_overlay"),
  previewOverlay: (result: RecognitionRunResult) =>
    invoke<void>("preview_overlay", { result }),

  captureCalibrationSnapshot: () =>
    invoke<CalibrationSnapshot>("capture_calibration_snapshot"),
  recognizeImageBase64: (
    imageBase64: string,
    regions?: AugmentSlotRegion[],
    showOnOverlay?: boolean,
  ) =>
    invoke<RecognitionRunResult>("recognize_image_base64", {
      imageBase64,
      regions: regions ?? null,
      showOnOverlay: showOnOverlay ?? false,
    }),

  restartAsAdmin: () => invoke<void>("restart_as_admin"),
  openWindowsLanguageSettings: () => invoke<void>("open_windows_language_settings"),
  openDataDirectory: () => invoke<void>("open_data_directory"),

  onRecognitionUpdated: (cb: (result: RecognitionRunResult) => void): Promise<UnlistenFn> =>
    listen<RecognitionRunResult>("hexlens://recognition-updated", (e) => cb(e.payload)),

  onDatasetUpdated: (cb: (summary: DatasetSummary) => void): Promise<UnlistenFn> =>
    listen<DatasetSummary>("hexlens://dataset-updated", (e) => cb(e.payload)),

  onOverlayUpdate: (cb: (payload: OverlayPayload) => void): Promise<UnlistenFn> =>
    listen<OverlayPayload>("hexlens://overlay-update", (e) => cb(e.payload)),

  onStatusError: (cb: (message: string) => void): Promise<UnlistenFn> =>
    listen<string>("hexlens://error", (e) => cb(e.payload)),
};
