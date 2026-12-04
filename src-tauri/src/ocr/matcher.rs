use crate::models::{AugmentRarity, AugmentRecord};

#[derive(Debug, Clone)]
pub struct MatchCandidate<'a> {
    pub record: &'a AugmentRecord,
    pub confidence: f32,
}

/// 标准化符文文本：去除标点与空格、统一全角符号、纠正常见罗马数字误识
pub fn normalize_augment_text(raw: &str) -> String {
    let mut s = String::with_capacity(raw.len());
    for ch in raw.chars() {
        let mapped = match ch {
            '＋' => '+',
            'Ⅰ' => {
                s.push('I');
                continue;
            }
            'Ⅱ' => {
                s.push_str("II");
                continue;
            }
            'Ⅲ' => {
                s.push_str("III");
                continue;
            }
            'Ａ'..='Ｚ' => char::from_u32(ch as u32 - 0xFF21 + 'A' as u32).unwrap_or(ch),
            'ａ'..='ｚ' => char::from_u32(ch as u32 - 0xFF41 + 'A' as u32).unwrap_or(ch),
            '０'..='９' => char::from_u32(ch as u32 - 0xFF10 + '0' as u32).unwrap_or(ch),
            _ => ch,
        };

        if mapped.is_ascii_alphanumeric() || mapped == '+' || is_cjk(mapped) {
            s.push(mapped.to_ascii_uppercase());
        }
    }

    // 处理末尾常见罗马数字 OCR 错识（例如“巨大伙伴川” -> “巨大伙伴III”）
    if let Some(prefix) = s.strip_suffix('川') {
        if !prefix.is_empty() {
            return format!("{prefix}III");
        }
    }
    if let Some(prefix) = s.strip_suffix("111") {
        if !prefix.is_empty() {
            return format!("{prefix}III");
        }
    }
    if let Some(prefix) = s.strip_suffix("11") {
        if !prefix.is_empty() {
            return format!("{prefix}II");
        }
    }
    if let Some(prefix) = s.strip_suffix("LLL") {
        if !prefix.is_empty() {
            return format!("{prefix}III");
        }
    }
    if let Some(prefix) = s.strip_suffix("LL") {
        if !prefix.is_empty() {
            return format!("{prefix}II");
        }
    }

    s
}

/// 剥离末尾的罗马数字和加号，提取核心基名，用于配合阶位消歧
fn strip_tier_suffix(norm: &str) -> &str {
    for suffix in ["III", "II", "++", "+", "I"] {
        if let Some(base) = norm.strip_suffix(suffix) {
            if base.chars().count() >= 2 {
                return base;
            }
        }
    }
    norm
}

pub fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF)
}

pub fn match_augment<'a>(
    raw_ocr: &str,
    detected_rarity: AugmentRarity,
    records: &'a [AugmentRecord],
) -> Option<MatchCandidate<'a>> {
    let query = normalize_augment_text(raw_ocr);
    if query.is_empty() {
        return None;
    }
    let query_base = strip_tier_suffix(&query);

    let mut best: Option<MatchCandidate<'a>> = None;

    for record in records {
        let mut record_best = 0.0f32;

        for candidate_name in std::iter::once(record.name.as_str())
            .chain(record.aliases.iter().map(String::as_str))
        {
            let target = normalize_augment_text(candidate_name);
            if target.is_empty() {
                continue;
            }
            let target_base = strip_tier_suffix(&target);

            let mut score = if query == target {
                1.0
            } else if query_base == target_base && query_base.chars().count() >= 2 {
                // 主体完全一致但后缀漏识或误识，借助阶位颜色精准消歧
                if detected_rarity != AugmentRarity::Unknown && record.rarity == detected_rarity {
                    0.96
                } else {
                    0.82
                }
            } else {
                let full_sim = normalized_similarity(&query, &target);
                let base_sim = normalized_similarity(query_base, target_base);
                let mut s = full_sim.max(base_sim * 0.94);

                // 若 OCR 多读了前后噪点字符但完整包含候选名，给予适度加分
                if target.chars().count() >= 2 && query.contains(&target) {
                    s = s.max(0.88);
                } else if query.chars().count() >= 3 && target.contains(&query) {
                    s = s.max(0.80);
                }
                s
            };

            // 温和的阶位加权，避免颜色波动覆盖完全正确的文字，但能在同名 I/II/III 之间一锤定音
            if detected_rarity != AugmentRarity::Unknown && record.rarity != AugmentRarity::Unknown {
                if record.rarity == detected_rarity {
                    score = (score + 0.05).min(1.0);
                } else if score < 0.99 {
                    score -= 0.04;
                }
            }

            if score > record_best {
                record_best = score;
            }
        }

        if let Some(ref current) = best {
            if record_best > current.confidence {
                best = Some(MatchCandidate {
                    record,
                    confidence: record_best,
                });
            }
        } else {
            best = Some(MatchCandidate {
                record,
                confidence: record_best,
            });
        }
    }

    best.filter(|m| m.confidence >= 0.48)
}

fn normalized_similarity(a: &str, b: &str) -> f32 {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let max_len = ac.len().max(bc.len());
    if max_len == 0 {
        return 0.0;
    }
    let dist = levenshtein(&ac, &bc);
    let edit_sim = 1.0 - (dist as f32 / max_len as f32);

    // 字符重叠率辅助，提升中文乱序或漏字时的鲁棒性
    let common = ac.iter().filter(|c| bc.contains(c)).count();
    let overlap_sim = (2.0 * common as f32) / (ac.len() + bc.len()) as f32;

    edit_sim * 0.75 + overlap_sim * 0.25
}

fn levenshtein(a: &[char], b: &[char]) -> usize {
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];

    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1)
                .min(curr[j] + 1)
                .min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_records() -> Vec<AugmentRecord> {
        vec![
            AugmentRecord {
                api_name: "DA_BigFriend1".into(),
                name: "巨大伙伴 I".into(),
                aliases: vec![],
                tier: "B".into(),
                rarity: AugmentRarity::Silver,
                tags: vec!["combat".into()],
                rounds: vec!["2-1".into()],
                description: String::new(),
                icon_url: String::new(),
            },
            AugmentRecord {
                api_name: "DA_BigFriend3".into(),
                name: "巨大伙伴 III".into(),
                aliases: vec![],
                tier: "S".into(),
                rarity: AugmentRarity::Prismatic,
                tags: vec!["combat".into()],
                rounds: vec!["3-2".into()],
                description: String::new(),
                icon_url: String::new(),
            },
            AugmentRecord {
                api_name: "DA_Flexible".into(),
                name: "灵活摇摆".into(),
                aliases: vec!["灵活".into()],
                tier: "A".into(),
                rarity: AugmentRarity::Prismatic,
                tags: vec!["trait".into()],
                rounds: vec!["2-1".into()],
                description: String::new(),
                icon_url: String::new(),
            },
        ]
    }

    #[test]
    fn roman_numeral_chuan_normalization() {
        assert_eq!(normalize_augment_text("巨 大 伙 伴 川"), "巨大伙伴III");
        assert_eq!(normalize_augment_text("来个好伙计！"), "来个好伙计");
    }

    #[test]
    fn disambiguates_roman_tiers_with_rarity() {
        let records = sample_records();
        let m = match_augment("巨大伙伴", AugmentRarity::Prismatic, &records).unwrap();
        assert_eq!(m.record.name, "巨大伙伴 III");
        assert_eq!(m.record.tier, "S");

        let m2 = match_augment("巨大伙伴", AugmentRarity::Silver, &records).unwrap();
        assert_eq!(m2.record.name, "巨大伙伴 I");
    }

    #[test]
    fn matches_tencent_alias() {
        let records = sample_records();
        let m = match_augment("灵活", AugmentRarity::Unknown, &records).unwrap();
        assert_eq!(m.record.api_name, "DA_Flexible");
    }
}
