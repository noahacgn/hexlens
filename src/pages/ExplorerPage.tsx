import { useMemo, useState } from "react";
import { RefreshCw, Search, Shield, Sparkles } from "lucide-react";
import { ItemCategoryChip, RarityChip, TierBadge } from "../components/TierBadge";
import type {
  AugmentRarity,
  AugmentRecord,
  DatasetsSummary,
  ItemCategory,
  ItemRecord,
} from "../types/hexlens";
import {
  formatAvgPlace,
  formatPercent,
  formatTagLabel,
  ITEM_CATEGORY_LABELS,
  RARITY_LABELS,
} from "../types/hexlens";

interface ExplorerPageProps {
  augments: AugmentRecord[];
  items: ItemRecord[];
  summary: DatasetsSummary;
  syncing: boolean;
  onSync: () => void;
}

type ExplorerTab = "augments" | "items";
type ItemSortKey = "tier" | "avg_place" | "top4_rate" | "frequency";

const TIERS = ["ALL", "S", "A", "B", "C", "D"] as const;
const RARITIES: ("ALL" | AugmentRarity)[] = ["ALL", "Prismatic", "Gold", "Silver"];
const TAGS = ["ALL", "econ", "combat", "items", "trait", "scaling", "misc"] as const;
const ITEM_CATEGORIES: ("ALL" | ItemCategory)[] = [
  "ALL",
  "Artifact",
  "Radiant",
  "Craftable",
  "Emblem",
  "Support",
  "Component",
];
const ITEM_SORTS: { key: ItemSortKey; label: string }[] = [
  { key: "tier", label: "综合评级" },
  { key: "avg_place", label: "平均排名" },
  { key: "top4_rate", label: "前四率" },
  { key: "frequency", label: "登场率" },
];
const TIER_ORDER: Record<string, number> = { S: 0, A: 1, B: 2, C: 3, D: 4 };

function cleanHtmlText(raw: string): string {
  return raw.replace(/<br\s*\/?>/gi, " ").replace(/<[^>]+>/g, "").trim();
}

function avgPlaceColor(avg: number): string {
  if (avg <= 4.05) return "text-emerald-300";
  if (avg <= 4.30) return "text-cyan-300";
  if (avg <= 4.50) return "text-amber-200";
  return "text-slate-300";
}

export function ExplorerPage({
  augments,
  items,
  summary,
  syncing,
  onSync,
}: ExplorerPageProps) {
  const [activeTab, setActiveTab] = useState<ExplorerTab>("augments");
  const [query, setQuery] = useState("");
  const [tierFilter, setTierFilter] = useState<(typeof TIERS)[number]>("ALL");
  const [rarityFilter, setRarityFilter] = useState<"ALL" | AugmentRarity>("ALL");
  const [tagFilter, setTagFilter] = useState<(typeof TAGS)[number]>("ALL");
  const [categoryFilter, setCategoryFilter] = useState<"ALL" | ItemCategory>("ALL");
  const [itemSort, setItemSort] = useState<ItemSortKey>("tier");

  const filteredAugments = useMemo(() => {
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

  const filteredItems = useMemo(() => {
    const q = query.trim().toLowerCase();
    return items
      .filter((item) => {
        if (tierFilter !== "ALL" && item.tier !== tierFilter) return false;
        if (categoryFilter !== "ALL" && item.category !== categoryFilter) return false;
        if (!q) return true;
        return (
          item.name.toLowerCase().includes(q) ||
          item.aliases.some((a) => a.toLowerCase().includes(q)) ||
          item.description.toLowerCase().includes(q)
        );
      })
      .sort((a, b) => {
        if (itemSort === "avg_place") {
          return a.avg_place - b.avg_place;
        }
        if (itemSort === "top4_rate") {
          return b.top4_rate - a.top4_rate;
        }
        if (itemSort === "frequency") {
          return b.frequency - a.frequency;
        }
        const ta = TIER_ORDER[a.tier] ?? 99;
        const tb = TIER_ORDER[b.tier] ?? 99;
        if (ta !== tb) return ta - tb;
        if (Math.abs(b.tier_score - a.tier_score) > 1e-4) {
          return b.tier_score - a.tier_score;
        }
        return a.avg_place - b.avg_place;
      });
  }, [items, query, tierFilter, categoryFilter, itemSort]);

  const activeSummary = activeTab === "augments" ? summary.augments : summary.items;
  const activeCount = activeTab === "augments" ? filteredAugments.length : filteredItems.length;

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold text-white">评级速查表</h1>
          <p className="text-xs text-slate-400">
            {activeSummary.source} · {activeSummary.tft_set}
            {activeTab === "items" && activeSummary.author ? ` · ${activeSummary.author}` : ""} ·
            共 {activeSummary.total_count} {activeTab === "augments" ? "条" : "件"}，当前筛选命中{" "}
            <span className="font-semibold text-cyan-300">{activeCount}</span>{" "}
            {activeTab === "augments" ? "条" : "件"}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="inline-flex rounded-xl border border-slate-800 bg-[#0d131f] p-1 text-xs">
            <button
              type="button"
              onClick={() => setActiveTab("augments")}
              className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 font-semibold transition ${
                activeTab === "augments"
                  ? "bg-cyan-500/20 text-cyan-200 ring-1 ring-cyan-400/40"
                  : "text-slate-400 hover:text-slate-200"
              }`}
            >
              <Sparkles className="h-3.5 w-3.5" />
              强化符文 ({summary.augments.total_count})
            </button>
            <button
              type="button"
              onClick={() => setActiveTab("items")}
              className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 font-semibold transition ${
                activeTab === "items"
                  ? "bg-amber-400/20 text-amber-200 ring-1 ring-amber-400/40"
                  : "text-slate-400 hover:text-slate-200"
              }`}
            >
              <Shield className="h-3.5 w-3.5" />
              装备 ({summary.items.total_count})
            </button>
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
      </div>

      {/* Filter Bar */}
      <div className="space-y-3 rounded-2xl border border-slate-800/80 bg-[#0d131f] p-4">
        <div className="relative">
          <Search className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-slate-500" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={
              activeTab === "augments"
                ? "搜索强化符文名称、别名或效果关键词..."
                : "搜索装备名称、别名或效果关键词..."
            }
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

          {activeTab === "augments" ? (
            <>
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
            </>
          ) : (
            <>
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="text-slate-500">品类</span>
                {ITEM_CATEGORIES.map((cat) => (
                  <button
                    key={cat}
                    type="button"
                    onClick={() => setCategoryFilter(cat)}
                    className={`rounded-lg px-2.5 py-1 font-medium transition ${
                      categoryFilter === cat
                        ? "bg-amber-400/20 text-amber-200 ring-1 ring-amber-400/40"
                        : "bg-slate-900 text-slate-400 hover:text-slate-200"
                    }`}
                  >
                    {cat === "ALL" ? "全部" : ITEM_CATEGORY_LABELS[cat]}
                  </button>
                ))}
              </div>

              <div className="flex items-center gap-1.5">
                <span className="text-slate-500">排序</span>
                {ITEM_SORTS.map((s) => (
                  <button
                    key={s.key}
                    type="button"
                    onClick={() => setItemSort(s.key)}
                    className={`rounded-lg px-2 py-1 font-medium transition ${
                      itemSort === s.key
                        ? "bg-emerald-500/20 text-emerald-200 ring-1 ring-emerald-400/40"
                        : "bg-slate-900 text-slate-400 hover:text-slate-200"
                    }`}
                  >
                    {s.label}
                  </button>
                ))}
              </div>
            </>
          )}
        </div>
      </div>

      {/* Results List */}
      {activeTab === "augments" ? (
        <>
          <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
            {filteredAugments.map((aug) => (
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
                      {cleanHtmlText(aug.description)}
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

          {filteredAugments.length === 0 && (
            <div className="rounded-2xl border border-dashed border-slate-800 py-12 text-center text-sm text-slate-500">
              没有符合当前筛选条件的强化符文
            </div>
          )}
        </>
      ) : (
        <>
          <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
            {filteredItems.map((item) => (
              <div
                key={item.api_name}
                className="flex items-start gap-3 rounded-xl border border-slate-800/80 bg-[#0d131f] p-3.5 transition hover:border-slate-700"
              >
                <TierBadge tier={item.tier} size="md" />
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-sm font-semibold text-white">{item.name}</span>
                    <ItemCategoryChip category={item.category} />
                    {item.aliases.length > 0 && (
                      <span className="text-[11px] text-slate-500">
                        别名: {item.aliases.join(" / ")}
                      </span>
                    )}
                  </div>

                  <div className="mt-1.5 flex flex-wrap items-center gap-2 text-[11px]">
                    <span className="rounded bg-slate-900 px-1.5 py-0.5 text-slate-400">
                      均名{" "}
                      <span className={`font-mono font-semibold ${avgPlaceColor(item.avg_place)}`}>
                        {formatAvgPlace(item.avg_place)}
                      </span>
                    </span>
                    <span className="rounded bg-slate-900 px-1.5 py-0.5 text-slate-400">
                      前四{" "}
                      <span className="font-mono font-semibold text-cyan-200">
                        {formatPercent(item.top4_rate, 1)}
                      </span>
                    </span>
                    <span className="rounded bg-slate-900 px-1.5 py-0.5 text-slate-400">
                      吃鸡{" "}
                      <span className="font-mono font-semibold text-amber-200">
                        {formatPercent(item.win_rate, 1)}
                      </span>
                    </span>
                    <span className="rounded bg-slate-900 px-1.5 py-0.5 text-slate-400">
                      登场{" "}
                      <span className="font-mono text-slate-200">
                        {formatPercent(item.frequency, 1)}
                      </span>
                    </span>
                  </div>

                  {item.description && (
                    <p className="mt-1.5 line-clamp-2 text-xs leading-relaxed text-slate-400">
                      {cleanHtmlText(item.description)}
                    </p>
                  )}
                </div>
              </div>
            ))}
          </div>

          {filteredItems.length === 0 && (
            <div className="rounded-2xl border border-dashed border-slate-800 py-12 text-center text-sm text-slate-500">
              没有符合当前筛选条件的装备
            </div>
          )}
        </>
      )}
    </div>
  );
}
