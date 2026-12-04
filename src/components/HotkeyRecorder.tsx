import { useEffect, useState } from "react";
import { Keyboard, RotateCcw } from "lucide-react";

interface HotkeyRecorderProps {
  value: string;
  onChange: (next: string) => void;
}

const MODIFIER_KEYS = new Set(["Control", "Shift", "Alt", "Meta"]);

function normalizeKey(e: KeyboardEvent): string | null {
  if (MODIFIER_KEYS.has(e.key)) return null;

  const code = e.code;
  if (code.startsWith("Key") && code.length === 4) {
    return code.slice(3).toUpperCase();
  }
  if (code.startsWith("Digit") && code.length === 6) {
    return code.slice(5);
  }
  if (/^F([1-9]|1[0-2])$/.test(code)) {
    return code;
  }
  const specialMap: Record<string, string> = {
    Backquote: "Backquote",
    Tab: "Tab",
    Space: "Space",
    Minus: "Minus",
    Equal: "Equal",
    BracketLeft: "BracketLeft",
    BracketRight: "BracketRight",
    Semicolon: "Semicolon",
    Quote: "Quote",
    Comma: "Comma",
    Period: "Period",
    Slash: "Slash",
    Insert: "Insert",
    Home: "Home",
    PageUp: "PageUp",
    PageDown: "PageDown",
    End: "End",
  };
  return specialMap[code] ?? null;
}

export function HotkeyRecorder({ value, onChange }: HotkeyRecorderProps) {
  const [recording, setRecording] = useState(false);

  useEffect(() => {
    if (!recording) return;

    const handleKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();

      if (e.key === "Escape") {
        setRecording(false);
        return;
      }

      const mainKey = normalizeKey(e);
      if (!mainKey) return;

      const parts: string[] = [];
      if (e.ctrlKey) parts.push("Ctrl");
      if (e.altKey) parts.push("Alt");
      if (e.shiftKey) parts.push("Shift");

      // 非功能键建议带修饰键，防止误拦截游戏内 D/F/Q/W/E/R 等常用按键
      const isFunctionKey = /^F([1-9]|1[0-2])$/.test(mainKey);
      if (!isFunctionKey && parts.length === 0) {
        return;
      }

      parts.push(mainKey);
      onChange(parts.join("+"));
      setRecording(false);
    };

    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [recording, onChange]);

  return (
    <div className="flex items-center gap-2">
      <button
        type="button"
        onClick={() => setRecording((v) => !v)}
        className={`flex items-center gap-2 rounded-lg border px-3.5 py-2 text-sm font-mono transition ${
          recording
            ? "border-cyan-400 bg-cyan-500/15 text-cyan-200 shadow-[0_0_0_2px_rgba(34,211,238,0.2)]"
            : "border-slate-700 bg-slate-900/90 text-slate-100 hover:border-slate-500"
        }`}
      >
        <Keyboard className="h-4 w-4 text-cyan-400" />
        <span>{recording ? "请按下组合键（或 F1~F12，Esc 取消）..." : value}</span>
      </button>
      <button
        type="button"
        title="恢复默认 Alt+Q"
        onClick={() => {
          setRecording(false);
          onChange("Alt+Q");
        }}
        className="rounded-lg border border-slate-700/80 bg-slate-900/70 p-2 text-slate-400 transition hover:border-slate-600 hover:text-slate-200"
      >
        <RotateCcw className="h-4 w-4" />
      </button>
    </div>
  );
}
