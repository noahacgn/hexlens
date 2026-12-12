import { useRef, useState } from "react";
import { Globe, Monitor, RefreshCw } from "lucide-react";
import { HexMark } from "./HexMark";
import { ProxyPopover } from "./ProxyPopover";
import type { DatasetsSummary, SystemStatus } from "../types/hexlens";

export type NavTab = "overview" | "explorer";

interface TopBarProps {
  active: NavTab;
  onChange: (tab: NavTab) => void;
  status: SystemStatus;
  summary: DatasetsSummary;
  proxyUrl: string;
  syncing: boolean;
  onSync: () => void;
  onApplyProxyAndSync: (nextProxyUrl: string) => Promise<void>;
}

export function TopBar({
  active,
  onChange,
  status,
  summary,
  proxyUrl,
  syncing,
  onSync,
  onApplyProxyAndSync,
}: TopBarProps) {
  const [proxyOpen, setProxyOpen] = useState(false);
  const proxyBtnRef = useRef<HTMLButtonElement | null>(null);

  const seasonLabel = summary.augments.tft_set.replace("TFTSet", "S");
  const patchLabel = summary.augments.patch_version || summary.items.patch_version;
  const hasProxy = proxyUrl.trim().length > 0;
  const windowHint = status.game_window_found
    ? `${status.game_window_title ?? "云顶之弈"}${
        status.game_window_rect
          ? ` (${status.game_window_rect.width}×${status.game_window_rect.height})`
          : ""
      }`
    : "等待启动无边框或窗口模式游戏";

  return (
    <header className="relative z-30 flex h-14 shrink-0 items-center justify-between gap-4 border-b border-[var(--color-line)] bg-[var(--color-canvas)] px-5">
      {/* Brand */}
      <div className="flex min-w-0 items-center gap-2.5">
        <HexMark className="h-[22px] w-[22px] shrink-0 text-[var(--color-brass)]" />
        <span className="font-display text-[19px] font-bold tracking-[-0.02em] text-[var(--color-ink)]">
          HexLens
        </span>
        <span className="hidden text-compact tabular-nums text-[var(--color-ink-muted)] sm:inline">
          {seasonLabel}
          {patchLabel ? ` · ${patchLabel}` : ""}
        </span>
      </div>

      {/* Primary Segmented View Switcher */}
      <nav
        role="tablist"
        aria-label="主视图切换"
        className="inline-flex items-center rounded-lg border border-[var(--color-line-subtle)] bg-[var(--color-surface)] p-0.5"
      >
        <button
          type="button"
          role="tab"
          aria-selected={active === "overview"}
          onClick={() => onChange("overview")}
          className={`rounded-md px-4 py-1 text-compact font-medium transition-[color,background-color] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] ${
            active === "overview"
              ? "bg-[var(--color-elevated)] text-[var(--color-ink)] shadow-[inset_0_0_0_1px_var(--color-line)]"
              : "text-[var(--color-ink-muted)] hover:text-[var(--color-ink-secondary)]"
          }`}
        >
          总览
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={active === "explorer"}
          onClick={() => onChange("explorer")}
          className={`rounded-md px-4 py-1 text-compact font-medium transition-[color,background-color] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] ${
            active === "explorer"
              ? "bg-[var(--color-elevated)] text-[var(--color-ink)] shadow-[inset_0_0_0_1px_var(--color-line)]"
              : "text-[var(--color-ink-muted)] hover:text-[var(--color-ink-secondary)]"
          }`}
        >
          评级图鉴
        </button>
      </nav>

      {/* Right Status & Compact Utility Actions */}
      <div className="relative flex items-center gap-3">
        <div
          title={windowHint}
          className="hidden items-center gap-1.5 text-compact sm:inline-flex"
        >
          <Monitor
            className={`h-3.5 w-3.5 ${
              status.game_window_found
                ? "text-[var(--color-jade)]"
                : "text-[var(--color-ink-muted)]"
            }`}
          />
          <span
            className={
              status.game_window_found
                ? "font-medium text-[var(--color-jade)]"
                : "text-[var(--color-ink-muted)]"
            }
          >
            {status.game_window_found ? "游戏已连接" : "等待游戏"}
          </span>
        </div>

        <span
          aria-hidden="true"
          className="hidden h-3.5 w-px bg-[var(--color-line-subtle)] sm:inline-block"
        />

        <button
          type="button"
          disabled={syncing}
          onClick={onSync}
          title="立即拉取最新 MetaTFT 符文与装备数据"
          className="inline-flex items-center gap-1.5 rounded-md px-2 py-1 text-compact text-[var(--color-ink-secondary)] transition-[color,background-color] duration-150 hover:bg-[var(--color-surface)] hover:text-[var(--color-ink)] disabled:opacity-50"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${syncing ? "animate-spin text-[var(--color-brass)]" : ""}`} />
          <span className="hidden md:inline">{syncing ? "同步中" : "刷新数据"}</span>
        </button>

        <button
          ref={proxyBtnRef}
          type="button"
          aria-expanded={proxyOpen}
          aria-haspopup="dialog"
          onClick={() => setProxyOpen((v) => !v)}
          title={hasProxy ? `已启用代理: ${proxyUrl}` : "配置 HTTP / SOCKS5 代理"}
          className={`inline-flex items-center gap-1.5 rounded-md px-2 py-1 text-compact transition-[color,background-color] duration-150 ${
            proxyOpen || hasProxy
              ? "bg-[var(--color-brass-wash)] text-[var(--color-brass-bright)]"
              : "text-[var(--color-ink-secondary)] hover:bg-[var(--color-surface)] hover:text-[var(--color-ink)]"
          }`}
        >
          <Globe className="h-3.5 w-3.5" />
          <span className="hidden md:inline">代理</span>
        </button>

        {proxyOpen && (
          <ProxyPopover
            proxyUrl={proxyUrl}
            summary={summary}
            syncing={syncing}
            triggerRef={proxyBtnRef}
            onApplyAndSync={onApplyProxyAndSync}
            onClose={() => setProxyOpen(false)}
          />
        )}
      </div>
    </header>
  );
}
