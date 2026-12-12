import { useEffect, useState } from "react";
import { api } from "./lib/api";
import { TierBadge } from "./components/TierBadge";
import type { OverlayPayload } from "./types/hexlens";
import {
  formatAvgPlace,
  formatPercent,
  formatTagLabel,
  ITEM_CATEGORY_LABELS,
  RARITY_LABELS,
} from "./types/hexlens";

export default function OverlayApp() {
  const [payload, setPayload] = useState<OverlayPayload | null>(null);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    api
      .onOverlayUpdate((next) => {
        setPayload(next);
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  if (!payload || !payload.visible || (payload.slots.length === 0 && !payload.notice)) {
    return null;
  }

  const isItemTask = payload.task_id === "item";
  const isNoticeOnly = payload.task_id === "none";

  return (
    <div className="pointer-events-none relative h-screen w-screen overflow-hidden bg-transparent select-none">
      {/* 顶部居中轻量提示（如普通对局画面误触快捷键未检测到符文或武器库） */}
      {payload.notice && (
        <div
          className="absolute left-1/2 w-max"
          style={{
            top: "5.5%",
            transform: "translateX(-50%)",
          }}
        >
          <div className="animate-overlay-in flex items-center gap-2 rounded-full border border-white/15 bg-[#090e1a]/90 px-4 py-1.5 text-xs font-medium text-slate-200 shadow-[0_8px_24px_rgba(0,0,0,0.65)] backdrop-blur-md">
            <span className="h-2 w-2 rounded-full bg-amber-400 shadow-[0_0_8px_rgba(251,191,36,0.8)]" />
            <span>{payload.notice}</span>
          </div>
        </div>
      )}

      {payload.slots.map((slot) => {
        const leftPct = Math.min(Math.max(slot.badge_anchor[0] * 100, 4), 96);
        const topPct = Math.min(Math.max(slot.badge_anchor[1] * 100, 6), 98);
        const tags = slot.tags.slice(0, 2).map(formatTagLabel);
        const roundsText =
          slot.rounds.length > 0 && slot.rounds.length < 3
            ? slot.rounds.join("/")
            : "";

        return (
          <div key={`${payload.run_id}-${slot.slot_index}`}>
            {/* 非选择界面误触时不展示无意义的“未匹配”徽章，仅在开启调试框时绘制识别框 */}
            {!isNoticeOnly && (
              <div
                className="absolute w-max"
                style={{
                  left: `${leftPct}%`,
                  top: `${topPct}%`,
                  transform: "translate(-50%, -100%)",
                }}
              >
                <div className="animate-overlay-in origin-bottom">
                  {payload.show_annotation ? (
                    isItemTask ? (
                      <div className="flex items-center gap-1.5 rounded-xl border border-amber-300/20 bg-[#090e1a]/93 px-2 py-1.5 shadow-[0_8px_28px_rgba(0,0,0,0.72)] backdrop-blur-md">
                        <TierBadge tier={slot.tier} size="md" />
                        <div className="min-w-0 max-w-[144px] pr-0.5">
                          <div className="truncate text-[13px] font-bold leading-tight text-white">
                            {slot.matched_name ?? "未匹配"}
                          </div>
                          <div className="mt-0.5 flex items-center gap-1 whitespace-nowrap text-[11px] leading-tight text-slate-300">
                            {slot.matched_name ? (
                              <>
                                <span className="text-slate-400">均名</span>
                                <span className="font-mono font-semibold text-amber-200">
                                  {formatAvgPlace(slot.avg_place)}
                                </span>
                                <span className="text-slate-600">·</span>
                                <span className="text-slate-400">前四</span>
                                <span className="font-mono font-semibold text-cyan-200">
                                  {formatPercent(slot.top4_rate, 0)}
                                </span>
                              </>
                            ) : (
                              <span className="truncate text-amber-300/90">
                                OCR: {slot.raw_ocr || "空"}
                              </span>
                            )}
                          </div>
                        </div>
                      </div>
                    ) : (
                      <div className="flex items-center gap-2 rounded-xl border border-white/15 bg-[#090e1a]/92 px-2.5 py-1.5 shadow-[0_8px_28px_rgba(0,0,0,0.65)] backdrop-blur-md">
                        <TierBadge tier={slot.tier} size="lg" />
                        <div className="min-w-0 max-w-[190px] pr-0.5">
                          <div className="truncate text-sm font-bold leading-snug text-white">
                            {slot.matched_name ?? "未匹配"}
                          </div>
                          <div className="mt-0.5 flex flex-wrap items-center gap-1 text-[11px] leading-tight text-slate-300">
                            {slot.matched_name ? (
                              <>
                                {tags.length > 0 && (
                                  <span className="rounded bg-cyan-500/20 px-1 py-0.2 text-cyan-200">
                                    {tags.join("·")}
                                  </span>
                                )}
                                {roundsText && (
                                  <span className="rounded bg-amber-400/20 px-1 py-0.2 text-amber-200">
                                    {roundsText}
                                  </span>
                                )}
                                {slot.confidence < 0.85 && (
                                  <span className="text-amber-300/90">
                                    {Math.round(slot.confidence * 100)}%
                                  </span>
                                )}
                              </>
                            ) : (
                              <span className="truncate text-amber-300/90">
                                OCR: {slot.raw_ocr || "空"}
                              </span>
                            )}
                          </div>
                        </div>
                      </div>
                    )
                  ) : (
                    <div className="rounded-xl border border-white/20 bg-[#090e1a]/88 p-1 shadow-[0_8px_24px_rgba(0,0,0,0.65)]">
                      <TierBadge tier={slot.tier} size="lg" />
                    </div>
                  )}
                </div>
              </div>
            )}

            {/* 可选调试识别框 */}
            {payload.show_debug_boxes && (
              <div
                className="absolute border-2 border-dashed border-cyan-400/90 bg-cyan-500/8"
                style={{
                  left: `${slot.name_box.x1 * 100}%`,
                  top: `${slot.name_box.y1 * 100}%`,
                  width: `${(slot.name_box.x2 - slot.name_box.x1) * 100}%`,
                  height: `${(slot.name_box.y2 - slot.name_box.y1) * 100}%`,
                }}
              >
                <div className="absolute top-full left-0 mt-1 whitespace-nowrap rounded bg-black/85 px-1.5 py-0.5 font-mono text-[11px] text-cyan-200">
                  OCR: {slot.raw_ocr || "<空>"} ·{" "}
                  {isItemTask
                    ? slot.item_category
                      ? ITEM_CATEGORY_LABELS[slot.item_category]
                      : "装备"
                    : RARITY_LABELS[slot.detected_rarity]}{" "}
                  · {Math.round(slot.confidence * 100)}%
                </div>
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}
