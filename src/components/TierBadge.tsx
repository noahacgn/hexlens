import type { AugmentRarity, ItemCategory } from "../types/hexlens";
import { ITEM_CATEGORY_LABELS, RARITY_LABELS } from "../types/hexlens";

const TIER_STYLES: Record<string, string> = {
  S: "bg-[#b83232] text-[#fff8ee] ring-1 ring-[#e6c88a]/70",
  A: "bg-[#2a629a] text-[#f4f7fb] ring-1 ring-[#80b6ec]/45",
  B: "bg-[#24735e] text-[#eefaf5] ring-1 ring-[#6bc9ab]/40",
  C: "bg-[#9e6b27] text-[#fff8ec] ring-1 ring-[#e5b96f]/45",
  D: "bg-[#383840] text-[#d6d2ca] ring-1 ring-white/15",
  "?": "bg-[#25252b] text-[#8f8779] ring-1 ring-white/10",
};

const RARITY_TEXT_STYLES: Record<AugmentRarity, string> = {
  Silver: "text-[#c4cad4]",
  Gold: "text-[#e6c88a]",
  Prismatic: "text-[#dba8f0]",
  Unknown: "text-[var(--color-ink-muted)]",
};

const ITEM_CATEGORY_TEXT_STYLES: Record<ItemCategory, string> = {
  Artifact: "text-[#f0a56b]",
  Radiant: "text-[#ebd088]",
  Craftable: "text-[#8cbde8]",
  Emblem: "text-[#dba8f0]",
  Support: "text-[#79cca6]",
  Component: "text-[#b5ad9e]",
  Other: "text-[var(--color-ink-muted)]",
};

export function TierBadge({
  tier,
  size = "md",
}: {
  tier: string;
  size?: "sm" | "md" | "lg";
}) {
  const key = tier?.toUpperCase() || "?";
  const style = TIER_STYLES[key] ?? TIER_STYLES["?"];
  const sizeClass =
    size === "sm"
      ? "h-6 w-6 text-[13px] rounded-[5px]"
      : size === "lg"
        ? "h-10 w-10 text-[20px] rounded-[7px]"
        : "h-7 w-7 text-[15px] rounded-[6px]";

  return (
    <span
      className={`font-display inline-flex shrink-0 items-center justify-center font-bold leading-none tracking-tight select-none ${sizeClass} ${style}`}
    >
      {key}
    </span>
  );
}

export function RarityText({ rarity }: { rarity: AugmentRarity }) {
  return (
    <span className={`text-compact font-medium ${RARITY_TEXT_STYLES[rarity] ?? RARITY_TEXT_STYLES.Unknown}`}>
      {RARITY_LABELS[rarity] ?? "未知"}
    </span>
  );
}

export function ItemCategoryText({ category }: { category: ItemCategory }) {
  return (
    <span
      className={`text-compact font-medium ${ITEM_CATEGORY_TEXT_STYLES[category] ?? ITEM_CATEGORY_TEXT_STYLES.Other}`}
    >
      {ITEM_CATEGORY_LABELS[category] ?? "装备"}
    </span>
  );
}
