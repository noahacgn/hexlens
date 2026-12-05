import { useCallback, useEffect, useRef, useState } from "react";
import { AlertCircle, CheckCircle2, Info, Keyboard, RotateCcw } from "lucide-react";
import { api } from "../lib/api";
import {
  DEFAULT_HOTKEY,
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

    // 录制期间先暂停后端全局热键，防止当前已绑定按键抢占录制事件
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
        setLocalError("暂不支持该按键，请换一个单键（如 `、F3、小键盘）或组合键");
        return;
      }

      // 将由 onCommit -> update_hotkey 直接完成注册并取消暂停，避免 cleanup 竞态重注册旧热键
      skipResumeRef.current = true;
      pausedRef.current = false;
      setHeldMods([]);
      setRecording(false);
      void commitHotkey(hotkey);
    };

    const handleKeyUp = (e: KeyboardEvent) => {
      setHeldMods(extractEventModifiers(e));
    };

    const handleBlur = () => {
      setRecording(false);
    };

    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("keyup", handleKeyUp, true);
    window.addEventListener("blur", handleBlur);

    return () => {
      cancelled = true;
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("keyup", handleKeyUp, true);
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
    if (presetValue === value && active && !error && !recording) {
      setLocalError(null);
      return;
    }
    if (recording) {
      skipResumeRef.current = true;
      pausedRef.current = false;
      setRecording(false);
    }
    void commitHotkey(presetValue);
  };

  const riskHint = getHotkeyRiskHint(value);
  const displayError = localError ?? error ?? null;

  const buttonText = recording
    ? heldMods.length > 0
      ? `${heldMods.join(" + ")} + 请按主键...`
      : "请按下任意单键或组合键（Esc 取消）..."
    : saving
      ? "正在应用快捷键..."
      : formatHotkeyVerboseLabel(value);

  return (
    <div className="space-y-2.5">
      <div className="flex items-center gap-2">
        <button
          type="button"
          disabled={saving}
          onClick={() => setRecording((v) => !v)}
          className={`flex min-w-[230px] items-center justify-between gap-3 rounded-xl border px-3.5 py-2 text-sm font-mono transition disabled:cursor-wait disabled:opacity-70 ${
            recording
              ? "border-cyan-400 bg-cyan-500/15 text-cyan-200 shadow-[0_0_0_2px_rgba(34,211,238,0.2)]"
              : displayError
                ? "border-amber-500/60 bg-slate-900/90 text-amber-100 hover:border-amber-400"
                : "border-slate-700 bg-slate-900/90 text-slate-100 hover:border-cyan-500/60"
          }`}
        >
          <span className="flex items-center gap-2 truncate">
            <Keyboard
              className={`h-4 w-4 shrink-0 ${
                recording ? "animate-pulse text-cyan-300" : "text-cyan-400"
              }`}
            />
            <span className="truncate">{buttonText}</span>
          </span>
          {!recording && !saving && (
            <span className="shrink-0 text-[11px] font-sans text-slate-400">
              点击录制
            </span>
          )}
        </button>

        <button
          type="button"
          disabled={saving || (value === DEFAULT_HOTKEY && active && !displayError)}
          title={`恢复默认 ${DEFAULT_HOTKEY}`}
          onClick={() => handleSelectPreset(DEFAULT_HOTKEY)}
          className="rounded-xl border border-slate-700/80 bg-slate-900/70 p-2 text-slate-400 transition hover:border-slate-600 hover:text-slate-200 disabled:cursor-not-allowed disabled:opacity-40"
        >
          <RotateCcw className="h-4 w-4" />
        </button>
      </div>

      {/* Quick preset chips */}
      <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
        <span className="text-slate-500">常用预设：</span>
        {PRESET_HOTKEYS.map((preset) => {
          const isCurrent = value === preset.value;
          return (
            <button
              key={preset.value}
              type="button"
              disabled={saving}
              title={preset.title}
              onClick={() => handleSelectPreset(preset.value)}
              className={`rounded-md border px-2 py-0.5 font-mono transition disabled:opacity-50 ${
                isCurrent
                  ? "border-cyan-400/60 bg-cyan-500/15 text-cyan-200"
                  : "border-slate-800 bg-slate-900/70 text-slate-400 hover:border-slate-600 hover:text-slate-200"
              }`}
            >
              {preset.label}
            </button>
          );
        })}
        {active && !displayError && !recording && (
          <span className="ml-1 inline-flex items-center gap-1 text-emerald-400/90">
            <CheckCircle2 className="h-3 w-3" />
            已生效
          </span>
        )}
      </div>

      {displayError && (
        <div className="flex items-start gap-1.5 rounded-lg border border-amber-500/35 bg-amber-500/10 px-2.5 py-2 text-[11px] leading-relaxed text-amber-200">
          <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-amber-400" />
          <span>{displayError}</span>
        </div>
      )}

      {!displayError && riskHint && (
        <div
          className={`flex items-start gap-1.5 rounded-lg border px-2.5 py-2 text-[11px] leading-relaxed ${
            riskHint.level === "warn"
              ? "border-amber-500/30 bg-amber-500/8 text-amber-200/90"
              : "border-slate-800 bg-slate-950/60 text-slate-400"
          }`}
        >
          <Info
            className={`mt-0.5 h-3.5 w-3.5 shrink-0 ${
              riskHint.level === "warn" ? "text-amber-400" : "text-cyan-400/80"
            }`}
          />
          <span>{riskHint.text}</span>
        </div>
      )}
    </div>
  );
}
