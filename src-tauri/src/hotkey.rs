use std::str::FromStr;

use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};

pub const DEFAULT_HOTKEY: &str = "Backquote";

/// 解析并规范化快捷键字符串（兼容单键如 `` ` `` / `Backquote` / `F3` 及组合键如 `Alt+Q`）。
pub fn normalize_hotkey(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("快捷键不能为空".to_string());
    }

    let shortcut = Shortcut::from_str(trimmed)
        .map_err(|_| format!("无法识别的快捷键「{trimmed}」，请重新录制"))?;

    if shortcut.key == Code::Escape && shortcut.mods.is_empty() {
        return Err("不支持单独使用 Esc 作为全局快捷键".to_string());
    }

    // global-hotkey 0.8.0 在 Windows 下将 NumpadEqual 误映射到 VK_E，避免误绑字母 E
    if shortcut.key == Code::NumpadEqual {
        return Err("暂不支持使用小键盘等号作为全局快捷键".to_string());
    }

    Ok(format_canonical_shortcut(&shortcut))
}

/// 将 `Shortcut` 格式化为统一且可被 `global-hotkey` 100% 往返解析的字符串。
pub fn format_canonical_shortcut(shortcut: &Shortcut) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(5);
    if shortcut.mods.contains(Modifiers::CONTROL) {
        parts.push("Ctrl".to_string());
    }
    if shortcut.mods.contains(Modifiers::ALT) {
        parts.push("Alt".to_string());
    }
    if shortcut.mods.contains(Modifiers::SHIFT) {
        parts.push("Shift".to_string());
    }
    if shortcut.mods.intersects(Modifiers::SUPER | Modifiers::META) {
        parts.push("Super".to_string());
    }
    parts.push(canonical_code_name(shortcut.key));
    parts.join("+")
}

fn canonical_code_name(code: Code) -> String {
    let raw = code.to_string();
    if let Some(letter) = raw.strip_prefix("Key") {
        if letter.len() == 1 {
            return letter.to_ascii_uppercase();
        }
    }
    if let Some(digit) = raw.strip_prefix("Digit") {
        if digit.len() == 1 {
            return digit.to_string();
        }
    }
    raw
}

/// 将规范化快捷键字符串转为面向用户的简洁展示文案（如 `Backquote` -> `` ` ``）。
pub fn display_hotkey_label(hotkey: &str) -> String {
    hotkey
        .split('+')
        .map(|part| match part.trim() {
            "Backquote" => "`",
            "Minus" => "-",
            "Equal" => "=",
            "BracketLeft" => "[",
            "BracketRight" => "]",
            "Backslash" => "\\",
            "Semicolon" => ";",
            "Quote" => "'",
            "Comma" => ",",
            "Period" => ".",
            "Slash" => "/",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// 生成更适合界面展示的中文错误文案。
pub fn format_register_error(hotkey: &str, err: &tauri_plugin_global_shortcut::Error) -> String {
    let label = display_hotkey_label(hotkey);
    let raw = err.to_string();
    let lower = raw.to_ascii_lowercase();
    if lower.contains("already registered") || lower.contains("1409") {
        format!("快捷键「{label}」已被系统或其他软件占用，请换一个按键")
    } else if lower.contains("unknown vkcode") || lower.contains("unsupported") {
        format!("当前系统不支持注册快捷键「{label}」: {raw}")
    } else {
        format!("注册全局快捷键「{label}」失败（可能与系统或其他软件冲突）: {raw}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_backquote_and_single_keys() {
        assert_eq!(normalize_hotkey("`").unwrap(), "Backquote");
        assert_eq!(normalize_hotkey("Backquote").unwrap(), "Backquote");
        assert_eq!(normalize_hotkey("backquote").unwrap(), "Backquote");
        assert_eq!(normalize_hotkey("ctrl + `").unwrap(), "Ctrl+Backquote");
        assert_eq!(normalize_hotkey("F3").unwrap(), "F3");
        assert_eq!(normalize_hotkey("f13").unwrap(), "F13");
        assert_eq!(normalize_hotkey("CapsLock").unwrap(), "CapsLock");
        assert_eq!(normalize_hotkey("Numpad0").unwrap(), "Numpad0");
        assert_eq!(normalize_hotkey("NumpadAdd").unwrap(), "NumpadAdd");
        assert_eq!(normalize_hotkey("[").unwrap(), "BracketLeft");
        assert_eq!(normalize_hotkey("q").unwrap(), "Q");
    }

    #[test]
    fn normalizes_modifier_order_and_roundtrips() {
        let cases = [
            ("alt+q", "Alt+Q"),
            ("shift+ctrl+KeyA", "Ctrl+Shift+A"),
            ("Alt+Shift+Digit1", "Alt+Shift+1"),
            ("Backquote", "Backquote"),
            ("Ctrl+Alt+Backquote", "Ctrl+Alt+Backquote"),
            ("Tab", "Tab"),
            ("ArrowUp", "ArrowUp"),
        ];
        for (input, expected) in cases {
            let normalized = normalize_hotkey(input).unwrap();
            assert_eq!(normalized, expected, "input={input}");
            // 规范化后的字符串必须能再次被 global-hotkey 解析
            let reparsed = Shortcut::from_str(&normalized).unwrap();
            assert_eq!(format_canonical_shortcut(&reparsed), expected);
        }
    }

    #[test]
    fn rejects_invalid_or_disallowed_hotkeys() {
        assert!(normalize_hotkey("").is_err());
        assert!(normalize_hotkey("   ").is_err());
        assert!(normalize_hotkey("Escape").is_err());
        assert!(normalize_hotkey("Esc").is_err());
        assert!(normalize_hotkey("NumpadEqual").is_err());
        assert!(normalize_hotkey("Ctrl+Shift").is_err());
        assert!(normalize_hotkey("NotAKey").is_err());
    }
}
