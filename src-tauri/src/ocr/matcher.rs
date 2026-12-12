use crate::models::{AugmentRarity, AugmentRecord, ItemRecord};

#[derive(Debug, Clone)]
pub struct MatchCandidate<'a> {
    pub record: &'a AugmentRecord,
    pub confidence: f32,
}

#[derive(Debug, Clone)]
pub struct ItemMatchCandidate<'a> {
    pub record: &'a ItemRecord,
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

    // 处理末尾常见罗马数字 OCR 错识（例如“巨大伙伴川” -> “巨大伙伴III”，“潘朵拉的装备11+” -> “潘朵拉的装备II+”）
    let (body, plus_suffix) = split_plus_suffix(&s);
    for (typo, replacement) in [
        ("川", "III"),
        ("111", "III"),
        ("11", "II"),
        ("LLL", "III"),
        ("LL", "II"),
    ] {
        if let Some(prefix) = body.strip_suffix(typo) {
            if !prefix.is_empty() {
                return format!("{prefix}{replacement}{plus_suffix}");
            }
        }
    }

    s
}

/// 剥离末尾的回合加号后缀（`++` / `+`），用于与罗马数字阶位后缀区分处理
fn split_plus_suffix(norm: &str) -> (&str, &str) {
    for suffix in ["++", "+"] {
        if let Some(base) = norm.strip_suffix(suffix) {
            if base.chars().count() >= 2 {
                return (base, suffix);
            }
        }
    }
    (norm, "")
}

/// 将标准化后的符文名拆分为 `(核心词干, 罗马数字阶位后缀, 回合加号后缀)`
/// 例如："潘朵拉的装备II+" -> ("潘朵拉的装备", "II", "+")
fn split_suffixes(norm: &str) -> (&str, &str, &str) {
    let (without_plus, plus) = split_plus_suffix(norm);
    for roman in ["III", "II", "I"] {
        if let Some(stem) = without_plus.strip_suffix(roman) {
            if stem.chars().count() >= 2 {
                return (stem, roman, plus);
            }
        }
    }
    (without_plus, "", plus)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RarityMatch {
    Exact,
    Unknown,
    Mismatch,
}

fn classify_rarity(detected: AugmentRarity, record: AugmentRarity) -> RarityMatch {
    if detected == AugmentRarity::Unknown || record == AugmentRarity::Unknown {
        RarityMatch::Unknown
    } else if detected == record {
        RarityMatch::Exact
    } else {
        RarityMatch::Mismatch
    }
}

fn score_candidate(query: &str, target: &str, rarity_match: RarityMatch) -> f32 {
    if query == target {
        return match rarity_match {
            RarityMatch::Exact => 1.00,
            RarityMatch::Unknown => 0.98,
            RarityMatch::Mismatch => 0.93,
        };
    }

    let (q_stem, q_roman, q_plus) = split_suffixes(query);
    let (t_stem, t_roman, t_plus) = split_suffixes(target);

    if q_stem == t_stem && q_stem.chars().count() >= 2 {
        if q_plus == t_plus {
            // 仅罗马数字不同（I / II / III 对应不同阶位），OCR 漏识后缀时可由图标颜色精准消歧；
            // 若 OCR 已显式读出罗马数字，则压低得分避免颜色波动覆盖已识别的正确后缀。
            return if q_roman.is_empty() {
                match rarity_match {
                    RarityMatch::Exact => 0.95,
                    RarityMatch::Unknown => 0.86,
                    RarityMatch::Mismatch => 0.78,
                }
            } else {
                match rarity_match {
                    RarityMatch::Exact => 0.89,
                    RarityMatch::Unknown => 0.82,
                    RarityMatch::Mismatch => 0.74,
                }
            };
        }

        // `+` / `++` 代表同阶位下的不同出场回合版本（2-1 / 3-2 / 4-2），
        // 颜色无法区分，且得分必须严格低于精确匹配与 0.90 提前结束阈值。
        let plus_penalty = if q_plus.len().abs_diff(t_plus.len()) >= 2 {
            0.03
        } else {
            0.0
        };

        let base = if q_roman == t_roman {
            match rarity_match {
                RarityMatch::Exact => 0.88,
                RarityMatch::Unknown => 0.85,
                RarityMatch::Mismatch => 0.80,
            }
        } else {
            match rarity_match {
                RarityMatch::Exact => 0.84,
                RarityMatch::Unknown => 0.78,
                RarityMatch::Mismatch => 0.72,
            }
        };
        return base - plus_penalty;
    }

    let full_sim = normalized_similarity(query, target);
    let stem_sim = normalized_similarity(q_stem, t_stem);
    let stem_weight = if q_plus == t_plus { 0.94 } else { 0.90 };
    let mut s = full_sim.max(stem_sim * stem_weight);

    // 若 OCR 多读了前后噪点字符但完整包含候选名，按覆盖率给予适度加分（避免不同长度候选打平）
    let q_len = query.chars().count();
    let t_len = target.chars().count();
    if t_len >= 2 && query.contains(target) {
        let coverage = (t_len as f32 / q_len.max(1) as f32).clamp(0.0, 1.0);
        s = s.max(0.76 + 0.14 * coverage);
    } else if q_len >= 3 && target.contains(query) {
        let coverage = (q_len as f32 / t_len.max(1) as f32).clamp(0.0, 1.0);
        s = s.max(0.72 + 0.10 * coverage);
    }

    match rarity_match {
        RarityMatch::Exact => (s + 0.035).min(0.92),
        RarityMatch::Unknown => s.min(0.90),
        RarityMatch::Mismatch => (s - 0.04).clamp(0.0, 0.88),
    }
}

pub fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF)
}

/// 标准化强化符文描述文本：剔除成对 HTML 标签（如 `<br>`）与标点空白，仅保留中文与字母数字。
/// 排除 `丨`（U+4E28，TFT 字体中的数字 `1` 常被 Windows OCR 误识为该竖线符号）。
pub fn normalize_description_text(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '<' {
            if let Some(close_rel) = chars[i + 1..]
                .iter()
                .take(24)
                .position(|&c| c == '>' || c == '<')
            {
                if chars[i + 1 + close_rel] == '>' {
                    i += close_rel + 2;
                    continue;
                }
            }
            i += 1;
            continue;
        }

        let mapped = match ch {
            'Ａ'..='Ｚ' => char::from_u32(ch as u32 - 0xFF21 + 'A' as u32).unwrap_or(ch),
            'ａ'..='ｚ' => char::from_u32(ch as u32 - 0xFF41 + 'A' as u32).unwrap_or(ch),
            '０'..='９' => char::from_u32(ch as u32 - 0xFF10 + '0' as u32).unwrap_or(ch),
            _ => ch,
        };

        if mapped.is_ascii_alphanumeric() || (is_cjk(mapped) && mapped != '丨') {
            out.push(mapped.to_ascii_uppercase());
        }
        i += 1;
    }
    out
}

/// 基于卡片正文描述的兜底匹配（仅在标题多通道 OCR 均未达到高置信度时触发）。
/// 使用线性单调阶位评分，保留细微数值差异（如 `2费` vs `3费`）的区分能力。
pub fn match_augment_by_description<'a>(
    raw_ocr: &str,
    detected_rarity: AugmentRarity,
    records: &'a [AugmentRecord],
) -> Option<MatchCandidate<'a>> {
    let query = normalize_description_text(raw_ocr);
    let q_len = query.chars().count();
    if q_len < 6 {
        return None;
    }

    let mut best: Option<MatchCandidate<'a>> = None;

    for record in records {
        let target = normalize_description_text(&record.description);
        let t_len = target.chars().count();
        if t_len < 6 {
            continue;
        }

        let mut sim = normalized_similarity(&query, &target);
        if q_len >= 12 && t_len > q_len + 6 {
            let prefix: String = target.chars().take(q_len).collect();
            sim = sim.max(normalized_similarity(&query, &prefix) * 0.92);
        }

        let rarity_match = classify_rarity(detected_rarity, record.rarity);
        let score = match rarity_match {
            RarityMatch::Exact => sim * 0.90 + 0.04,
            RarityMatch::Unknown => sim * 0.90,
            RarityMatch::Mismatch => (sim * 0.85 - 0.06).max(0.0),
        };

        if let Some(ref current) = best {
            if score > current.confidence {
                best = Some(MatchCandidate {
                    record,
                    confidence: score,
                });
            }
        } else {
            best = Some(MatchCandidate {
                record,
                confidence: score,
            });
        }
    }

    best.filter(|m| m.confidence >= 0.65)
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

    let mut best: Option<MatchCandidate<'a>> = None;

    for record in records {
        let rarity_match = classify_rarity(detected_rarity, record.rarity);
        let mut record_best = 0.0f32;

        for candidate_name in std::iter::once(record.name.as_str())
            .chain(record.aliases.iter().map(String::as_str))
        {
            let target = normalize_augment_text(candidate_name);
            if target.is_empty() {
                continue;
            }
            let score = score_candidate(&query, &target, rarity_match);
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

/// 标准化装备名称文本：去除空白、括号与标点，统一全角字母数字
pub fn normalize_item_text(raw: &str) -> String {
    let mut s = String::with_capacity(raw.len());
    for ch in raw.chars() {
        let mapped = match ch {
            'Ａ'..='Ｚ' => char::from_u32(ch as u32 - 0xFF21 + 'A' as u32).unwrap_or(ch),
            'ａ'..='ｚ' => char::from_u32(ch as u32 - 0xFF41 + 'A' as u32).unwrap_or(ch),
            '０'..='９' => char::from_u32(ch as u32 - 0xFF10 + '0' as u32).unwrap_or(ch),
            _ => ch,
        };
        if mapped.is_ascii_alphanumeric() || is_cjk(mapped) {
            s.push(mapped.to_ascii_uppercase());
        }
    }
    s
}

fn split_radiant_prefix(norm: &str) -> (bool, &str) {
    for prefix in ["光明版", "棱彩版"] {
        if let Some(rest) = norm.strip_prefix(prefix) {
            if rest.chars().count() >= 2 {
                return (true, rest);
            }
        }
    }
    (false, norm)
}

fn score_item_candidate(query: &str, target: &str) -> f32 {
    if query == target {
        return 1.0;
    }

    let (q_rad, q_base) = split_radiant_prefix(query);
    let (t_rad, t_base) = split_radiant_prefix(target);

    // 防止普通装备与光明版装备互相误匹配（如“饮血剑”不应被“光明版饮血剑”或反之通过包含关系高分抢占）
    let radiant_mismatch = q_rad != t_rad;

    let mut s = normalized_similarity(query, target);
    if !radiant_mismatch {
        let base_sim = normalized_similarity(q_base, t_base);
        s = s.max(base_sim * 0.96);

        let q_len = query.chars().count();
        let t_len = target.chars().count();
        if t_len >= 2 && query.contains(target) {
            let coverage = (t_len as f32 / q_len.max(1) as f32).clamp(0.0, 1.0);
            s = s.max(0.76 + 0.16 * coverage);
        } else if q_len >= 3 && target.contains(query) {
            let coverage = (q_len as f32 / t_len.max(1) as f32).clamp(0.0, 1.0);
            s = s.max(0.72 + 0.14 * coverage);
        }
    } else {
        s = (s - 0.12).max(0.0);
    }

    s.min(0.96)
}

/// 装备中文名模糊匹配：精确命中返回 1.0，支持 OCR 轻微错字、前后噪点与光明版前缀消歧
pub fn match_item<'a>(raw_ocr: &str, records: &'a [ItemRecord]) -> Option<ItemMatchCandidate<'a>> {
    let query = normalize_item_text(raw_ocr);
    if query.is_empty() {
        return None;
    }

    let mut best: Option<ItemMatchCandidate<'a>> = None;

    for record in records {
        let mut record_best = 0.0f32;
        for candidate_name in std::iter::once(record.name.as_str())
            .chain(record.aliases.iter().map(String::as_str))
        {
            let target = normalize_item_text(candidate_name);
            if target.is_empty() {
                continue;
            }
            let score = score_item_candidate(&query, &target);
            if score > record_best {
                record_best = score;
            }
        }

        if let Some(ref current) = best {
            if record_best > current.confidence {
                best = Some(ItemMatchCandidate {
                    record,
                    confidence: record_best,
                });
            }
        } else {
            best = Some(ItemMatchCandidate {
                record,
                confidence: record_best,
            });
        }
    }

    best.filter(|m| m.confidence >= 0.50)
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
        assert_eq!(normalize_augment_text("潘朵拉的装备 11+"), "潘朵拉的装备II+");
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

    #[test]
    fn distinguishes_plus_variants_regardless_of_tier_order() {
        let records = vec![
            AugmentRecord {
                api_name: "DA_ChampDeliveryPlus".into(),
                name: "弈子配送+".into(),
                aliases: vec![],
                tier: "A".into(),
                rarity: AugmentRarity::Silver,
                tags: vec!["econ".into()],
                rounds: vec!["3-2".into()],
                description: String::new(),
                icon_url: String::new(),
            },
            AugmentRecord {
                api_name: "DA_ChampDeliveryPlusPlus".into(),
                name: "弈子配送++".into(),
                aliases: vec![],
                tier: "A".into(),
                rarity: AugmentRarity::Silver,
                tags: vec!["econ".into()],
                rounds: vec!["4-2".into()],
                description: String::new(),
                icon_url: String::new(),
            },
            AugmentRecord {
                api_name: "DA_ChampDelivery".into(),
                name: "弈子配送".into(),
                aliases: vec![],
                tier: "B".into(),
                rarity: AugmentRarity::Silver,
                tags: vec!["econ".into()],
                rounds: vec!["2-1".into()],
                description: String::new(),
                icon_url: String::new(),
            },
            AugmentRecord {
                api_name: "DA_BranchingOut".into(),
                name: "节外生枝".into(),
                aliases: vec![],
                tier: "S".into(),
                rarity: AugmentRarity::Silver,
                tags: vec![],
                rounds: vec!["2-1".into()],
                description: String::new(),
                icon_url: String::new(),
            },
            AugmentRecord {
                api_name: "DA_BranchingOutPlus".into(),
                name: "节外生枝+".into(),
                aliases: vec![],
                tier: "A".into(),
                rarity: AugmentRarity::Silver,
                tags: vec![],
                rounds: vec!["3-2".into()],
                description: String::new(),
                icon_url: String::new(),
            },
            AugmentRecord {
                api_name: "DA_InvestedPlusPlus".into(),
                name: "投资++".into(),
                aliases: vec![],
                tier: "A".into(),
                rarity: AugmentRarity::Prismatic,
                tags: vec![],
                rounds: vec!["4-2".into()],
                description: String::new(),
                icon_url: String::new(),
            },
            AugmentRecord {
                api_name: "DA_InvestedPlus".into(),
                name: "投资+".into(),
                aliases: vec![],
                tier: "B".into(),
                rarity: AugmentRarity::Prismatic,
                tags: vec![],
                rounds: vec!["3-2".into()],
                description: String::new(),
                icon_url: String::new(),
            },
        ];

        let m_base = match_augment("弈子配送", AugmentRarity::Silver, &records).unwrap();
        assert_eq!(m_base.record.api_name, "DA_ChampDelivery");
        assert_eq!(m_base.confidence, 1.0);

        let m_plus = match_augment("弈子配送+", AugmentRarity::Silver, &records).unwrap();
        assert_eq!(m_plus.record.api_name, "DA_ChampDeliveryPlus");

        let m_plusplus = match_augment("弈子配送++", AugmentRarity::Silver, &records).unwrap();
        assert_eq!(m_plusplus.record.api_name, "DA_ChampDeliveryPlusPlus");

        // 反向顺序（无 + 排在前面）也必须能命中 + 版本
        let m_branch_plus = match_augment("节外生枝+", AugmentRarity::Silver, &records).unwrap();
        assert_eq!(m_branch_plus.record.api_name, "DA_BranchingOutPlus");

        // 漏识 + 时优先命中更近的 + 而非 ++，且置信度低于 0.90 以便触发后续 OCR 通道
        let m_invested_drop = match_augment("投资", AugmentRarity::Prismatic, &records).unwrap();
        assert_eq!(m_invested_drop.record.api_name, "DA_InvestedPlus");
        assert!(m_invested_drop.confidence < 0.90);
    }

    #[test]
    fn disambiguates_normalized_name_collisions_and_roman_plus_combos() {
        let records = vec![
            AugmentRecord {
                api_name: "DA_TonsOfStatsII".into(),
                name: "成吨的属性！".into(),
                aliases: vec![],
                tier: "A".into(),
                rarity: AugmentRarity::Prismatic,
                tags: vec![],
                rounds: vec!["3-2".into()],
                description: String::new(),
                icon_url: String::new(),
            },
            AugmentRecord {
                api_name: "DA_TonsOfStatsI".into(),
                name: "成吨的属性".into(),
                aliases: vec![],
                tier: "B".into(),
                rarity: AugmentRarity::Gold,
                tags: vec![],
                rounds: vec!["3-2".into()],
                description: String::new(),
                icon_url: String::new(),
            },
            AugmentRecord {
                api_name: "DA_ElectrochargeI".into(),
                name: "电火花".into(),
                aliases: vec![],
                tier: "B".into(),
                rarity: AugmentRarity::Silver,
                tags: vec![],
                rounds: vec!["2-1".into()],
                description: String::new(),
                icon_url: String::new(),
            },
            AugmentRecord {
                api_name: "DA_ElectrochargeII".into(),
                name: "电火花 II".into(),
                aliases: vec![],
                tier: "B".into(),
                rarity: AugmentRarity::Gold,
                tags: vec![],
                rounds: vec!["2-1".into()],
                description: String::new(),
                icon_url: String::new(),
            },
            AugmentRecord {
                api_name: "DA_PandorasItemsIIPlusPlus".into(),
                name: "潘朵拉的装备 II++".into(),
                aliases: vec![],
                tier: "B".into(),
                rarity: AugmentRarity::Gold,
                tags: vec![],
                rounds: vec!["4-2".into()],
                description: String::new(),
                icon_url: String::new(),
            },
            AugmentRecord {
                api_name: "DA_PandorasItemsIIPlus".into(),
                name: "潘朵拉的装备 II+".into(),
                aliases: vec![],
                tier: "B".into(),
                rarity: AugmentRarity::Gold,
                tags: vec![],
                rounds: vec!["3-2".into()],
                description: String::new(),
                icon_url: String::new(),
            },
            AugmentRecord {
                api_name: "DA_PandorasItemsIIMinus".into(),
                name: "潘朵拉的装备 II".into(),
                aliases: vec![],
                tier: "B".into(),
                rarity: AugmentRarity::Gold,
                tags: vec![],
                rounds: vec!["2-1".into()],
                description: String::new(),
                icon_url: String::new(),
            },
        ];

        // 标点归一后重名时，依靠阶位精准区分
        let m_gold = match_augment("成吨的属性", AugmentRarity::Gold, &records).unwrap();
        assert_eq!(m_gold.record.api_name, "DA_TonsOfStatsI");
        let m_pris = match_augment("成吨的属性！", AugmentRarity::Prismatic, &records).unwrap();
        assert_eq!(m_pris.record.api_name, "DA_TonsOfStatsII");

        // 明确读出罗马数字时，不被误判颜色覆盖
        let m_elec2_bad_color =
            match_augment("电火花 II", AugmentRarity::Silver, &records).unwrap();
        assert_eq!(m_elec2_bad_color.record.api_name, "DA_ElectrochargeII");

        // 漏识罗马数字 II 时，依靠黄金阶位救回电火花 II
        let m_elec2_dropped = match_augment("电火花", AugmentRarity::Gold, &records).unwrap();
        assert_eq!(m_elec2_dropped.record.api_name, "DA_ElectrochargeII");

        // 罗马数字 + 加号复合后缀互不串味
        let m_p2 = match_augment("潘朵拉的装备 II", AugmentRarity::Gold, &records).unwrap();
        assert_eq!(m_p2.record.api_name, "DA_PandorasItemsIIMinus");
        let m_p2_plus = match_augment("潘朵拉的装备 II+", AugmentRarity::Gold, &records).unwrap();
        assert_eq!(m_p2_plus.record.api_name, "DA_PandorasItemsIIPlus");
        let m_p2_dropped = match_augment("潘朵拉的装备+", AugmentRarity::Gold, &records).unwrap();
        assert_eq!(m_p2_dropped.record.api_name, "DA_PandorasItemsIIPlus");
    }

    #[test]
    fn seed_dataset_exact_names_match_themselves() {
        use std::collections::{HashMap, HashSet};

        let dataset = crate::data::seed::load_seed_dataset();
        let unique_apis: HashSet<&str> = dataset
            .augments
            .iter()
            .map(|r| r.api_name.as_str())
            .collect();
        assert_eq!(
            unique_apis.len(),
            dataset.augments.len(),
            "内置种子数据的 api_name 必须全局唯一"
        );

        let mut key_counts: HashMap<(String, AugmentRarity), usize> = HashMap::new();
        for rec in &dataset.augments {
            *key_counts
                .entry((normalize_augment_text(&rec.name), rec.rarity))
                .or_insert(0) += 1;
        }

        for rec in &dataset.augments {
            let key = (normalize_augment_text(&rec.name), rec.rarity);
            if key_counts[&key] > 1 {
                // 如国服“盲盒”在不同回合共用完全相同的名称与阶位，无法仅凭名称+阶位区分
                continue;
            }
            let matched = match_augment(&rec.name, rec.rarity, &dataset.augments)
                .unwrap_or_else(|| panic!("未命中自身: {}", rec.name));
            assert_eq!(
                matched.record.api_name, rec.api_name,
                "精确名称 '{}' ({:?}) 误匹配到了 '{}' ({})",
                rec.name, rec.rarity, matched.record.name, matched.record.api_name
            );
            assert_eq!(matched.confidence, 1.0);
        }
    }

    #[test]
    fn seed_dataset_distinguishes_duplicate_api_name_variants() {
        let dataset = crate::data::seed::load_seed_dataset();

        let cases = [
            ("暴击符文", AugmentRarity::Silver, "DA_CritQuintessence", "暴击符文", "2-1"),
            ("暴击符文+", AugmentRarity::Silver, "DA_CritQuintessencePlus", "暴击符文+", "3-2"),
            ("手气不错", AugmentRarity::Silver, "DA_FeelingLucky", "手气不错", "3-2"),
            ("手气不错+", AugmentRarity::Silver, "DA_FeelingLuckyPlus", "手气不错+", "4-2"),
            ("蘑菇大礼包", AugmentRarity::Silver, "DA_BundleOShrooms", "蘑菇大礼包", "2-1"),
            ("蘑菇大礼包 II", AugmentRarity::Gold, "DA_BundleOShroomsGold", "蘑菇大礼包 II", "2-1"),
            ("蘑菇大礼包", AugmentRarity::Gold, "DA_BundleOShroomsGold", "蘑菇大礼包 II", "2-1"),
            ("获得21金币", AugmentRarity::Gold, "DA_GainGold", "获得21金币", "3-2"),
            ("获得21金币+", AugmentRarity::Gold, "DA_GainGoldPlus", "获得28金币", "4-2"),
            ("获得28金币", AugmentRarity::Gold, "DA_GainGoldPlus", "获得28金币", "4-2"),
            ("知识下载 II", AugmentRarity::Gold, "DA_KnowledgeDownloadII", "知识下载 II", "4-2"),
        ];

        for (query, rarity, expected_api, expected_name, expected_round) in cases {
            let matched = match_augment(query, rarity, &dataset.augments)
                .unwrap_or_else(|| panic!("未命中: {query} ({rarity:?})"));
            assert_eq!(matched.record.api_name, expected_api, "query={query}");
            assert_eq!(matched.record.name, expected_name, "query={query}");
            assert!(
                matched.record.rounds.iter().any(|r| r == expected_round),
                "query={query} rounds={:?}",
                matched.record.rounds
            );
            assert_eq!(matched.confidence, 1.0, "query={query}");
        }
    }

    #[test]
    fn matches_augment_by_description_and_distinguishes_numeric_variants() {
        let dataset = crate::data::seed::load_seed_dataset();

        // “一二二三”在数字 1 被误识为 丨 / | 时仍可精准兜底命中
        let m1 = match_augment_by_description(
            "获得2个丨费弈子、2个2费弈子和|个3费弈子。",
            AugmentRarity::Silver,
            &dataset.augments,
        )
        .expect("应通过描述命中一二二三");
        assert_eq!(m1.record.name, "一二二三");
        assert!(m1.confidence >= 0.85);

        // 线性单调打分应严格区分“弈子配送”（2费）与“弈子配送+”（3费）
        let m2 = match_augment_by_description(
            "获得3个2费弈子。在6个回合后，再获得3个。",
            AugmentRarity::Silver,
            &dataset.augments,
        )
        .expect("应通过描述命中弈子配送");
        assert_eq!(m2.record.name, "弈子配送");

        // 带 HTML <br> 标签与未闭合尖括号噪声时正常归一化
        assert_eq!(
            normalize_description_text("回合开始时：变化。<br><br>获得<1件装备。"),
            "回合开始时变化获得1件装备"
        );

        // 过短或无关噪声必须拒绝，避免非选符文界面误触发
        assert!(match_augment_by_description("请选择", AugmentRarity::Silver, &dataset.augments).is_none());
        assert!(match_augment_by_description("点击开始匹配游戏房间", AugmentRarity::Silver, &dataset.augments).is_none());
    }

    #[test]
    fn matches_items_with_typos_short_names_and_radiant_disambiguation() {
        use crate::models::ItemCategory;

        let make_item = |api: &str, name: &str, cat: ItemCategory, tier: &str| ItemRecord {
            api_name: api.into(),
            name: name.into(),
            aliases: vec![],
            tier: tier.into(),
            tier_score: 0.0,
            category: cat,
            avg_place: 4.2,
            top4_rate: 0.55,
            win_rate: 0.14,
            frequency: 0.05,
            sample_count: 1000,
            description: String::new(),
            icon_url: String::new(),
        };

        let items = vec![
            make_item("DA_Artifact_LudensTempest", "卢登的激荡", ItemCategory::Artifact, "D"),
            make_item("DA_Artifact_VoidGauntlet", "虚空护手", ItemCategory::Artifact, "D"),
            make_item("DA_Artifact_AegisOfDusk", "黄昏圣盾", ItemCategory::Artifact, "D"),
            make_item("DA_Artifact_SeekersArmguard", "探索者的护臂", ItemCategory::Artifact, "D"),
            make_item("DA_Artifact_Manazane", "魔蕴", ItemCategory::Artifact, "B"),
            make_item("DA_Bloodthirster", "饮血剑", ItemCategory::Craftable, "A"),
            make_item("DA_BloodthirsterRadiant", "光明版饮血剑", ItemCategory::Radiant, "S"),
            make_item("DA_Crownguard", "冕卫", ItemCategory::Craftable, "B"),
            make_item("DA_CrownguardRadiant", "棱彩版冕卫", ItemCategory::Radiant, "D"),
        ];

        assert_eq!(
            match_item("卢登的激汤", &items).unwrap().record.name,
            "卢登的激荡"
        );
        assert_eq!(
            match_item("探索者的护青", &items).unwrap().record.name,
            "探索者的护臂"
        );
        assert_eq!(match_item("魔蕴", &items).unwrap().record.name, "魔蕴");

        let bt = match_item("饮血剑", &items).unwrap();
        assert_eq!(bt.record.api_name, "DA_Bloodthirster");
        assert_eq!(bt.confidence, 1.0);

        let rbt = match_item("光明版饮血剑", &items).unwrap();
        assert_eq!(rbt.record.api_name, "DA_BloodthirsterRadiant");
        assert_eq!(rbt.confidence, 1.0);

        let rc = match_item("棱彩版冕卫", &items).unwrap();
        assert_eq!(rc.record.api_name, "DA_CrownguardRadiant");

        // 无关文本不能误匹配
        assert!(match_item("选择一个", &items).is_none());
        assert!(match_item("购买经验值", &items).is_none());
    }

    #[test]
    fn seed_items_dataset_exact_names_match_themselves() {
        use std::collections::HashSet;

        let dataset = crate::data::seed::load_seed_items_dataset();
        assert!(
            dataset.items.len() >= 100,
            "内置 S19 装备种子数据应包含完整装备列表"
        );
        let unique_apis: HashSet<&str> = dataset
            .items
            .iter()
            .map(|r| r.api_name.as_str())
            .collect();
        assert_eq!(
            unique_apis.len(),
            dataset.items.len(),
            "内置装备种子数据的 api_name 必须全局唯一"
        );

        for rec in &dataset.items {
            let matched = match_item(&rec.name, &dataset.items)
                .unwrap_or_else(|| panic!("装备未命中自身: {}", rec.name));
            assert_eq!(
                matched.record.api_name, rec.api_name,
                "装备 '{}' ({}) 误匹配到了 '{}' ({})",
                rec.name, rec.api_name, matched.record.name, matched.record.api_name
            );
            assert_eq!(matched.confidence, 1.0);
        }
    }
}
