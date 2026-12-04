import { useMemo, useState } from "react";
import { RefreshCw, Search } from "lucide-react";
import { RarityChip, TierBadge } from "../components/TierBadge";
import type { AugmentRarity, AugmentRecord, DatasetSummary } from "../types/hexlens";
import { formatTagLabel, RARITY_LABELS } from "../types/hexlens";

interface ExplorerPageProps {
  augments: AugmentRecord[];
  summary: DatasetSummary;
  syncing: boolean;
  onSync: () => void;
}

const TIERS = ["ALL", "S", "A", "B", "C", "D"] as const;
const RARITIES: ("ALL" | AugmentRarity)[] = ["ALL", "Prismatic", "Gold", "Silver"];
const TAGS = ["ALL", "econ", "combat", "items", "trait", "scaling", "misc"] as const;
const TIER_ORDER: Record<string, number> = { S: 0, A: 1, B: 2, C: 3, D: 4 };

export function ExplorerPage({
  augments,
  summary,
  syncing,
  onSync,
}: ExplorerPageProps) {
  const [query, setQuery] = useState("");
  const [tierFilter, setTierFilter] = useState<(typeof TIERS)[number]>("ALL");
  const [rarityFilter, setRarityFilter] = useState<"ALL" | AugmentRarity>("ALL");
  const [tagFilter, setTagFilter] = useState<(typeof TAGS)[number]>("ALL");

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return augments
      .filter((aug) => {
        if (tierFilter !== "ALL" && aug.tier !== tierFilter) return false;
        if (rarityFilter !== "ALL" && aug.rarity !== rarityFilter) return false;
        if (tagFilter !== "ALL" && !aug.tags.includes(tagFilter)) return false;
        if (!q) return true;
        return (
          aug.name.toLowerCase().includes(q) ||
          aug.aliases.some((a) => a.toLowerCase().includes(q)) ||
          aug.description.toLowerCase().includes(q)
        );
      })
      .sort((a, b) => {
        const ta = TIER_ORDER[a.tier] ?? 99;
        const tb = TIER_ORDER[b.tier] ?? 99;
        if (ta !== tb) return ta - tb;
        return a.name.localeCompare(b.name, "zh-CN");
      });
  }, [augments, query, tierFilter, rarityFilter, tagFilter]);

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold text-white">符文评级速查表</h1>
          <p className="text-xs text-slate-400">
            {summary.source} · {summary.tft_set} · 共 {summary.total_count} 条，当前筛选命中{" "}
            <span className="font-semibold text-cyan-300">{filtered.length}</span> 条
          </p>
        </div>
        <button
          type="button"
          disabled={syncing}
          onClick={onSync}
          className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-900 px-3.5 py-2 text-xs font-medium text-slate-200 transition hover:border-cyan-500/40 hover:text-cyan-200 disabled:opacity-50"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${syncing ? "animate-spin" : ""}`} />
          {syncing ? "同步中..." : "拉取最新数据"}
        </button>
      </div>

      {/* Filter Bar */}
      <div className="space-y-3 rounded-2xl border border-slate-800/80 bg-[#0d131f] p-4">
        <div className="relative">
          <Search className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-slate-500" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="搜索强化符文名称、别名或效果关键词..."
            className="w-full rounded-xl border border-slate-700/80 bg-slate-950/70 py-2 pr-4 pl-10 text-sm text-slate-100 placeholder:text-slate-500 focus:border-cyan-400/60 focus:outline-none"
          />
        </div>

        <div className="flex flex-wrap items-center gap-x-5 gap-y-2 text-xs">
          <div className="flex items-center gap-1.5">
            <span className="text-slate-500">评级</span>
            {TIERS.map((t) => (
              <button
                key={t}
                type="button"
                onClick={() => setTierFilter(t)}
                className={`rounded-lg px-2.5 py-1 font-medium transition ${
                  tierFilter === t
                    ? "bg-cyan-500/20 text-cyan-200 ring-1 ring-cyan-400/40"
                    : "bg-slate-900 text-slate-400 hover:text-slate-200"
                }`}
              >
                {t === "ALL" ? "全部" : `${t} 级`}
              </button>
            ))}
          </div>

          <div className="flex items-center gap-1.5">
            <span className="text-slate-500">阶位</span>
            {RARITIES.map((r) => (
              <button
                key={r}
                type="button"
                onClick={() => setRarityFilter(r)}
                className={`rounded-lg px-2.5 py-1 font-medium transition ${
                  rarityFilter === r
                    ? "bg-amber-400/20 text-amber-200 ring-1 ring-amber-400/40"
                    : "bg-slate-900 text-slate-400 hover:text-slate-200"
                }`}
              >
                {r === "ALL" ? "全部" : RARITY_LABELS[r]}
              </button>
            ))}
          </div>

          <div className="flex items-center gap-1.5">
            <span className="text-slate-500">类型</span>
            {TAGS.map((tag) => (
              <button
                key={tag}
                type="button"
                onClick={() => setTagFilter(tag)}
                className={`rounded-lg px-2 py-1 font-medium transition ${
                  tagFilter === tag
                    ? "bg-emerald-500/20 text-emerald-200 ring-1 ring-emerald-400/40"
                    : "bg-slate-900 text-slate-400 hover:text-slate-200"
                }`}
              >
                {tag === "ALL" ? "全部" : formatTagLabel(tag)}
              </button>
            ))}
          </div>
        </div>
      </div>

      {/* Results List */}
      <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
        {filtered.map((aug) => (
          <div
            key={aug.api_name}
            className="flex items-start gap-3 rounded-xl border border-slate-800/80 bg-[#0d131f] p-3.5 transition hover:border-slate-700"
          >
            <TierBadge tier={aug.tier} size="md" />
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-sm font-semibold text-white">{aug.name}</span>
                <RarityChip rarity={aug.rarity} />
                {aug.aliases.length > 0 && (
                  <span className="text-[11px] text-slate-500">
                    别名: {aug.aliases.join(" / ")}
                  </span>
                )}
              </div>
              {aug.description && (
                <p className="mt-1 line-clamp-2 text-xs leading-relaxed text-slate-400">
                  {aug.description}
                </p>
              )}
              <div className="mt-2 flex flex-wrap items-center gap-1 text-[11px]">
                {aug.tags.map((tag) => (
                  <span
                    key={tag}
                    className="rounded bg-cyan-500/12 px-1.5 py-0.5 text-cyan-300"
                  >
                    {formatTagLabel(tag)}
                  </span>
                ))}
                {aug.rounds.map((r) => (
                  <span
                    key={r}
                    className="rounded bg-slate-800 px-1.5 py-0.5 text-slate-300"
                  >
                    {r}
                  </span>
                ))}
              </div>
            </div>
          </div>
        ))}
      </div>

      {filtered.length === 0 && (
        <div className="rounded-2xl border border-dashed border-slate-800 py-12 text-center text-sm text-slate-500">
          没有符合当前筛选条件的强化符文
        </div>
      )}
    </div>
  );
}
