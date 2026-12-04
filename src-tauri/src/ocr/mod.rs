pub mod matcher;

#[cfg(not(windows))]
use image::RgbaImage;
use thiserror::Error;

use crate::ocr::matcher::is_cjk;

#[derive(Debug, Error)]
pub enum OcrError {
    #[error("未找到可用的 Windows 简体中文 OCR 语言包（请在系统设置中安装“中文(简体)”语言功能）")]
    LanguagePackMissing,
    #[error("Windows OCR 引擎错误: {0}")]
    Engine(String),
}

#[derive(Debug, Clone)]
pub struct OcrStatus {
    pub available: bool,
    pub language_tag: String,
    pub available_languages: Vec<String>,
}

/// 合并 Windows OCR 在中文字符间自动插入的多余空格，保留英文/罗马数字间的必要语义
pub fn collapse_cjk_spaces(text: &str) -> String {
    let chars: Vec<char> = text.trim().chars().collect();
    let mut out = String::with_capacity(text.len());

    for (i, &ch) in chars.iter().enumerate() {
        if ch.is_whitespace() {
            let prev = if i > 0 { Some(chars[i - 1]) } else { None };
            let next = chars.get(i + 1).copied();
            let prev_cjk = prev.map(is_cjk).unwrap_or(false);
            let next_cjk = next.map(is_cjk).unwrap_or(false);
            if prev_cjk || next_cjk {
                continue;
            }
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
        } else {
            out.push(ch);
        }
    }

    out.trim().to_string()
}

#[cfg(windows)]
mod win {
    use image::RgbaImage;
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Security::Cryptography::CryptographicBuffer;

    use super::{collapse_cjk_spaces, OcrError, OcrStatus};

    pub struct OcrSession {
        engine: OcrEngine,
    }

    impl OcrSession {
        pub fn new_zh() -> Result<Self, OcrError> {
            let engine = create_zh_engine()?;
            Ok(Self { engine })
        }

        pub fn recognize(&self, image: &RgbaImage) -> Result<String, OcrError> {
            let (width, height) = image.dimensions();
            if width == 0 || height == 0 {
                return Ok(String::new());
            }

            // RGBA -> BGRA8
            let mut bgra = image.as_raw().clone();
            for px in bgra.chunks_exact_mut(4) {
                px.swap(0, 2);
            }

            let buffer = CryptographicBuffer::CreateFromByteArray(&bgra)
                .map_err(|e| OcrError::Engine(format!("创建 IBuffer 失败: {e}")))?;

            let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
                &buffer,
                BitmapPixelFormat::Bgra8,
                width as i32,
                height as i32,
            )
            .map_err(|e| OcrError::Engine(format!("创建 SoftwareBitmap 失败: {e}")))?;

            let async_op = self
                .engine
                .RecognizeAsync(&bitmap)
                .map_err(|e| OcrError::Engine(format!("启动 OCR 识别失败: {e}")))?;

            let result = async_op
                .get()
                .map_err(|e| OcrError::Engine(format!("等待 OCR 结果失败: {e}")))?;

            let raw_text = result
                .Text()
                .map_err(|e| OcrError::Engine(format!("读取 OCR 文本失败: {e}")))?
                .to_string_lossy();

            Ok(collapse_cjk_spaces(&raw_text))
        }
    }

    pub fn check_ocr_status() -> OcrStatus {
        let langs = list_available_languages();
        if let Some(tag) = pick_zh_hans_tag(&langs) {
            return OcrStatus {
                available: true,
                language_tag: tag,
                available_languages: langs,
            };
        }

        if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
            if let Ok(lang) = engine.RecognizerLanguage() {
                if let Ok(tag) = lang.LanguageTag() {
                    let tag_str = tag.to_string_lossy();
                    if tag_str.to_ascii_lowercase().starts_with("zh") {
                        return OcrStatus {
                            available: true,
                            language_tag: tag_str,
                            available_languages: langs,
                        };
                    }
                }
            }
        }

        OcrStatus {
            available: false,
            language_tag: String::new(),
            available_languages: langs,
        }
    }

    fn list_available_languages() -> Vec<String> {
        let Ok(list) = OcrEngine::AvailableRecognizerLanguages() else {
            return Vec::new();
        };
        let Ok(size) = list.Size() else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(size as usize);
        for idx in 0..size {
            if let Ok(lang) = list.GetAt(idx) {
                if let Ok(tag) = lang.LanguageTag() {
                    out.push(tag.to_string_lossy());
                }
            }
        }
        out
    }

    fn pick_zh_hans_tag(langs: &[String]) -> Option<String> {
        let preferred = ["zh-hans-cn", "zh-cn", "zh-hans", "zh-sg"];
        for target in preferred {
            if let Some(found) = langs
                .iter()
                .find(|l| l.to_ascii_lowercase() == target)
            {
                return Some(found.clone());
            }
        }
        langs
            .iter()
            .find(|l| l.to_ascii_lowercase().starts_with("zh-hans"))
            .cloned()
            .or_else(|| {
                langs
                    .iter()
                    .find(|l| l.to_ascii_lowercase().starts_with("zh"))
                    .cloned()
            })
    }

    fn create_zh_engine() -> Result<OcrEngine, OcrError> {
        let langs = list_available_languages();
        if let Some(tag) = pick_zh_hans_tag(&langs) {
            let lang = Language::CreateLanguage(&HSTRING::from(tag.as_str()))
                .map_err(|e| OcrError::Engine(e.to_string()))?;
            return OcrEngine::TryCreateFromLanguage(&lang)
                .map_err(|e| OcrError::Engine(e.to_string()));
        }

        if let Ok(lang) = Language::CreateLanguage(&HSTRING::from("zh-Hans-CN")) {
            if OcrEngine::IsLanguageSupported(&lang).unwrap_or(false) {
                if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                    return Ok(engine);
                }
            }
        }

        Err(OcrError::LanguagePackMissing)
    }
}

#[cfg(windows)]
pub use win::{check_ocr_status, OcrSession};

#[cfg(not(windows))]
pub struct OcrSession;

#[cfg(not(windows))]
impl OcrSession {
    pub fn new_zh() -> Result<Self, OcrError> {
        Err(OcrError::Engine("Windows OCR 仅支持 Windows 平台".into()))
    }

    pub fn recognize(&self, _image: &RgbaImage) -> Result<String, OcrError> {
        Err(OcrError::Engine("Windows OCR 仅支持 Windows 平台".into()))
    }
}

#[cfg(not(windows))]
pub fn check_ocr_status() -> OcrStatus {
    OcrStatus {
        available: false,
        language_tag: String::new(),
        available_languages: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapses_cjk_spaces_cleanly() {
        assert_eq!(collapse_cjk_spaces("巨 大 伙 伴 III"), "巨大伙伴III");
        assert_eq!(collapse_cjk_spaces("连 串 打 击"), "连串打击");
        assert_eq!(collapse_cjk_spaces("D 个 痛 快 I"), "D个痛快I");
    }
}
