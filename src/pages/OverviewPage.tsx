import { AlertTriangle, ShieldAlert } from "lucide-react";
import { HotkeyRecorder } from "../components/HotkeyRecorder";
import { ItemCategoryText, RarityText, TierBadge } from "../components/TierBadge";
import { formatHotkeyLabel } from "../lib/hotkey";
import type {
  AppConfig,
  RecognitionRunResult,
  SystemStatus,
} from "../types/hexlens";
import {
  cleanHtmlText,
  formatAvgPlace,
  formatPercent,
  formatTagLabel,
} from "../types/hexlens";

interface OverviewPageProps {
  config: AppConfig;
  status: SystemStatus;
  lastResult: RecognitionRunResult | null;
  onUpdateConfig: (patch: Partial<AppConfig>) => Promise<void>;
  onUpdateHotkey: (nextHotkey: string) => Promise<void>;
  onOpenLanguageSettings: () => void;
  onRestartAsAdmin: () => void;
}

const DURATION_OPTIONS: { value: number; label: string }[] = [
  { value: 2, label: "2秒" },
  { value: 3, label: "3秒" },
  { value: 5, label: "5秒" },
  { value: 10, label: "10秒" },
  { value: 0, label: "常驻" },
];

function avgPlaceTone(avg: number | null | undefined): string {
  if (avg == null || Number.isNaN(avg)) return "text-[var(--color-ink)]";
  if (avg <= 4.1) return "text-[var(--color-jade)]";
  if (avg <= 4.35) return "text-[var(--color-brass-bright)]";
  return "text-[var(--color-ink)]";
}

function formatRunTime(timestamp: string): string {
  try {
    return new Date(timestamp).toLocaleTimeString("zh-CN", {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
  } catch {
    return "";
  }
}

export function OverviewPage({
  config,
  status,
  lastResult,
  onUpdateConfig,
  onUpdateHotkey,
  onOpenLanguageSettings,
  onRestartAsAdmin,
}: OverviewPageProps) {
  const hotkeyLabel = formatHotkeyLabel(config.hotkey);
  const isItemResult = lastResult?.task_id === "item";
  const slotCount = lastResult?.slots.length ?? 0;

  const isKnownDuration = DURATION_OPTIONS.some(
    (opt) => opt.value === config.overlay_duration_secs,
  );
  const durationOptions = isKnownDuration
    ? DURATION_OPTIONS
    : [
        ...DURATION_OPTIONS.slice(0, 4),
        { value: config.overlay_duration_secs, label: `${config.overlay_duration_secs}秒` },
        DURATION_OPTIONS[4],
      ];

  const slotColumnsClass =
    slotCount >= 5
      ? "grid-cols-1 sm:grid-cols-2 lg:grid-cols-5"
      : slotCount === 4
        ? "grid-cols-1 sm:grid-cols-2 lg:grid-cols-4"
        : "grid-cols-1 md:grid-cols-3";

  return (
    <div className="mx-auto flex w-full max-w-[920px] flex-col gap-6 px-5 py-5">
      {/* 仅在真实异常时浮现修复引导，正常态零干扰 */}
      {(!status.ocr_available || !status.is_elevated) && (
        <div className="space-y-2.5">
          {!status.ocr_available && (
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[var(--color-crimson)]/40 bg-[var(--color-crimson)]/8 px-4 py-3">
              <div className="flex items-start gap-2.5">
                <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-[var(--color-crimson)]" />
                <div className="text-compact">
                  <div className="font-semibold text-[var(--color-ink)]">
                    未检测到 Windows 简体中文 OCR 语言包
                  </div>
                  <div className="text-[var(--color-ink-secondary)]">
                    请在系统“语言和区域”中添加“中文(简体)”并安装光学字符识别功能。
                  </div>
                </div>
              </div>
              <button
                type="button"
                onClick={onOpenLanguageSettings}
                className="shrink-0 rounded-lg border border-[var(--color-crimson)]/50 bg-[var(--color-crimson)]/15 px-3 py-1.5 text-compact font-medium text-[var(--color-ink)] transition-[background-color] duration-150 hover:bg-[var(--color-crimson)]/25"
              >
                打开语言设置
              </button>
            </div>
          )}

          {!status.is_elevated && (
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[var(--color-amber)]/40 bg-[var(--color-amber)]/8 px-4 py-3">
              <div className="flex items-start gap-2.5">
                <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-[var(--color-amber)]" />
                <div className="text-compact">
                  <div className="font-semibold text-[var(--color-ink)]">
                    当前为普通权限运行，游戏前台可能拦截全局快捷键
                  </div>
                  <div className="text-[var(--color-ink-secondary)]">
                    国服客户端通常以管理员权限启动，提权后即可稳定响应快捷键。
                  </div>
                </div>
              </div>
              <button
                type="button"
                onClick={onRestartAsAdmin}
                className="shrink-0 rounded-lg bg-[var(--color-brass)] px-3 py-1.5 text-compact font-semibold text-[#111113] transition-[background-color] duration-150 hover:bg-[var(--color-brass-bright)]"
              >
                以管理员重启
              </button>
            </div>
          )}
        </div>
      )}

      {/* 高频控制条：三项核心开关一排直达，点选即时保存 */}
      <section
        aria-label="快捷控制"
        className="grid grid-cols-1 divide-y divide-[var(--color-line)] rounded-xl border border-[var(--color-line)] bg-[var(--color-surface)] md:grid-cols-[1.15fr_1.45fr_1.05fr] md:divide-x md:divide-y-0"
      >
        {/* 快捷键 */}
        <div className="p-4">
          <div className="mb-2 text-compact font-medium text-[var(--color-ink-muted)]">
            识别快捷键
          </div>
          <HotkeyRecorder
            value={config.hotkey}
            active={status.hotkey_active}
            error={status.hotkey_error}
            onCommit={onUpdateHotkey}
          />
        </div>

        {/* 悬浮显示时长 */}
        <div className="p-4">
          <div className="mb-2 text-compact font-medium text-[var(--color-ink-muted)]">
            悬浮自动隐藏
          </div>
          <div
            role="radiogroup"
            aria-label="悬浮显示时长"
            className="grid h-9 overflow-hidden rounded-lg border border-[var(--color-line-subtle)] bg-[var(--color-canvas)]"
            style={{ gridTemplateColumns: `repeat(${durationOptions.length}, minmax(0, 1fr))` }}
          >
            {durationOptions.map((opt, idx) => {
              const selected = config.overlay_duration_secs === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  onClick={() => void onUpdateConfig({ overlay_duration_secs: opt.value })}
                  className={`text-compact font-medium tabular-nums transition-[color,background-color] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] ${
                    idx > 0 ? "border-l border-[var(--color-line-subtle)]" : ""
                  } ${
                    selected
                      ? "bg-[var(--color-brass-wash)] text-[var(--color-brass-bright)]"
                      : "text-[var(--color-ink-secondary)] hover:bg-[var(--color-elevated)] hover:text-[var(--color-ink)]"
                  }`}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>
        </div>

        {/* 悬浮信息密度 */}
        <div className="p-4">
          <div className="mb-2 text-compact font-medium text-[var(--color-ink-muted)]">
            悬浮信息密度
          </div>
          <div
            role="radiogroup"
            aria-label="悬浮信息密度"
            className="grid h-9 grid-cols-2 overflow-hidden rounded-lg border border-[var(--color-line-subtle)] bg-[var(--color-canvas)]"
          >
            <button
              type="button"
              role="radio"
              aria-checked={!config.show_annotation}
              onClick={() => void onUpdateConfig({ show_annotation: false })}
              className={`text-compact font-medium transition-[color,background-color] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] ${
                !config.show_annotation
                  ? "bg-[var(--color-brass-wash)] text-[var(--color-brass-bright)]"
                  : "text-[var(--color-ink-secondary)] hover:bg-[var(--color-elevated)] hover:text-[var(--color-ink)]"
              }`}
            >
              仅徽章
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={config.show_annotation}
              onClick={() => void onUpdateConfig({ show_annotation: true })}
              className={`border-l border-[var(--color-line-subtle)] text-compact font-medium transition-[color,background-color] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] ${
                config.show_annotation
                  ? "bg-[var(--color-brass-wash)] text-[var(--color-brass-bright)]"
                  : "text-[var(--color-ink-secondary)] hover:bg-[var(--color-elevated)] hover:text-[var(--color-ink)]"
              }`}
            >
              含名称数据
            </button>
          </div>
        </div>
      </section>

      {/* 主舞台：最近一次识别结果 */}
      <section aria-label="最近识别结果" className="flex-1">
        <div className="flex flex-wrap items-baseline justify-between gap-2 pb-3">
          <h1 className="text-heading font-semibold text-[var(--color-ink)]">最近识别</h1>
          {lastResult && lastResult.slots.length > 0 && (
            <div className="text-compact tabular-nums text-[var(--color-ink-muted)]">
              {isItemResult ? `装备武器库 · ${slotCount} 槽` : "强化符文"}
              {" · "}
              {lastResult.elapsed_ms} ms
              {formatRunTime(lastResult.timestamp) ? ` · ${formatRunTime(lastResult.timestamp)}` : ""}
            </div>
          )}
        </div>

        {lastResult && lastResult.slots.length > 0 ? (
          <div
            className={`grid gap-px overflow-hidden rounded-xl border border-[var(--color-line)] bg-[var(--color-line)] ${slotColumnsClass}`}
          >
            {lastResult.slots.map((slot) => {
              const tagText = slot.tags.map(formatTagLabel).join(" · ");
              const roundText = slot.rounds.join(" / ");

              return (
                <article
                  key={slot.slot_index}
                  className="flex min-w-0 flex-col justify-between bg-[var(--color-surface)] p-4"
                >
                  <div>
                    <div className="flex items-start gap-3">
                      <TierBadge tier={slot.tier} size="lg" />
                      <div className="min-w-0 flex-1 pt-0.5">
                        <h2
                          title={slot.matched_name ?? undefined}
                          className="truncate text-body font-semibold text-[var(--color-ink)]"
                        >
                          {slot.matched_name ?? "未识别"}
                        </h2>
                        <div className="mt-0.5 flex items-center gap-2">
                          {isItemResult ? (
                            slot.item_category && (
                              <ItemCategoryText category={slot.item_category} />
                            )
                          ) : (
                            <RarityText rarity={slot.rarity} />
                          )}
                        </div>
                      </div>
                    </div>

                    {isItemResult && slot.matched_name && (
                      <dl className="mt-4 grid grid-cols-3 gap-2 border-t border-[var(--color-line-subtle)] pt-3 tabular-nums">
                        <div>
                          <dt className="text-compact text-[var(--color-ink-muted)]">均名</dt>
                          <dd className={`mt-0.5 text-body font-semibold ${avgPlaceTone(slot.avg_place)}`}>
                            {formatAvgPlace(slot.avg_place)}
                          </dd>
                        </div>
                        <div>
                          <dt className="text-compact text-[var(--color-ink-muted)]">前四</dt>
                          <dd className="mt-0.5 text-body font-semibold text-[var(--color-ink)]">
                            {formatPercent(slot.top4_rate, 0)}
                          </dd>
                        </div>
                        <div>
                          <dt className="text-compact text-[var(--color-ink-muted)]">吃鸡</dt>
                          <dd className="mt-0.5 text-body font-medium text-[var(--color-ink-secondary)]">
                            {formatPercent(slot.win_rate, 0)}
                          </dd>
                        </div>
                      </dl>
                    )}

                    {slot.description && (
                      <p className="mt-3.5 line-clamp-4 text-compact text-[var(--color-ink-secondary)]">
                        {cleanHtmlText(slot.description)}
                      </p>
                    )}
                  </div>

                  {!isItemResult && (tagText || roundText) && (
                    <div className="mt-4 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--color-line-subtle)] pt-2.5 text-compact">
                      <span className="text-[var(--color-brass)]">{tagText}</span>
                      {roundText && (
                        <span className="tabular-nums text-[var(--color-ink-muted)]">
                          {roundText}
                        </span>
                      )}
                    </div>
                  )}
                </article>
              );
            })}
          </div>
        ) : (
          <div className="flex flex-col items-center justify-center rounded-xl border border-[var(--color-line)] bg-[var(--color-surface)] px-6 py-16 text-center">
            <svg
              viewBox="0 0 64 64"
              fill="none"
              aria-hidden="true"
              className="h-12 w-12 text-[var(--color-brass)]/75"
            >
              <path
                d="M32 6L54.5 19V45L32 58L9.5 45V19L32 6Z"
                stroke="currentColor"
                strokeWidth="1.5"
                strokeOpacity="0.45"
              />
              <circle
                cx="32"
                cy="32"
                r="10"
                stroke="currentColor"
                strokeWidth="1.5"
              />
              <path
                d="M32 14V20M32 44V50M14 32H20M44 32H50"
                stroke="currentColor"
                strokeWidth="1.5"
                strokeLinecap="round"
              />
            </svg>

            <p className="mt-5 max-w-[46ch] text-body text-[var(--color-ink)]">
              进入海克斯强化或装备武器库界面后，按{" "}
              <kbd className="font-display mx-0.5 inline-flex min-w-[26px] items-center justify-center rounded border border-[var(--color-line-strong)] bg-[var(--color-elevated)] px-2 py-0.5 text-compact font-semibold tabular-nums text-[var(--color-brass-bright)]">
                {hotkeyLabel}
              </kbd>{" "}
              即可在卡片上方弹出实时评级。
            </p>
            <p className="mt-2 max-w-[48ch] text-compact text-[var(--color-ink-muted)]">
              请将游戏设为无边框或窗口模式；关闭本窗口后将在系统托盘静默运行。
            </p>
          </div>
        )}
      </section>
    </div>
  );
}
