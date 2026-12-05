export const DEFAULT_HOTKEY = "Alt+Q";

export interface HotkeyPreset {
  value: string;
  label: string;
  title: string;
}

export const PRESET_HOTKEYS: HotkeyPreset[] = [
  {
    value: "Backquote",
    label: "`",
    title: "Esc 下方波浪键 / 反引号，左手单键一键触发",
  },
  {
    value: "Alt+Q",
    label: "Alt+Q",
    title: "默认组合键，不影响正常打字",
  },
  {
    value: "F3",
    label: "F3",
    title: "单键功能键，避开国服阵容助手 F2",
  },
  {
    value: "F4",
    label: "F4",
    title: "单键功能键",
  },
];

const MODIFIER_KEYS = new Set(["Control", "Shift", "Alt", "Meta"]);
const MODIFIER_CODES = new Set([
  "ControlLeft",
  "ControlRight",
  "ShiftLeft",
  "ShiftRight",
  "AltLeft",
  "AltRight",
  "MetaLeft",
  "MetaRight",
]);

const SPECIAL_CODE_MAP: Record<string, string> = {
  Backquote: "Backquote",
  Minus: "Minus",
  Equal: "Equal",
  BracketLeft: "BracketLeft",
  BracketRight: "BracketRight",
  Backslash: "Backslash",
  Semicolon: "Semicolon",
  Quote: "Quote",
  Comma: "Comma",
  Period: "Period",
  Slash: "Slash",
  Tab: "Tab",
  Space: "Space",
  Enter: "Enter",
  Backspace: "Backspace",
  CapsLock: "CapsLock",
  Insert: "Insert",
  Delete: "Delete",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  Pause: "Pause",
  PrintScreen: "PrintScreen",
  ScrollLock: "ScrollLock",
  ArrowUp: "ArrowUp",
  ArrowDown: "ArrowDown",
  ArrowLeft: "ArrowLeft",
  ArrowRight: "ArrowRight",
  Numpad0: "Numpad0",
  Numpad1: "Numpad1",
  Numpad2: "Numpad2",
  Numpad3: "Numpad3",
  Numpad4: "Numpad4",
  Numpad5: "Numpad5",
  Numpad6: "Numpad6",
  Numpad7: "Numpad7",
  Numpad8: "Numpad8",
  Numpad9: "Numpad9",
  NumpadAdd: "NumpadAdd",
  NumpadSubtract: "NumpadSubtract",
  NumpadMultiply: "NumpadMultiply",
  NumpadDivide: "NumpadDivide",
  NumpadDecimal: "NumpadDecimal",
};

const COMPACT_TOKEN_LABELS: Record<string, string> = {
  Backquote: "`",
  "`": "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  NumpadAdd: "Num+",
  NumpadSubtract: "Num-",
  NumpadMultiply: "Num*",
  NumpadDivide: "Num/",
  NumpadDecimal: "Num.",
  PrintScreen: "PrtSc",
  ScrollLock: "ScrLk",
};

const KEY_FRIENDLY_NOTES: Record<string, string> = {
  Backquote: "波浪键",
  Space: "空格",
  CapsLock: "大小写锁定",
  Backspace: "退格",
};

const HIGH_RISK_SINGLE_KEYS = new Set([
  "Space",
  "Enter",
  "Backspace",
  "Delete",
]);

const GLOBAL_SINGLE_NOTICE_KEYS = new Set([
  "Backquote",
  "Tab",
  "CapsLock",
  "Minus",
  "Equal",
  "BracketLeft",
  "BracketRight",
  "Backslash",
  "Semicolon",
  "Quote",
  "Comma",
  "Period",
  "Slash",
  "ArrowUp",
  "ArrowDown",
  "ArrowLeft",
  "ArrowRight",
]);

export function isModifierEvent(e: KeyboardEvent): boolean {
  return MODIFIER_CODES.has(e.code) || MODIFIER_KEYS.has(e.key);
}

export function extractEventModifiers(e: KeyboardEvent): string[] {
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  return mods;
}

export function normalizeEventMainKey(e: KeyboardEvent): string | null {
  if (isModifierEvent(e)) return null;

  const code = e.code;
  if (code.startsWith("Key") && code.length === 4) {
    return code.slice(3).toUpperCase();
  }
  if (code.startsWith("Digit") && code.length === 6) {
    return code.slice(5);
  }
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) {
    return code;
  }
  return SPECIAL_CODE_MAP[code] ?? null;
}

export function keyboardEventToHotkey(e: KeyboardEvent): {
  hotkey: string | null;
  isModifierOnly: boolean;
} {
  if (isModifierEvent(e)) {
    return { hotkey: null, isModifierOnly: true };
  }

  const mainKey = normalizeEventMainKey(e);
  if (!mainKey) {
    return { hotkey: null, isModifierOnly: false };
  }

  const parts = extractEventModifiers(e);
  parts.push(mainKey);
  return { hotkey: parts.join("+"), isModifierOnly: false };
}

function formatTokenCompact(token: string): string {
  const trimmed = token.trim();
  if (COMPACT_TOKEN_LABELS[trimmed]) {
    return COMPACT_TOKEN_LABELS[trimmed];
  }
  if (/^Numpad[0-9]$/.test(trimmed)) {
    return `Num${trimmed.slice(6)}`;
  }
  return trimmed;
}

/** 面向徽章与紧凑展示的快捷键文案，例如 `Backquote` -> `` ` ``，`Ctrl+Backquote` -> `` Ctrl+` `` */
export function formatHotkeyLabel(hotkey: string): string {
  if (!hotkey.trim()) return "";
  return hotkey
    .split("+")
    .map(formatTokenCompact)
    .join("+");
}

/** 面向录制按钮与提示文案的友好展示，例如 `Backquote` -> `` ` (波浪键) ``，`Alt+Q` -> `Alt + Q` */
export function formatHotkeyVerboseLabel(hotkey: string): string {
  if (!hotkey.trim()) return "未设置";
  const tokens = hotkey.split("+").map((t) => t.trim()).filter(Boolean);
  const formatted = tokens.map(formatTokenCompact).join(" + ");
  if (tokens.length === 1) {
    const main = tokens[0] === "`" ? "Backquote" : tokens[0];
    const note = KEY_FRIENDLY_NOTES[main];
    if (note) {
      return `${formatted} (${note})`;
    }
  }
  return formatted;
}

export interface HotkeyRiskHint {
  level: "info" | "warn";
  text: string;
}

export function getHotkeyRiskHint(hotkey: string): HotkeyRiskHint | null {
  const tokens = hotkey.split("+").map((t) => t.trim()).filter(Boolean);
  if (tokens.length !== 1) return null;

  const main = tokens[0] === "`" ? "Backquote" : tokens[0];
  const label = formatTokenCompact(main);

  if (main === "F2") {
    return {
      level: "warn",
      text: "F2 可能与国服内置阵容助手冲突，若无法触发建议改用 `、F3 或 Alt+Q。",
    };
  }
  if (main === "F12") {
    return {
      level: "warn",
      text: "Windows 通常保留单键 F12 给系统调试器使用，可能无法注册。",
    };
  }
  if (/^[A-Z0-9]$/.test(main) || HIGH_RISK_SINGLE_KEYS.has(main)) {
    return {
      level: "warn",
      text: `单键「${label}」在程序运行期间会全局拦截该按键，可能影响正常打字或游戏操作；如需避免冲突建议搭配 Alt/Ctrl/Shift，或使用 \`、F3、小键盘等键。`,
    };
  }
  if (GLOBAL_SINGLE_NOTICE_KEYS.has(main)) {
    return {
      level: "info",
      text: `当前为单键触发，HexLens 运行期间会全局占用「${label}」键；临时打字需要输入该键时可切换为组合键或从托盘退出。`,
    };
  }
  return null;
}
