import { useEffect, useRef, useState, type RefObject } from "react";
import { Globe, RefreshCw } from "lucide-react";
import type { DatasetsSummary } from "../types/hexlens";

interface ProxyPopoverProps {
  proxyUrl: string;
  summary: DatasetsSummary;
  syncing: boolean;
  triggerRef: RefObject<HTMLButtonElement | null>;
  onApplyAndSync: (nextProxyUrl: string) => Promise<void>;
  onClose: () => void;
}

function formatUpdatedTime(ms: number, syncedAt: string): string {
  if (ms > 0) {
    try {
      return new Date(ms).toLocaleString("zh-CN", {
        month: "2-digit",
        day: "2-digit",
        hour: "2-digit",
        minute: "2-digit",
      });
    } catch {
      return syncedAt;
    }
  }
  return syncedAt.slice(0, 16).replace("T", " ");
}

export function ProxyPopover({
  proxyUrl,
  summary,
  syncing,
  triggerRef,
  onApplyAndSync,
  onClose,
}: ProxyPopoverProps) {
  const [draftProxy, setDraftProxy] = useState(proxyUrl);
  const [saving, setSaving] = useState(false);
  const panelRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    setDraftProxy(proxyUrl);
  }, [proxyUrl]);

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    const handlePointerDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (panelRef.current?.contains(target)) return;
      if (triggerRef.current?.contains(target)) return;
      onClose();
    };
    window.addEventListener("keydown", handleKeyDown);
    window.addEventListener("mousedown", handlePointerDown);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
      window.removeEventListener("mousedown", handlePointerDown);
    };
  }, [onClose, triggerRef]);

  const latestUpdatedMs = Math.max(summary.augments.updated_ms, summary.items.updated_ms);
  const latestSyncedAt =
    summary.items.updated_ms >= summary.augments.updated_ms
      ? summary.items.synced_at
      : summary.augments.synced_at;
  const anySeedFallback = summary.augments.is_seed_fallback || summary.items.is_seed_fallback;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      await onApplyAndSync(draftProxy.trim());
      onClose();
    } finally {
      setSaving(false);
    }
  };

  const busy = saving || syncing;

  return (
    <div
      ref={panelRef}
      role="dialog"
      aria-label="网络代理与数据同步"
      className="absolute top-[calc(100%+8px)] right-0 z-50 w-80 rounded-xl border border-[var(--color-line-strong)] bg-[var(--color-elevated)] p-4 shadow-[0_20px_48px_rgba(0,0,0,0.7)]"
    >
      <div className="flex items-center justify-between">
        <span className="flex items-center gap-2 text-body font-semibold text-[var(--color-ink)]">
          <Globe className="h-4 w-4 text-[var(--color-brass)]" />
          网络代理与数据
        </span>
        <span className="text-compact tabular-nums text-[var(--color-ink-muted)]">
          {summary.augments.tft_set.replace("TFTSet", "S")}
          {summary.augments.patch_version ? ` · v${summary.augments.patch_version}` : ""}
        </span>
      </div>

      <div className="mt-2 space-y-1 text-compact text-[var(--color-ink-secondary)]">
        <div className="tabular-nums">
          符文 {summary.augments.total_count} 条 · 装备 {summary.items.total_count} 件
        </div>
        <div className="tabular-nums text-[var(--color-ink-muted)]">
          {anySeedFallback
            ? "当前包含内置离线数据，可配置代理后同步最新榜单"
            : `更新于 ${formatUpdatedTime(latestUpdatedMs, latestSyncedAt)}`}
        </div>
      </div>

      <form onSubmit={handleSubmit} className="mt-3.5 border-t border-[var(--color-line)] pt-3.5">
        <label
          htmlFor="hexlens-proxy-input"
          className="block text-compact font-medium text-[var(--color-ink-secondary)]"
        >
          HTTP / SOCKS5 代理地址
        </label>
        <input
          id="hexlens-proxy-input"
          type="text"
          value={draftProxy}
          onChange={(e) => setDraftProxy(e.target.value)}
          placeholder="留空直连，如 http://127.0.0.1:7890"
          className="mt-1.5 w-full rounded-lg border border-[var(--color-line-subtle)] bg-[var(--color-canvas)] px-3 py-2 text-compact text-[var(--color-ink)] placeholder:text-[var(--color-ink-muted)] transition-[border-color] duration-150 focus:border-[var(--color-brass)] focus:outline-none"
        />

        <div className="mt-3 flex items-center justify-between gap-2">
          <span className="text-compact text-[var(--color-ink-muted)]">
            {draftProxy.trim() ? "仅用于同步 MetaTFT" : "当前直连"}
          </span>
          <button
            type="submit"
            disabled={busy}
            className="inline-flex items-center gap-1.5 rounded-lg bg-[var(--color-brass)] px-3.5 py-1.5 text-compact font-semibold text-[#111113] transition-[background-color,opacity] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] hover:bg-[var(--color-brass-bright)] disabled:cursor-not-allowed disabled:opacity-55"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${busy ? "animate-spin" : ""}`} />
            {busy ? "同步中..." : "应用并同步"}
          </button>
        </div>
      </form>
    </div>
  );
}
