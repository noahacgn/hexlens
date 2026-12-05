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
        use std::collections::HashMap;

        let dataset = crate::data::seed::load_seed_dataset();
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
}
