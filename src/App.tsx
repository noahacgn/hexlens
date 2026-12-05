import { useCallback, useEffect, useState } from "react";
import { Sidebar, type NavTab } from "./components/Sidebar";
import { DashboardPage } from "./pages/DashboardPage";
import { CalibrationPage } from "./pages/CalibrationPage";
import { ExplorerPage } from "./pages/ExplorerPage";
import { SettingsPage } from "./pages/SettingsPage";
import { api } from "./lib/api";
import { formatHotkeyLabel } from "./lib/hotkey";
import type {
  AppConfig,
  AugmentRecord,
  AugmentSlotRegion,
  DatasetSummary,
  RecognitionRunResult,
  SystemStatus,
} from "./types/hexlens";

interface ToastState {
  message: string;
  isError: boolean;
}

export default function App() {
  const [tab, setTab] = useState<NavTab>("dashboard");
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [status, setStatus] = useState<SystemStatus | null>(null);
  const [summary, setSummary] = useState<DatasetSummary | null>(null);
  const [augments, setAugments] = useState<AugmentRecord[]>([]);
  const [lastResult, setLastResult] = useState<RecognitionRunResult | null>(null);
  const [syncing, setSyncing] = useState(false);
  const [recognizing, setRecognizing] = useState(false);
  const [toast, setToast] = useState<ToastState | null>(null);

  const notify = useCallback((message: string, isError = false) => {
    setToast({ message, isError });
  }, []);

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), 4000);
    return () => window.clearTimeout(timer);
  }, [toast]);

  const loadAll = useCallback(async () => {
    try {
      const [cfg, st, sum, list, last] = await Promise.all([
        api.getConfig(),
        api.getSystemStatus(),
        api.getDatasetSummary(),
        api.listAugments(),
        api.getLastRecognition(),
      ]);
      setConfig(cfg);
      setStatus(st);
      setSummary(sum);
      setAugments(list);
      setLastResult(last);
    } catch (err) {
      notify(`初始化加载失败: ${err}`, true);
    }
  }, [notify]);

  useEffect(() => {
    loadAll();
  }, [loadAll]);

  // 订阅后端事件推送
  useEffect(() => {
    const unlisteners: (() => void)[] = [];

    api.onRecognitionUpdated((res) => {
      setLastResult(res);
    }).then((u) => unlisteners.push(u));

    api.onDatasetUpdated(async (nextSummary) => {
      setSummary(nextSummary);
      const list = await api.listAugments();
      setAugments(list);
    }).then((u) => unlisteners.push(u));

    api.onStatusError((msg) => {
      notify(msg, true);
    }).then((u) => unlisteners.push(u));

    return () => {
      for (const u of unlisteners) u();
    };
  }, [notify]);

  // 定时轻量轮询游戏窗口状态（仅主界面打开时，每 4 秒一次）
  useEffect(() => {
    const timer = window.setInterval(async () => {
      if (document.hidden) return;
      try {
        const nextStatus = await api.getSystemStatus();
        setStatus(nextStatus);
      } catch {
        // 静默忽略单次轮询失败
      }
    }, 4000);
    return () => window.clearInterval(timer);
  }, []);

  const handleSync = useCallback(async () => {
    setSyncing(true);
    try {
      const nextSummary = await api.syncDataset();
      setSummary(nextSummary);
      const list = await api.listAugments();
      setAugments(list);
      notify(
        `同步成功：${nextSummary.tft_set}（共 ${nextSummary.total_count} 条强化符文）`,
      );
    } catch (err) {
      notify(`同步失败：${err}`, true);
    } finally {
      setSyncing(false);
    }
  }, [notify]);

  const handleTrigger = useCallback(async () => {
    setRecognizing(true);
    try {
      const res = await api.triggerRecognition();
      setLastResult(res);
      notify(`识别完成，耗时 ${res.elapsed_ms} ms`);
    } catch (err) {
      notify(String(err), true);
    } finally {
      setRecognizing(false);
    }
  }, [notify]);

  const handleSaveConfig = useCallback(
    async (next: AppConfig) => {
      try {
        const nextStatus = await api.saveConfig(next);
        setConfig({ ...next, hotkey: nextStatus.hotkey });
        setStatus(nextStatus);
        notify("配置已保存并立即生效");
      } catch (err) {
        notify(`保存配置失败：${err}`, true);
        throw err;
      }
    },
    [notify],
  );

  const handleUpdateHotkey = useCallback(
    async (nextHotkey: string) => {
      try {
        const nextStatus = await api.updateHotkey(nextHotkey);
        setConfig((prev) => (prev ? { ...prev, hotkey: nextStatus.hotkey } : prev));
        setStatus(nextStatus);
        notify(
          `全局快捷键已切换为「${formatHotkeyLabel(nextStatus.hotkey)}」并立即生效`,
        );
      } catch (err) {
        try {
          const latestStatus = await api.getSystemStatus();
          setStatus(latestStatus);
        } catch {
          // 忽略状态兜底刷新失败
        }
        notify(String(err), true);
        throw err;
      }
    },
    [notify],
  );

  const handleSaveRegions = useCallback(
    async (nextRegions: AugmentSlotRegion[]) => {
      if (!config) return;
      await handleSaveConfig({ ...config, augment_regions: nextRegions });
    },
    [config, handleSaveConfig],
  );

  const handleRestartAsAdmin = useCallback(async () => {
    try {
      await api.restartAsAdmin();
    } catch (err) {
      notify(String(err), true);
    }
  }, [notify]);

  if (!config || !status || !summary) {
    return (
      <div className="flex h-screen items-center justify-center bg-[#090d14] text-sm text-slate-400">
        正在加载 HexLens...
      </div>
    );
  }

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-[#090d14] text-slate-100">
      <Sidebar
        active={tab}
        onChange={setTab}
        tftSet={summary.tft_set}
        patchVersion={summary.patch_version}
        hotkey={config.hotkey}
        gameConnected={status.game_window_found}
      />

      <main className="relative flex-1 overflow-y-auto px-6 py-5">
        {tab === "dashboard" && (
          <DashboardPage
            config={config}
            status={status}
            summary={summary}
            lastResult={lastResult}
            syncing={syncing}
            recognizing={recognizing}
            onSync={handleSync}
            onTrigger={handleTrigger}
            onHideOverlay={() => api.hideOverlay()}
            onPreviewOverlay={(res) => api.previewOverlay(res)}
            onOpenLanguageSettings={() => api.openWindowsLanguageSettings()}
            onOpenDataDir={() => api.openDataDirectory()}
            onRestartAsAdmin={handleRestartAsAdmin}
            onGoCalibration={() => setTab("calibration")}
            onGoSettings={() => setTab("settings")}
          />
        )}

        {tab === "calibration" && (
          <CalibrationPage
            regions={config.augment_regions}
            onSaveRegions={handleSaveRegions}
            onResetDefault={() => api.resetDefaultRegions()}
            onNotify={notify}
          />
        )}

        {tab === "explorer" && (
          <ExplorerPage
            augments={augments}
            summary={summary}
            syncing={syncing}
            onSync={handleSync}
          />
        )}

        {tab === "settings" && (
          <SettingsPage
            config={config}
            status={status}
            syncing={syncing}
            onSave={handleSaveConfig}
            onUpdateHotkey={handleUpdateHotkey}
            onSync={handleSync}
            onOpenDataDir={() => api.openDataDirectory()}
          />
        )}

        {toast && (
          <div
            className={`fixed right-5 bottom-5 z-50 max-w-md rounded-xl border px-4 py-2.5 text-xs font-medium shadow-2xl backdrop-blur-md ${
              toast.isError
                ? "border-rose-500/40 bg-rose-950/90 text-rose-100"
                : "border-cyan-500/40 bg-slate-900/95 text-cyan-100"
            }`}
          >
            {toast.message}
          </div>
        )}
      </main>
    </div>
  );
}
