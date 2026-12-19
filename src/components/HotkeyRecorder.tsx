import { useCallback, useEffect, useRef, useState } from "react";
import { AlertCircle, Keyboard } from "lucide-react";
import { api } from "../lib/api";
import {
  PRESET_HOTKEYS,
  extractEventModifiers,
  formatHotkeyVerboseLabel,
  getHotkeyRiskHint,
  keyboardEventToHotkey,
} from "../lib/hotkey";

interface HotkeyRecorderProps {
  value: string;
  active?: boolean;
  error?: string | null;
  onCommit: (next: string) => Promise<void>;
}

export function HotkeyRecorder({
  value,
  active = true,
  error,
  onCommit,
}: HotkeyRecorderProps) {
  const [recording, setRecording] = useState(false);
  const [saving, setSaving] = useState(false);
  const [heldMods, setHeldMods] = useState<string[]>([]);
  const [localError, setLocalError] = useState<string | null>(null);

  const rootRef = useRef<HTMLDivElement | null>(null);
  const pausedRef = useRef(false);
  const skipResumeRef = useRef(false);

  const resumeGlobalHotkey = useCallback(() => {
    if (!pausedRef.current) return;
    pausedRef.current = false;
    void api.setHotkeyPaused(false).catch(() => {
      // 恢复热键异常会在后续状态刷新中反映
    });
  }, []);

  const commitHotkey = useCallback(
    async (next: string) => {
      setSaving(true);
      setLocalError(null);
      try {
        await onCommit(next);
      } catch (err) {
        setLocalError(String(err));
      } finally {
        setSaving(false);
      }
    },
    [onCommit],
  );

  useEffect(() => {
    if (!recording) return;

    let cancelled = false;
    skipResumeRef.current = false;
    pausedRef.current = true;
    setHeldMods([]);
    setLocalError(null);

    void api.setHotkeyPaused(true).catch(() => {
      if (!cancelled) pausedRef.current = false;
    });

    const handleKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();

      if (e.repeat) return;

      if (
        (e.code === "Escape" || e.key === "Escape") &&
        !e.ctrlKey &&
        !e.altKey &&
        !e.shiftKey
      ) {
        setRecording(false);
        return;
      }

      const { hotkey, isModifierOnly } = keyboardEventToHotkey(e);
      if (isModifierOnly) {
        setHeldMods(extractEventModifiers(e));
        return;
      }

      if (!hotkey) {
        setLocalError("暂不支持该按键，请换用其他单键或组合键");
        return;
      }

      skipResumeRef.current = true;
      pausedRef.current = false;
      setHeldMods([]);
      setRecording(false);
      void commitHotkey(hotkey);
    };

    const handleKeyUp = (e: KeyboardEvent) => {
      setHeldMods(extractEventModifiers(e));
    };

    const handlePointerDown = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setRecording(false);
      }
    };

    const handleBlur = () => {
      setRecording(false);
    };

    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("keyup", handleKeyUp, true);
    window.addEventListener("mousedown", handlePointerDown);
    window.addEventListener("blur", handleBlur);

    return () => {
      cancelled = true;
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("keyup", handleKeyUp, true);
      window.removeEventListener("mousedown", handlePointerDown);
      window.removeEventListener("blur", handleBlur);
      setHeldMods([]);
      if (!skipResumeRef.current) {
        resumeGlobalHotkey();
      }
    };
  }, [recording, commitHotkey, resumeGlobalHotkey]);

  useEffect(() => {
    setLocalError(null);
  }, [value]);

  const handleSelectPreset = (presetValue: string) => {
    if (saving) return;
    if (presetValue === value && active && !error) {
      setLocalError(null);
      setRecording(false);
      return;
    }
    skipResumeRef.current = true;
    pausedRef.current = false;
    setRecording(false);
    void commitHotkey(presetValue);
  };

  const displayError = localError ?? error ?? null;
  const riskHint = getHotkeyRiskHint(value);

  const buttonText = recording
    ? heldMods.length > 0
      ? `${heldMods.join(" + ")} + ...`
      : "按下任意键..."
    : saving
      ? "应用中..."
      : formatHotkeyVerboseLabel(value);

  return (
    <div ref={rootRef} className="relative">
      <button
        type="button"
        disabled={saving}
        onClick={() => setRecording((v) => !v)}
        className={`flex h-9 w-full items-center justify-between gap-2 rounded-lg border px-3 text-compact font-medium tabular-nums transition-[border-color,background-color,color] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] disabled:cursor-wait disabled:opacity-65 ${
          recording
            ? "border-[var(--color-brass)] bg-[var(--color-brass-wash)] text-[var(--color-brass-bright)]"
            : displayError
              ? "border-[var(--color-amber)]/60 bg-[var(--color-canvas)] text-[var(--color-amber)] hover:border-[var(--color-amber)]"
              : "border-[var(--color-line-subtle)] bg-[var(--color-canvas)] text-[var(--color-ink)] hover:border-[var(--color-line-strong)]"
        }`}
      >
        <span className="flex min-w-0 items-center gap-2">
          <Keyboard
            className={`h-3.5 w-3.5 shrink-0 ${
              recording ? "text-[var(--color-brass-bright)]" : "text-[var(--color-brass)]"
            }`}
          />
          <span className="truncate">{buttonText}</span>
        </span>
        {!recording && !saving && (
          <span className="shrink-0 text-compact text-[var(--color-ink-muted)]">更改</span>
        )}
      </button>

      {recording && (
        <div
          role="dialog"
          aria-label="快捷键预设与提示"
          className="absolute top-[calc(100%+6px)] left-0 z-40 w-72 rounded-xl border border-[var(--color-line-strong)] bg-[var(--color-elevated)] p-3 shadow-[0_18px_40px_rgba(0,0,0,0.72)]"
        >
          <div className="text-compact text-[var(--color-ink-secondary)]">
            直接按键录制，按 Esc 取消，或快捷选用：
          </div>
          <div className="mt-2.5 grid grid-cols-4 overflow-hidden rounded-lg border border-[var(--color-line-subtle)] bg-[var(--color-canvas)]">
            {PRESET_HOTKEYS.map((preset, idx) => {
              const isCurrent = value === preset.value;
              return (
                <button
                  key={preset.value}
                  type="button"
                  title={preset.title}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => handleSelectPreset(preset.value)}
                  className={`py-1.5 text-center text-compact font-medium tabular-nums transition-[color,background-color] duration-150 ${
                    idx > 0 ? "border-l border-[var(--color-line-subtle)]" : ""
                  } ${
                    isCurrent
                      ? "bg-[var(--color-brass-wash)] text-[var(--color-brass-bright)]"
                      : "text-[var(--color-ink-secondary)] hover:bg-[var(--color-surface)] hover:text-[var(--color-ink)]"
                  }`}
                >
                  {preset.label}
                </button>
              );
            })}
          </div>

          {riskHint ? (
            <p className="mt-2.5 text-compact text-[var(--color-amber)]">{riskHint}</p>
          ) : (
            <p className="mt-2.5 text-compact text-[var(--color-ink-muted)]">
              仅在游戏窗口处于前台时生效，切出游戏自动释放按键。
            </p>
          )}
        </div>
      )}

      {displayError && !recording && (
        <div className="mt-1.5 flex items-center gap-1.5 text-compact text-[var(--color-amber)]">
          <AlertCircle className="h-3.5 w-3.5 shrink-0" />
          <span className="truncate" title={displayError}>
            {displayError}
          </span>
        </div>
      )}
    </div>
  );
}
