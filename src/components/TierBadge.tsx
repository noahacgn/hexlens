import type { AugmentRarity } from "../types/hexlens";
import { RARITY_LABELS } from "../types/hexlens";

const TIER_STYLES: Record<string, string> = {
  S: "bg-gradient-to-br from-rose-500 to-red-600 text-white ring-1 ring-amber-300/70 shadow-rose-500/35",
  A: "bg-gradient-to-br from-sky-500 to-blue-600 text-white ring-1 ring-sky-300/60 shadow-sky-500/30",
  B: "bg-gradient-to-br from-emerald-500 to-teal-600 text-white ring-1 ring-emerald-300/50 shadow-emerald-500/25",
  C: "bg-gradient-to-br from-amber-500 to-orange-500 text-slate-950 ring-1 ring-amber-200/60 shadow-amber-500/25",
  D: "bg-gradient-to-br from-slate-500 to-slate-600 text-slate-100 ring-1 ring-slate-300/40 shadow-slate-700/30",
  "?": "bg-gradient-to-br from-stone-600 to-stone-700 text-stone-200 ring-1 ring-stone-400/40 shadow-black/40",
};

const RARITY_STYLES: Record<AugmentRarity, string> = {
  Silver: "bg-slate-400/15 text-slate-200 border-slate-400/30",
  Gold: "bg-amber-400/15 text-amber-300 border-amber-400/35",
  Prismatic: "bg-fuchsia-500/15 text-fuchsia-200 border-fuchsia-400/40",
  Unknown: "bg-slate-700/30 text-slate-400 border-slate-600/30",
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
      ? "h-6 w-6 text-xs rounded-md"
      : size === "lg"
        ? "h-10 w-10 text-xl rounded-lg shadow-lg"
        : "h-7 w-7 text-sm rounded-md shadow-md";

  return (
    <span
      className={`inline-flex shrink-0 items-center justify-center font-black tracking-tight select-none ${sizeClass} ${style}`}
    >
      {key}
    </span>
  );
}

export function RarityChip({ rarity }: { rarity: AugmentRarity }) {
  return (
    <span
      className={`inline-flex items-center rounded border px-1.5 py-0.5 text-[11px] font-medium ${RARITY_STYLES[rarity] ?? RARITY_STYLES.Unknown}`}
    >
      {RARITY_LABELS[rarity] ?? "未知"}
    </span>
  );
}
