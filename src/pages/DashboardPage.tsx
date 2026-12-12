import {
  AlertTriangle,
  CheckCircle2,
  Clock,
  EyeOff,
  FolderOpen,
  Gamepad2,
  Languages,
  Play,
  RefreshCw,
  ScanSearch,
  Shield,
  ShieldAlert,
  Sparkles,
} from "lucide-react";
import { ItemCategoryChip, RarityChip, TierBadge } from "../components/TierBadge";
import { formatHotkeyLabel } from "../lib/hotkey";
import type {
  AppConfig,
  DatasetsSummary,
  RecognitionRunResult,
  SystemStatus,
} from "../types/hexlens";
import { formatAvgPlace, formatPercent, formatTagLabel } from "../types/hexlens";

interface DashboardPageProps {
  config: AppConfig;
  status: SystemStatus;
  summary: DatasetsSummary;
  lastResult: RecognitionRunResult | null;
  syncing: boolean;
  recognizing: boolean;
  onSync: () => void;
  onTrigger: () => void;
  onHideOverlay: () => void;
  onPreviewOverlay: (result: RecognitionRunResult) => void;
  onOpenLanguageSettings: () => void;
  onOpenDataDir: () => void;
  onRestartAsAdmin: () => void;
  onGoCalibration: () => void;
  onGoSettings: () => void;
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

function cleanHtmlText(raw: string): string {
  return raw.replace(/<br\s*\/?>/gi, " ").replace(/<[^>]+>/g, "").trim();
}

export function DashboardPage({
  config,
  status,
  summary,
  lastResult,
  syncing,
  recognizing,
  onSync,
  onTrigger,
  onHideOverlay,
  onPreviewOverlay,
  onOpenLanguageSettings,
  onOpenDataDir,
  onRestartAsAdmin,
  onGoCalibration,
  onGoSettings,
}: DashboardPageProps) {
  const hotkeyLabel = formatHotkeyLabel(config.hotkey);
  const allSeedFallback = summary.augments.is_seed_fallback && summary.items.is_seed_fallback;
  const anySeedFallback = summary.augments.is_seed_fallback || summary.items.is_seed_fallback;
  const latestUpdatedMs = Math.max(summary.augments.updated_ms, summary.items.updated_ms);
  const latestSyncedAt =
    summary.items.updated_ms >= summary.augments.updated_ms
      ? summary.items.synced_at
      : summary.augments.synced_at;

  const isItemResult = lastResult?.task_id === "item";
  const slotCount = lastResult?.slots.length ?? 3;
  const resultGridClass =
    slotCount >= 5
      ? "grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-5"
      : slotCount === 4
        ? "grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-4"
        : "grid grid-cols-1 gap-3 md:grid-cols-3";

  return (
    <div className="space-y-5">
      {/* Header Banner */}
      <div className="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-slate-800/90 bg-gradient-to-r from-[#0e1625] via-[#101a2c] to-[#0d1522] p-5">
        <div>
          <div className="flex items-center gap-2">
            <h1 className="text-xl font-bold text-white">准备就绪</h1>
            {allSeedFallback ? (
              <span className="rounded-full bg-amber-500/15 px-2.5 py-0.5 text-xs font-medium text-amber-300 ring-1 ring-amber-400/30">
                内置 S19 离线数据
              </span>
            ) : anySeedFallback ? (
              <span className="rounded-full bg-cyan-500/15 px-2.5 py-0.5 text-xs font-medium text-cyan-200 ring-1 ring-cyan-400/30">
                部分已同步最新榜单
              </span>
            ) : (
              <span className="rounded-full bg-emerald-500/15 px-2.5 py-0.5 text-xs font-medium text-emerald-300 ring-1 ring-emerald-400/30">
                符文与装备已同步最新榜单
              </span>
            )}
          </div>
          <p className="mt-1.5 text-sm text-slate-400">
            进入强化符文选择或装备武器库界面后，按下{" "}
            <button
              type="button"
              title="点击前往系统设置自定义快捷键"
              onClick={onGoSettings}
              className="mx-0.5 rounded bg-slate-800 px-2 py-0.5 font-mono text-xs font-semibold text-cyan-300 ring-1 ring-cyan-500/30 transition hover:bg-slate-700 hover:ring-cyan-400/60"
            >
              {hotkeyLabel}
            </button>{" "}
            即可自动识别当前界面并在卡片上方弹出透明评级徽章；刷新后再按一次即可即时更新。
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={recognizing}
            onClick={onTrigger}
            className="inline-flex items-center gap-2 rounded-xl bg-cyan-500 px-4 py-2 text-sm font-semibold text-slate-950 shadow-lg shadow-cyan-500/20 transition hover:bg-cyan-400 disabled:cursor-not-allowed disabled:opacity-60"
          >
            <ScanSearch className={`h-4 w-4 ${recognizing ? "animate-pulse" : ""}`} />
            {recognizing ? "识别中..." : "立即识别"}
          </button>
          <button
            type="button"
            onClick={onHideOverlay}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-900/90 px-3.5 py-2 text-sm font-medium text-slate-200 transition hover:border-slate-500 hover:bg-slate-800"
          >
            <EyeOff className="h-4 w-4 text-slate-400" />
            隐藏悬浮层
          </button>
        </div>
      </div>

      {/* OCR / Hotkey warning alerts */}
      {!status.ocr_available && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-3 text-sm text-rose-200">
          <div className="flex items-center gap-2.5">
            <AlertTriangle className="h-5 w-5 shrink-0 text-rose-400" />
            <div>
              <div className="font-semibold">未检测到 Windows 简体中文 OCR 语言包</div>
              <div className="text-xs text-rose-200/80">
                请在 Windows“时间和语言 → 语言和区域”中添加“中文(简体)”并确保包含光学字符识别功能。
              </div>
            </div>
          </div>
          <button
            type="button"
            onClick={onOpenLanguageSettings}
            className="rounded-lg bg-rose-500/25 px-3 py-1.5 text-xs font-semibold text-rose-100 ring-1 ring-rose-400/40 transition hover:bg-rose-500/35"
          >
            打开系统语言设置
          </button>
        </div>
      )}

      {!status.is_elevated && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-500/40 bg-amber-500/10 px-4 py-3 text-sm text-amber-200">
          <div className="flex items-center gap-2.5">
            <ShieldAlert className="h-5 w-5 shrink-0 text-amber-400" />
            <div>
              <div className="font-semibold">当前以普通权限运行（游戏内快捷键可能无响应）</div>
              <div className="text-xs text-amber-200/80">
                国服云顶之弈客户端通常以管理员权限运行，普通权限程序在游戏窗口前台时会被 Windows UIPI 拦截全局快捷键。
              </div>
            </div>
          </div>
          <button
            type="button"
            onClick={onRestartAsAdmin}
            className="rounded-lg bg-amber-500/25 px-3 py-1.5 text-xs font-semibold text-amber-100 ring-1 ring-amber-400/40 transition hover:bg-amber-500/35"
          >
            以管理员身份重启
          </button>
        </div>
      )}

      {status.hotkey_error && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-500/40 bg-amber-500/10 px-4 py-3 text-sm text-amber-200">
          <div className="flex items-center gap-2.5">
            <AlertTriangle className="h-5 w-5 shrink-0 text-amber-400" />
            <span>{status.hotkey_error}</span>
          </div>
          <button
            type="button"
            onClick={onGoSettings}
            className="rounded-lg bg-amber-500/20 px-3 py-1.5 text-xs font-semibold text-amber-100 ring-1 ring-amber-400/40 transition hover:bg-amber-500/30"
          >
            前往更换快捷键
          </button>
        </div>
      )}

      {/* Status Cards Grid */}
      <div className="grid grid-cols-1 gap-3.5 md:grid-cols-3">
        {/* Game Window Card */}
        <div className="rounded-2xl border border-slate-800/80 bg-[#0d131f] p-4">
          <div className="flex items-center justify-between text-xs text-slate-400">
            <span className="flex items-center gap-1.5 font-medium">
              <Gamepad2 className="h-4 w-4 text-cyan-400" />
              客户端状态
            </span>
            <span
              className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${
                status.game_window_found
                  ? "bg-emerald-500/15 text-emerald-300"
                  : "bg-slate-800 text-slate-400"
              }`}
            >
              {status.game_window_found ? "已锚定" : "等待启动"}
            </span>
          </div>
          <div className="mt-2.5 truncate text-sm font-semibold text-slate-100">
            {status.game_window_title ?? "未检测到云顶之弈窗口"}
          </div>
          <div className="mt-1 text-xs text-slate-400">
            {status.game_window_rect
              ? `${status.game_window_rect.width} × ${status.game_window_rect.height} · DPI ${Math.round((status.game_window_rect.dpi / 96) * 100)}%`
              : "请使用无边框窗口或窗口模式运行游戏"}
          </div>
        </div>

        {/* OCR Engine Card */}
        <div className="rounded-2xl border border-slate-800/80 bg-[#0d131f] p-4">
          <div className="flex items-center justify-between text-xs text-slate-400">
            <span className="flex items-center gap-1.5 font-medium">
              <Languages className="h-4 w-4 text-cyan-400" />
              原生 OCR 引擎
            </span>
            {status.ocr_available ? (
              <CheckCircle2 className="h-4 w-4 text-emerald-400" />
            ) : (
              <AlertTriangle className="h-4 w-4 text-rose-400" />
            )}
          </div>
          <div className="mt-2.5 text-sm font-semibold text-slate-100">
            {status.ocr_available ? `Windows OCR (${status.ocr_language})` : "语言包缺失"}
          </div>
          <div className="mt-1 flex items-center justify-between text-xs text-slate-400">
            <span>
              存储：{status.storage_mode === "portable" ? "便携同目录" : "LocalAppData"}
            </span>
            <button
              type="button"
              onClick={onOpenDataDir}
              className="inline-flex items-center gap-1 text-cyan-400 hover:text-cyan-300"
            >
              <FolderOpen className="h-3.5 w-3.5" />
              目录
            </button>
          </div>
        </div>

        {/* Dual Dataset Card */}
        <div className="rounded-2xl border border-slate-800/80 bg-[#0d131f] p-4">
          <div className="flex items-center justify-between text-xs text-slate-400">
            <span className="flex items-center gap-1.5 font-medium">
              <Sparkles className="h-4 w-4 text-amber-400" />
              {summary.augments.source} · {summary.augments.tft_set}
            </span>
            <button
              type="button"
              disabled={syncing}
              onClick={onSync}
              className="inline-flex items-center gap-1 rounded-md bg-slate-800 px-2 py-0.5 text-[11px] font-medium text-cyan-300 transition hover:bg-slate-700 disabled:opacity-50"
            >
              <RefreshCw className={`h-3 w-3 ${syncing ? "animate-spin" : ""}`} />
              {syncing ? "同步中" : "刷新数据"}
            </button>
          </div>
          <div className="mt-2 space-y-1 text-xs">
            <div className="flex items-baseline justify-between">
              <span className="text-slate-300">
                符文 <span className="font-bold text-white">{summary.augments.total_count}</span> 条
              </span>
              <span className="font-mono text-[11px] text-slate-400">
                S:{summary.augments.tier_counts.s} · A:{summary.augments.tier_counts.a} · B:
                {summary.augments.tier_counts.b}
              </span>
            </div>
            <div className="flex items-baseline justify-between">
              <span className="text-slate-300">
                装备 <span className="font-bold text-white">{summary.items.total_count}</span> 件
              </span>
              <span className="font-mono text-[11px] text-slate-400">
                S:{summary.items.tier_counts.s} · A:{summary.items.tier_counts.a} · B:
                {summary.items.tier_counts.b}
              </span>
            </div>
          </div>
          <div className="mt-1.5 flex items-center gap-1 text-[11px] text-slate-500">
            <Clock className="h-3 w-3" />
            <span>更新：{formatUpdatedTime(latestUpdatedMs, latestSyncedAt)}</span>
          </div>
        </div>
      </div>

      {/* Last Recognition Results */}
      <div className="rounded-2xl border border-slate-800/80 bg-[#0d131f] p-5">
        <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
          <div>
            <div className="flex items-center gap-2">
              <h2 className="text-base font-semibold text-white">最近一次识别结果</h2>
              {lastResult && (
                <span
                  className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-medium ${
                    isItemResult
                      ? "bg-amber-400/15 text-amber-200 ring-1 ring-amber-400/30"
                      : "bg-cyan-500/15 text-cyan-200 ring-1 ring-cyan-400/30"
                  }`}
                >
                  {isItemResult ? (
                    <Shield className="h-3 w-3" />
                  ) : (
                    <Sparkles className="h-3 w-3" />
                  )}
                  {isItemResult ? `装备武器库 (${lastResult.slots.length} 槽)` : "强化符文"}
                </span>
              )}
            </div>
            <p className="text-xs text-slate-400">
              {lastResult
                ? `${lastResult.window_title} · ${lastResult.image_width}×${lastResult.image_height} · 耗时 ${lastResult.elapsed_ms} ms`
                : "尚无识别记录。你可以在对局中按快捷键，或前往“识别校准”导入符文/装备截图模拟测试。"}
            </p>
          </div>
          <div className="flex items-center gap-2">
            {lastResult && (
              <button
                type="button"
                onClick={() => onPreviewOverlay(lastResult)}
                className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs font-medium text-slate-200 transition hover:border-cyan-500/40 hover:text-cyan-200"
              >
                <Play className="h-3.5 w-3.5 text-cyan-400" />
                在悬浮层重放
              </button>
            )}
            <button
              type="button"
              onClick={onGoCalibration}
              className="rounded-lg border border-slate-700/80 bg-slate-900/70 px-3 py-1.5 text-xs font-medium text-slate-300 transition hover:border-slate-500 hover:text-white"
            >
              截图模拟 / 校准坐标
            </button>
          </div>
        </div>

        {lastResult && lastResult.slots.length > 0 ? (
          <div className={resultGridClass}>
            {lastResult.slots.map((slot) => (
              <div
                key={slot.slot_index}
                className="flex flex-col justify-between rounded-xl border border-slate-800 bg-[#111929] p-4"
              >
                <div>
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex items-center gap-2.5 min-w-0">
                      <TierBadge tier={slot.tier} size="lg" />
                      <div className="min-w-0">
                        <div className="truncate text-sm font-bold text-white">
                          {slot.matched_name ?? (isItemResult ? "未匹配到装备" : "未匹配到符文")}
                        </div>
                        <div className="mt-0.5 flex flex-wrap items-center gap-1.5">
                          {isItemResult ? (
                            slot.item_category && (
                              <ItemCategoryChip category={slot.item_category} />
                            )
                          ) : (
                            <RarityChip rarity={slot.rarity} />
                          )}
                          {slot.matched_name && (
                            <span className="text-[11px] text-slate-400">
                              匹配度 {Math.round(slot.confidence * 100)}%
                            </span>
                          )}
                        </div>
                      </div>
                    </div>
                    <span className="shrink-0 text-[11px] font-mono text-slate-500">
                      #{slot.slot_index + 1}
                    </span>
                  </div>

                  {isItemResult && slot.matched_name && (
                    <div className="mt-2.5 flex flex-wrap gap-1.5 text-[11px]">
                      <span className="rounded bg-slate-900/90 px-1.5 py-0.5 text-slate-400">
                        均名{" "}
                        <span className="font-mono font-semibold text-amber-200">
                          {formatAvgPlace(slot.avg_place)}
                        </span>
                      </span>
                      <span className="rounded bg-slate-900/90 px-1.5 py-0.5 text-slate-400">
                        前四{" "}
                        <span className="font-mono font-semibold text-cyan-200">
                          {formatPercent(slot.top4_rate, 1)}
                        </span>
                      </span>
                      <span className="rounded bg-slate-900/90 px-1.5 py-0.5 text-slate-400">
                        吃鸡{" "}
                        <span className="font-mono text-emerald-200">
                          {formatPercent(slot.win_rate, 1)}
                        </span>
                      </span>
                    </div>
                  )}

                  {slot.description && (
                    <p className="mt-2.5 line-clamp-3 text-xs leading-relaxed text-slate-300">
                      {cleanHtmlText(slot.description)}
                    </p>
                  )}
                </div>

                <div className="mt-3 space-y-2 border-t border-slate-800/80 pt-2.5 text-[11px]">
                  {!isItemResult && (slot.tags.length > 0 || slot.rounds.length > 0) && (
                    <div className="flex flex-wrap gap-1">
                      {slot.tags.map((tag) => (
                        <span
                          key={tag}
                          className="rounded bg-cyan-500/12 px-1.5 py-0.5 text-cyan-300"
                        >
                          {formatTagLabel(tag)}
                        </span>
                      ))}
                      {slot.rounds.map((r) => (
                        <span
                          key={r}
                          className="rounded bg-amber-400/12 px-1.5 py-0.5 text-amber-200"
                        >
                          {r}
                        </span>
                      ))}
                    </div>
                  )}
                  <div className="truncate font-mono text-slate-500">
                    OCR 原始文本：{slot.raw_ocr || "<空>"}
                  </div>
                </div>
              </div>
            ))}
          </div>
        ) : (
          <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-slate-800 py-10 text-center">
            <ScanSearch className="h-8 w-8 text-slate-600" />
            <p className="mt-2 text-sm text-slate-400">
              按下 <span className="font-mono text-cyan-300">{hotkeyLabel}</span> 后，此处会展示本次自动识别到的强化符文或装备武器库详情
            </p>
          </div>
        )}
      </div>
    </div>
  );
}
