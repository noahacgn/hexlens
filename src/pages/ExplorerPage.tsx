import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowDown, ArrowUp, Check, ChevronDown, Search, X } from "lucide-react";
import { ItemCategoryText, RarityText, TierBadge } from "../components/TierBadge";
import type {
  AugmentRarity,
  AugmentRecord,
  DatasetsSummary,
  ItemCategory,
  ItemRecord,
} from "../types/hexlens";
import {
  cleanHtmlText,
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
}

type ExplorerTab = "augments" | "items";
type ItemSortKey = "tier" | "avg_place" | "top4_rate" | "win_rate" | "frequency";
type SortDir = "asc" | "desc";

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
const TIER_ORDER: Record<string, number> = { S: 0, A: 1, B: 2, C: 3, D: 4 };

const DEFAULT_SORT_DIR: Record<ItemSortKey, SortDir> = {
  tier: "asc",
  avg_place: "asc",
  top4_rate: "desc",
  win_rate: "desc",
  frequency: "desc",
};

function avgPlaceColor(avg: number): string {
  if (avg <= 4.05) return "text-[var(--color-jade)]";
  if (avg <= 4.32) return "text-[var(--color-brass-bright)]";
  return "text-[var(--color-ink)]";
}

export function ExplorerPage({ augments, items, summary }: ExplorerPageProps) {
  const [activeTab, setActiveTab] = useState<ExplorerTab>("augments");
  const [query, setQuery] = useState("");
  const [tierFilter, setTierFilter] = useState<(typeof TIERS)[number]>("ALL");
  const [rarityFilter, setRarityFilter] = useState<"ALL" | AugmentRarity>("ALL");
  const [tagFilter, setTagFilter] = useState<(typeof TAGS)[number]>("ALL");
  const [categoryFilter, setCategoryFilter] = useState<"ALL" | ItemCategory>("ALL");
  const [itemSort, setItemSort] = useState<ItemSortKey>("tier");
  const [sortDir, setSortDir] = useState<SortDir>("asc");

  const handleSortClick = (key: ItemSortKey) => {
    if (itemSort === key) {
      setSortDir((prev) => (prev === "asc" ? "desc" : "asc"));
    } else {
      setItemSort(key);
      setSortDir(DEFAULT_SORT_DIR[key]);
    }
  };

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
    const factor = sortDir === "asc" ? 1 : -1;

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
          return (a.avg_place - b.avg_place) * factor;
        }
        if (itemSort === "top4_rate") {
          return (a.top4_rate - b.top4_rate) * factor;
        }
        if (itemSort === "win_rate") {
          return (a.win_rate - b.win_rate) * factor;
        }
        if (itemSort === "frequency") {
          return (a.frequency - b.frequency) * factor;
        }
        const ta = TIER_ORDER[a.tier] ?? 99;
        const tb = TIER_ORDER[b.tier] ?? 99;
        if (ta !== tb) return (ta - tb) * factor;
        if (Math.abs(b.tier_score - a.tier_score) > 1e-4) {
          return (b.tier_score - a.tier_score) * factor;
        }
        return (a.avg_place - b.avg_place) * factor;
      });
  }, [items, query, tierFilter, categoryFilter, itemSort, sortDir]);

  const activeCount = activeTab === "augments" ? filteredAugments.length : filteredItems.length;

  return (
    <div className="mx-auto flex w-full max-w-[920px] flex-col px-5 pb-6">
      {/* 吸顶紧凑筛选栏：告别按钮墙，采用分段控件与下拉选择 */}
      <div className="sticky top-0 z-20 -mx-5 border-b border-[var(--color-line)] bg-[var(--color-canvas)]/96 px-5 py-3.5 shadow-[0_8px_20px_rgba(0,0,0,0.42)] backdrop-blur-md">
        <div className="flex flex-wrap items-center gap-2.5">
          {/* 强化符文 / 装备 切换 */}
          <div
            role="tablist"
            aria-label="图鉴品类"
            className="inline-flex h-9 shrink-0 items-center rounded-lg border border-[var(--color-line-subtle)] bg-[var(--color-surface)] p-0.5"
          >
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "augments"}
              onClick={() => setActiveTab("augments")}
              className={`h-full rounded-md px-3 text-compact font-medium tabular-nums transition-[color,background-color] duration-150 ${
                activeTab === "augments"
                  ? "bg-[var(--color-elevated)] text-[var(--color-ink)] shadow-[inset_0_0_0_1px_var(--color-line)]"
                  : "text-[var(--color-ink-muted)] hover:text-[var(--color-ink-secondary)]"
              }`}
            >
              符文 {summary.augments.total_count}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "items"}
              onClick={() => setActiveTab("items")}
              className={`h-full rounded-md px-3 text-compact font-medium tabular-nums transition-[color,background-color] duration-150 ${
                activeTab === "items"
                  ? "bg-[var(--color-elevated)] text-[var(--color-ink)] shadow-[inset_0_0_0_1px_var(--color-line)]"
                  : "text-[var(--color-ink-muted)] hover:text-[var(--color-ink-secondary)]"
              }`}
            >
              装备 {summary.items.total_count}
            </button>
          </div>

          {/* 搜索框 */}
          <div className="relative min-w-[180px] flex-1">
            <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-[var(--color-ink-muted)]" />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={
                activeTab === "augments" ? "搜索强化符文名称或效果..." : "搜索装备名称或效果..."
              }
              className="h-9 w-full rounded-lg border border-[var(--color-line-subtle)] bg-[var(--color-surface)] pr-8 pl-9 text-compact text-[var(--color-ink)] placeholder:text-[var(--color-ink-muted)] transition-[border-color] duration-150 focus:border-[var(--color-brass)] focus:outline-none"
            />
            {query && (
              <button
                type="button"
                aria-label="清空搜索"
                onClick={() => setQuery("")}
                className="absolute top-1/2 right-2.5 -translate-y-1/2 text-[var(--color-ink-muted)] hover:text-[var(--color-ink)]"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            )}
          </div>

          {/* 评级快捷分段条 */}
          <div
            role="radiogroup"
            aria-label="按评级筛选"
            className="inline-flex h-9 shrink-0 overflow-hidden rounded-lg border border-[var(--color-line-subtle)] bg-[var(--color-surface)]"
          >
            {TIERS.map((t, idx) => {
              const selected = tierFilter === t;
              return (
                <button
                  key={t}
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  onClick={() => setTierFilter(t)}
                  className={`px-2.5 text-compact font-medium transition-[color,background-color] duration-150 ${
                    idx > 0 ? "border-l border-[var(--color-line-subtle)]" : ""
                  } ${
                    selected
                      ? "bg-[var(--color-brass-wash)] text-[var(--color-brass-bright)]"
                      : "text-[var(--color-ink-secondary)] hover:bg-[var(--color-elevated)] hover:text-[var(--color-ink)]"
                  }`}
                >
                  {t === "ALL" ? "全" : t}
                </button>
              );
            })}
          </div>

          {/* 二级筛选菜单 */}
          {activeTab === "augments" ? (
            <div className="flex items-center gap-2">
              <FilterMenu
                ariaLabel="按阶位筛选"
                value={rarityFilter}
                onChange={setRarityFilter}
                options={RARITIES.map((r) => ({
                  value: r,
                  label: r === "ALL" ? "全部阶位" : RARITY_LABELS[r],
                }))}
              />

              <FilterMenu
                ariaLabel="按类型筛选"
                value={tagFilter}
                onChange={setTagFilter}
                options={TAGS.map((tag) => ({
                  value: tag,
                  label: tag === "ALL" ? "全部类型" : formatTagLabel(tag),
                }))}
              />
            </div>
          ) : (
            <FilterMenu
              ariaLabel="按装备品类筛选"
              value={categoryFilter}
              onChange={setCategoryFilter}
              options={ITEM_CATEGORIES.map((cat) => ({
                value: cat,
                label: cat === "ALL" ? "全部品类" : ITEM_CATEGORY_LABELS[cat],
              }))}
            />
          )}
        </div>

        <div className="mt-2 flex items-center justify-between text-compact text-[var(--color-ink-muted)]">
          <span className="tabular-nums">
            共命中 <span className="font-medium text-[var(--color-ink)]">{activeCount}</span>{" "}
            {activeTab === "augments" ? "条强化符文" : "件装备"}
          </span>
          {activeTab === "items" && summary.items.author && (
            <span>
              统计口径：{summary.items.author}
              <span className="hidden sm:inline">（点击表头可排序）</span>
            </span>
          )}
        </div>
      </div>

      {/* 结果主体 */}
      {activeTab === "augments" ? (
        filteredAugments.length > 0 ? (
          <ul className="divide-y divide-[var(--color-line-subtle)]">
            {filteredAugments.map((aug) => {
              const metaParts = [
                aug.tags.map(formatTagLabel).join(" · "),
                aug.rounds.join(" / "),
              ].filter(Boolean);

              return (
                <li
                  key={aug.api_name}
                  className="-mx-2 flex items-start gap-3.5 rounded-lg px-2 py-3 transition-[background-color] duration-150 hover:bg-[var(--color-surface)]"
                >
                  <div className="pt-0.5">
                    <TierBadge tier={aug.tier} size="md" />
                  </div>

                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-0.5">
                      <div className="flex items-baseline gap-2.5">
                        <span className="text-body font-semibold text-[var(--color-ink)]">
                          {aug.name}
                        </span>
                        <RarityText rarity={aug.rarity} />
                      </div>
                      {metaParts.length > 0 && (
                        <span className="text-compact tabular-nums text-[var(--color-ink-muted)]">
                          {metaParts.join(" · ")}
                        </span>
                      )}
                    </div>

                    {aug.description && (
                      <p className="mt-1 max-w-[65ch] text-compact text-[var(--color-ink-secondary)]">
                        {cleanHtmlText(aug.description)}
                      </p>
                    )}
                  </div>
                </li>
              );
            })}
          </ul>
        ) : (
          <div className="py-16 text-center text-body text-[var(--color-ink-muted)]">
            没有符合条件的强化符文
          </div>
        )
      ) : filteredItems.length > 0 ? (
        <>
          {/* 窄屏紧凑列表，避免数据表横向溢出 */}
          <ul className="divide-y divide-[var(--color-line-subtle)] sm:hidden">
            {filteredItems.map((item) => (
              <li key={item.api_name} className="flex items-start gap-3 py-3">
                <div className="pt-0.5">
                  <TierBadge tier={item.tier} size="md" />
                </div>
                <div className="min-w-0 flex-1">
                  <div className="flex items-baseline gap-2">
                    <span className="text-body font-semibold text-[var(--color-ink)]">
                      {item.name}
                    </span>
                    <ItemCategoryText category={item.category} />
                  </div>
                  <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-0.5 text-compact tabular-nums text-[var(--color-ink-secondary)]">
                    <span>
                      均名{" "}
                      <strong className={`font-semibold ${avgPlaceColor(item.avg_place)}`}>
                        {formatAvgPlace(item.avg_place)}
                      </strong>
                    </span>
                    <span>前四 {formatPercent(item.top4_rate, 1)}</span>
                    <span>吃鸡 {formatPercent(item.win_rate, 1)}</span>
                    <span className="text-[var(--color-ink-muted)]">
                      登场 {formatPercent(item.frequency, 1)}
                    </span>
                  </div>
                  {item.description && (
                    <p className="mt-1 line-clamp-2 text-compact text-[var(--color-ink-muted)]">
                      {cleanHtmlText(item.description)}
                    </p>
                  )}
                </div>
              </li>
            ))}
          </ul>

          {/* 桌面端表头可排序数据表 */}
          <div className="hidden overflow-x-auto sm:block">
            <table className="w-full border-collapse text-left">
              <thead>
                <tr className="border-b border-[var(--color-line)] text-compact font-medium text-[var(--color-ink-muted)]">
                  <th className="w-16 py-2.5 pr-2 font-medium whitespace-nowrap">
                    <SortHeaderButton
                      label="评级"
                      active={itemSort === "tier"}
                      dir={sortDir}
                      align="left"
                      onClick={() => handleSortClick("tier")}
                    />
                  </th>
                  <th className="py-2.5 pr-4 font-medium">装备</th>
                  <th className="w-20 py-2.5 px-2 text-right font-medium whitespace-nowrap">
                    <SortHeaderButton
                      label="均名"
                      active={itemSort === "avg_place"}
                      dir={sortDir}
                      align="right"
                      onClick={() => handleSortClick("avg_place")}
                    />
                  </th>
                  <th className="w-20 py-2.5 px-2 text-right font-medium whitespace-nowrap">
                    <SortHeaderButton
                      label="前四"
                      active={itemSort === "top4_rate"}
                      dir={sortDir}
                      align="right"
                      onClick={() => handleSortClick("top4_rate")}
                    />
                  </th>
                  <th className="w-20 py-2.5 px-2 text-right font-medium whitespace-nowrap">
                    <SortHeaderButton
                      label="吃鸡"
                      active={itemSort === "win_rate"}
                      dir={sortDir}
                      align="right"
                      onClick={() => handleSortClick("win_rate")}
                    />
                  </th>
                  <th className="w-20 py-2.5 pl-2 text-right font-medium whitespace-nowrap">
                    <SortHeaderButton
                      label="登场"
                      active={itemSort === "frequency"}
                      dir={sortDir}
                      align="right"
                      onClick={() => handleSortClick("frequency")}
                    />
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--color-line-subtle)]">
                {filteredItems.map((item) => (
                  <tr
                    key={item.api_name}
                    className="transition-[background-color] duration-150 hover:bg-[var(--color-surface)]"
                  >
                    <td className="py-2.5 pr-2 align-middle">
                      <TierBadge tier={item.tier} size="md" />
                    </td>
                    <td className="max-w-[340px] py-2.5 pr-4 align-middle">
                      <div className="flex items-baseline gap-2">
                        <span className="text-body font-semibold text-[var(--color-ink)]">
                          {item.name}
                        </span>
                        <ItemCategoryText category={item.category} />
                      </div>
                      {item.description && (
                        <div className="mt-0.5 truncate text-compact text-[var(--color-ink-muted)]">
                          {cleanHtmlText(item.description)}
                        </div>
                      )}
                    </td>
                    <td
                      className={`py-2.5 px-2 text-right align-middle text-body font-semibold tabular-nums ${avgPlaceColor(item.avg_place)}`}
                    >
                      {formatAvgPlace(item.avg_place)}
                    </td>
                    <td className="py-2.5 px-2 text-right align-middle text-compact tabular-nums text-[var(--color-ink)]">
                      {formatPercent(item.top4_rate, 1)}
                    </td>
                    <td className="py-2.5 px-2 text-right align-middle text-compact tabular-nums text-[var(--color-ink-secondary)]">
                      {formatPercent(item.win_rate, 1)}
                    </td>
                    <td className="py-2.5 pl-2 text-right align-middle text-compact tabular-nums text-[var(--color-ink-muted)]">
                      {formatPercent(item.frequency, 1)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      ) : (
        <div className="py-16 text-center text-body text-[var(--color-ink-muted)]">
          没有符合条件的装备
        </div>
      )}
    </div>
  );
}

function FilterMenu<T extends string>({
  ariaLabel,
  value,
  options,
  onChange,
}: {
  ariaLabel: string;
  value: T;
  options: { value: T; label: string }[];
  onChange: (next: T) => void;
}) {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    const onClickOutside = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousedown", onClickOutside);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mousedown", onClickOutside);
    };
  }, [open]);

  const currentLabel = options.find((opt) => opt.value === value)?.label ?? options[0]?.label;
  const isFiltered = value !== "ALL";

  return (
    <div ref={wrapRef} className="relative">
      <button
        type="button"
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className={`inline-flex h-9 items-center gap-2 rounded-lg border px-3 text-compact font-medium transition-[color,border-color,background-color] duration-150 ${
          open || isFiltered
            ? "border-[var(--color-line-strong)] bg-[var(--color-brass-wash)] text-[var(--color-brass-bright)]"
            : "border-[var(--color-line-subtle)] bg-[var(--color-surface)] text-[var(--color-ink)] hover:border-[var(--color-line-strong)]"
        }`}
      >
        <span>{currentLabel}</span>
        <ChevronDown
          className={`h-3.5 w-3.5 transition-[transform] duration-150 ${
            open ? "rotate-180 text-[var(--color-brass-bright)]" : "text-[var(--color-ink-muted)]"
          }`}
        />
      </button>

      {open && (
        <ul
          role="listbox"
          aria-label={ariaLabel}
          className="absolute top-[calc(100%+6px)] right-0 z-40 min-w-[124px] rounded-lg border border-[var(--color-line-strong)] bg-[var(--color-elevated)] p-1 shadow-[0_16px_36px_rgba(0,0,0,0.72)]"
        >
          {options.map((opt) => {
            const selected = opt.value === value;
            return (
              <li key={opt.value}>
                <button
                  type="button"
                  role="option"
                  aria-selected={selected}
                  onClick={() => {
                    onChange(opt.value);
                    setOpen(false);
                  }}
                  className={`flex w-full items-center justify-between gap-2 rounded-md px-2.5 py-1.5 text-left text-compact transition-[color,background-color] duration-150 ${
                    selected
                      ? "bg-[var(--color-brass-wash)] font-medium text-[var(--color-brass-bright)]"
                      : "text-[var(--color-ink-secondary)] hover:bg-[var(--color-surface)] hover:text-[var(--color-ink)]"
                  }`}
                >
                  <span>{opt.label}</span>
                  {selected && <Check className="h-3.5 w-3.5 shrink-0" />}
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

function SortHeaderButton({
  label,
  active,
  dir,
  align,
  onClick,
}: {
  label: string;
  active: boolean;
  dir: SortDir;
  align: "left" | "right";
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`inline-flex items-center gap-1 transition-[color] duration-150 ${
        align === "right" ? "justify-end" : "justify-start"
      } ${
        active
          ? "text-[var(--color-brass-bright)]"
          : "text-[var(--color-ink-muted)] hover:text-[var(--color-ink)]"
      }`}
    >
      <span>{label}</span>
      {active &&
        (dir === "asc" ? (
          <ArrowUp className="h-3.5 w-3.5" />
        ) : (
          <ArrowDown className="h-3.5 w-3.5" />
        ))}
    </button>
  );
}
