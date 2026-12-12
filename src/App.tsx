import { useCallback, useEffect, useState } from "react";
import { TopBar, type NavTab } from "./components/TopBar";
import { OverviewPage } from "./pages/OverviewPage";
import { ExplorerPage } from "./pages/ExplorerPage";
import { api } from "./lib/api";
import { formatHotkeyLabel } from "./lib/hotkey";
import type {
  AppConfig,
  AugmentRecord,
  DatasetsSummary,
  ItemRecord,
  RecognitionRunResult,
  SystemStatus,
} from "./types/hexlens";

interface ToastState {
  message: string;
  isError: boolean;
}

export default function App() {
  const [tab, setTab] = useState<NavTab>("overview");
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [status, setStatus] = useState<SystemStatus | null>(null);
  const [summary, setSummary] = useState<DatasetsSummary | null>(null);
  const [augments, setAugments] = useState<AugmentRecord[]>([]);
  const [items, setItems] = useState<ItemRecord[]>([]);
  const [lastResult, setLastResult] = useState<RecognitionRunResult | null>(null);
  const [syncing, setSyncing] = useState(false);
  const [toast, setToast] = useState<ToastState | null>(null);

  const notify = useCallback((message: string, isError = false) => {
    setToast({ message, isError });
  }, []);

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), 3500);
    return () => window.clearTimeout(timer);
  }, [toast]);

  const loadAll = useCallback(async () => {
    try {
      const [cfg, st, sum, augList, itemList, last] = await Promise.all([
        api.getConfig(),
        api.getSystemStatus(),
        api.getDatasetsSummary(),
        api.listAugments(),
        api.listItems(),
        api.getLastRecognition(),
      ]);
      setConfig(cfg);
      setStatus(st);
      setSummary(sum);
      setAugments(augList);
      setItems(itemList);
      setLastResult(last);
    } catch (err) {
      notify(`初始化加载失败：${err}`, true);
    }
  }, [notify]);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  useEffect(() => {
    const unlisteners: (() => void)[] = [];

    api
      .onRecognitionUpdated((res) => {
        setLastResult(res);
      })
      .then((u) => unlisteners.push(u));

    api
      .onDatasetUpdated(async (nextSummary) => {
        setSummary(nextSummary);
        const [augList, itemList] = await Promise.all([api.listAugments(), api.listItems()]);
        setAugments(augList);
        setItems(itemList);
      })
      .then((u) => unlisteners.push(u));

    api
      .onStatusError((msg) => {
        notify(msg, true);
      })
      .then((u) => unlisteners.push(u));

    return () => {
      for (const u of unlisteners) u();
    };
  }, [notify]);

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
      const res = await api.syncDatasets();
      setSummary(res.summary);
      const [augList, itemList] = await Promise.all([api.listAugments(), api.listItems()]);
      setAugments(augList);
      setItems(itemList);
      if (res.warning) {
        notify(`部分同步完成：${res.warning}`, true);
      } else {
        notify(
          `数据已更新：符文 ${res.summary.augments.total_count} 条 · 装备 ${res.summary.items.total_count} 件`,
        );
      }
    } catch (err) {
      notify(`同步失败：${err}`, true);
    } finally {
      setSyncing(false);
    }
  }, [notify]);

  const handleUpdateConfig = useCallback(
    async (patch: Partial<AppConfig>) => {
      if (!config) return;
      const next: AppConfig = { ...config, ...patch };
      setConfig(next);
      try {
        const nextStatus = await api.saveConfig(next);
        setConfig({ ...next, hotkey: nextStatus.hotkey });
        setStatus(nextStatus);
      } catch (err) {
        setConfig(config);
        notify(`保存配置失败：${err}`, true);
      }
    },
    [config, notify],
  );

  const handleApplyProxyAndSync = useCallback(
    async (nextProxyUrl: string) => {
      if (!config) return;
      const next: AppConfig = { ...config, proxy_url: nextProxyUrl };
      try {
        const nextStatus = await api.saveConfig(next);
        setConfig({ ...next, hotkey: nextStatus.hotkey });
        setStatus(nextStatus);
      } catch (err) {
        notify(`保存代理失败：${err}`, true);
        return;
      }
      await handleSync();
    },
    [config, handleSync, notify],
  );

  const handleUpdateHotkey = useCallback(
    async (nextHotkey: string) => {
      try {
        const nextStatus = await api.updateHotkey(nextHotkey);
        setConfig((prev) => (prev ? { ...prev, hotkey: nextStatus.hotkey } : prev));
        setStatus(nextStatus);
        notify(`触发快捷键已更新为 ${formatHotkeyLabel(nextStatus.hotkey)}`);
      } catch (err) {
        try {
          const latestStatus = await api.getSystemStatus();
          setStatus(latestStatus);
        } catch {
          // 忽略兜底状态刷新失败
        }
        notify(String(err), true);
        throw err;
      }
    },
    [notify],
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
      <div className="flex h-screen items-center justify-center bg-[var(--color-canvas)] text-body text-[var(--color-ink-muted)]">
        正在加载 HexLens...
      </div>
    );
  }

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-[var(--color-canvas)] text-[var(--color-ink)]">
      <TopBar
        active={tab}
        onChange={setTab}
        status={status}
        summary={summary}
        proxyUrl={config.proxy_url}
        syncing={syncing}
        onSync={() => void handleSync()}
        onApplyProxyAndSync={handleApplyProxyAndSync}
      />

      <main className="relative flex-1 overflow-y-auto">
        {tab === "overview" ? (
          <OverviewPage
            config={config}
            status={status}
            lastResult={lastResult}
            onUpdateConfig={handleUpdateConfig}
            onUpdateHotkey={handleUpdateHotkey}
            onOpenLanguageSettings={() => void api.openWindowsLanguageSettings()}
            onRestartAsAdmin={() => void handleRestartAsAdmin()}
          />
        ) : (
          <ExplorerPage augments={augments} items={items} summary={summary} />
        )}

        {toast && (
          <div
            role="status"
            className={`fixed right-5 bottom-5 z-50 max-w-sm rounded-lg border px-3.5 py-2.5 text-compact font-medium shadow-[0_14px_34px_rgba(0,0,0,0.72)] ${
              toast.isError
                ? "border-[var(--color-crimson)]/45 bg-[#1f1315] text-[#f8d7d7]"
                : "border-[var(--color-line-strong)] bg-[var(--color-elevated)] text-[var(--color-ink)]"
            }`}
          >
            {toast.message}
          </div>
        )}
      </main>
    </div>
  );
}
