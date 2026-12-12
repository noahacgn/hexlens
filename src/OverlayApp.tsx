import { useEffect, useState } from "react";
import { api } from "./lib/api";
import { TierBadge } from "./components/TierBadge";
import type { OverlayPayload } from "./types/hexlens";
import {
  formatAvgPlace,
  formatPercent,
  formatTagLabel,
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
      {/* 顶部居中轻量提示 */}
      {payload.notice && (
        <div
          className="absolute left-1/2 w-max"
          style={{
            top: "5.5%",
            transform: "translateX(-50%)",
          }}
        >
          <div className="animate-overlay-in flex items-center gap-2.5 rounded-lg border border-[#d4af6a]/40 bg-[#0d0d0f]/94 px-4 py-2 text-compact font-medium text-[#f4f0e6] shadow-[0_12px_32px_rgba(0,0,0,0.78)]">
            <span className="h-3.5 w-0.5 rounded-full bg-[#d4af6a]" />
            <span>{payload.notice}</span>
          </div>
        </div>
      )}

      {!isNoticeOnly &&
        payload.slots.map((slot) => {
          const leftPct = Math.min(Math.max(slot.badge_anchor[0] * 100, 4), 96);
          const topPct = Math.min(Math.max(slot.badge_anchor[1] * 100, 6), 98);
          const tagsText = slot.tags.slice(0, 2).map(formatTagLabel).join(" · ");
          const roundsText =
            slot.rounds.length > 0 && slot.rounds.length < 3
              ? slot.rounds.join("/")
              : "";

          return (
            <div
              key={`${payload.run_id}-${slot.slot_index}`}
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
                    <div className="flex items-center gap-2 rounded-lg border border-[#d4af6a]/38 bg-[#0d0d0f]/94 px-2.5 py-1.5 shadow-[0_10px_30px_rgba(0,0,0,0.82)]">
                      <TierBadge tier={slot.tier} size="md" />
                      <div className="min-w-0 max-w-[148px]">
                        <div className="truncate text-compact font-semibold leading-tight text-[#f4f0e6]">
                          {slot.matched_name ?? "未识别"}
                        </div>
                        {slot.matched_name && (
                          <div className="mt-0.5 flex items-center gap-1.5 whitespace-nowrap text-compact leading-tight tabular-nums text-[#b5ad9e]">
                            <span>
                              均{" "}
                              <strong className="font-semibold text-[#ebd088]">
                                {formatAvgPlace(slot.avg_place)}
                              </strong>
                            </span>
                            <span className="text-[#6f685d]">·</span>
                            <span>
                              前四{" "}
                              <strong className="font-semibold text-[#f4f0e6]">
                                {formatPercent(slot.top4_rate, 0)}
                              </strong>
                            </span>
                          </div>
                        )}
                      </div>
                    </div>
                  ) : (
                    <div className="flex items-center gap-2.5 rounded-lg border border-[#d4af6a]/38 bg-[#0d0d0f]/94 px-3 py-2 shadow-[0_10px_30px_rgba(0,0,0,0.82)]">
                      <TierBadge tier={slot.tier} size="lg" />
                      <div className="min-w-0 max-w-[196px]">
                        <div className="truncate text-body font-semibold leading-snug text-[#f4f0e6]">
                          {slot.matched_name ?? "未识别"}
                        </div>
                        {slot.matched_name && (tagsText || roundsText) && (
                          <div className="mt-0.5 flex items-center gap-1.5 truncate text-compact leading-tight tabular-nums">
                            {tagsText && (
                              <span className="font-medium text-[#d4af6a]">{tagsText}</span>
                            )}
                            {tagsText && roundsText && (
                              <span className="text-[#6f685d]">·</span>
                            )}
                            {roundsText && (
                              <span className="text-[#b5ad9e]">{roundsText}</span>
                            )}
                          </div>
                        )}
                      </div>
                    </div>
                  )
                ) : (
                  <div className="rounded-lg border border-[#d4af6a]/42 bg-[#0d0d0f]/92 p-1 shadow-[0_10px_28px_rgba(0,0,0,0.82)]">
                    <TierBadge tier={slot.tier} size="lg" />
                  </div>
                )}
              </div>
            </div>
          );
        })}
    </div>
  );
}
