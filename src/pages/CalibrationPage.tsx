import { useCallback, useEffect, useRef, useState } from "react";
import {
  Camera,
  Check,
  Eye,
  ImagePlus,
  RotateCcw,
  Save,
  ScanSearch,
} from "lucide-react";
import { api } from "../lib/api";
import { RarityChip, TierBadge } from "../components/TierBadge";
import type {
  AugmentSlotRegion,
  RecognitionRunResult,
  RelativeBox,
} from "../types/hexlens";
import { RARITY_LABELS } from "../types/hexlens";

interface CalibrationPageProps {
  regions: AugmentSlotRegion[];
  onSaveRegions: (next: AugmentSlotRegion[]) => Promise<void>;
  onResetDefault: () => Promise<AugmentSlotRegion[]>;
  onNotify: (msg: string, isError?: boolean) => void;
}

type EditLayer = "name_box" | "icon_box";

interface DragState {
  slotIndex: number;
  mode: "move" | "resize";
  startClientX: number;
  startClientY: number;
  originBox: RelativeBox;
  canvasWidth: number;
  canvasHeight: number;
}

const SLOT_COLORS = [
  { border: "border-cyan-400", bg: "bg-cyan-400/15", tag: "bg-cyan-500 text-slate-950" },
  { border: "border-amber-400", bg: "bg-amber-400/15", tag: "bg-amber-400 text-slate-950" },
  { border: "border-fuchsia-400", bg: "bg-fuchsia-400/15", tag: "bg-fuchsia-400 text-slate-950" },
];

export function CalibrationPage({
  regions,
  onSaveRegions,
  onResetDefault,
  onNotify,
}: CalibrationPageProps) {
  const [draftRegions, setDraftRegions] = useState<AugmentSlotRegion[]>(regions);
  const [dirty, setDirty] = useState(false);
  const [layer, setLayer] = useState<EditLayer>("name_box");
  const [imageUrl, setImageUrl] = useState<string | null>(null);
  const [imageMeta, setImageMeta] = useState<string>("尚未加载截图");
  const [capturing, setCapturing] = useState(false);
  const [testing, setTesting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [showOnOverlay, setShowOnOverlay] = useState(false);
  const [testResult, setTestResult] = useState<RecognitionRunResult | null>(null);

  const canvasRef = useRef<HTMLDivElement | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const dragRef = useRef<DragState | null>(null);

  useEffect(() => {
    setDraftRegions(regions);
    setDirty(false);
  }, [regions]);

  const updateBox = useCallback(
    (slotIndex: number, nextBox: RelativeBox) => {
      setDraftRegions((prev) =>
        prev.map((slot, idx) => {
          if (idx !== slotIndex) return slot;
          if (layer === "name_box") {
            const centerX = Number(((nextBox.x1 + nextBox.x2) / 2).toFixed(4));
            return {
              ...slot,
              name_box: nextBox,
              badge_anchor: [centerX, slot.badge_anchor[1]],
            };
          }
          return {
            ...slot,
            icon_box: nextBox,
          };
        }),
      );
      setDirty(true);
    },
    [layer],
  );

  useEffect(() => {
    const onPointerMove = (e: PointerEvent) => {
      const drag = dragRef.current;
      if (!drag) return;
      const dx = (e.clientX - drag.startClientX) / drag.canvasWidth;
      const dy = (e.clientY - drag.startClientY) / drag.canvasHeight;
      const o = drag.originBox;

      if (drag.mode === "move") {
        const w = o.x2 - o.x1;
        const h = o.y2 - o.y1;
        const nx1 = Math.min(Math.max(o.x1 + dx, 0), 1 - w);
        const ny1 = Math.min(Math.max(o.y1 + dy, 0), 1 - h);
        updateBox(drag.slotIndex, {
          x1: Number(nx1.toFixed(4)),
          y1: Number(ny1.toFixed(4)),
          x2: Number((nx1 + w).toFixed(4)),
          y2: Number((ny1 + h).toFixed(4)),
        });
      } else {
        const nx2 = Math.min(Math.max(o.x2 + dx, o.x1 + 0.02), 1);
        const ny2 = Math.min(Math.max(o.y2 + dy, o.y1 + 0.015), 1);
        updateBox(drag.slotIndex, {
          x1: o.x1,
          y1: o.y1,
          x2: Number(nx2.toFixed(4)),
          y2: Number(ny2.toFixed(4)),
        });
      }
    };

    const onPointerUp = () => {
      dragRef.current = null;
    };

    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    return () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerUp);
    };
  }, [updateBox]);

  const startDrag = (
    e: React.PointerEvent,
    slotIndex: number,
    mode: "move" | "resize",
  ) => {
    e.preventDefault();
    e.stopPropagation();
    const rect = canvasRef.current?.getBoundingClientRect();
    if (!rect || rect.width === 0 || rect.height === 0) return;

    const originBox = draftRegions[slotIndex][layer];
    dragRef.current = {
      slotIndex,
      mode,
      startClientX: e.clientX,
      startClientY: e.clientY,
      originBox,
      canvasWidth: rect.width,
      canvasHeight: rect.height,
    };
  };

  const handleCaptureLive = async () => {
    setCapturing(true);
    try {
      const snap = await api.captureCalibrationSnapshot();
      setImageUrl(snap.data_url);
      setImageMeta(`${snap.source_label} · ${snap.width}×${snap.height}`);
      setTestResult(null);
      onNotify("已抓取当前游戏窗口画面");
    } catch (err) {
      onNotify(String(err), true);
    } finally {
      setCapturing(false);
    }
  };

  const loadLocalFile = (file: File) => {
    const reader = new FileReader();
    reader.onload = () => {
      const dataUrl = String(reader.result || "");
      setImageUrl(dataUrl);
      setImageMeta(`本地截图 · ${file.name}`);
      setTestResult(null);
    };
    reader.readAsDataURL(file);
  };

  const handleRunTest = async () => {
    if (!imageUrl) {
      onNotify("请先抓取游戏画面或导入一张本地截图", true);
      return;
    }
    setTesting(true);
    try {
      const res = await api.recognizeImageBase64(imageUrl, draftRegions, showOnOverlay);
      setTestResult(res);
      onNotify(`模拟识别完成，耗时 ${res.elapsed_ms} ms`);
    } catch (err) {
      onNotify(String(err), true);
    } finally {
      setTesting(false);
    }
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      await onSaveRegions(draftRegions);
      setDirty(false);
      onNotify("识别区域坐标已保存生效");
    } catch (err) {
      onNotify(String(err), true);
    } finally {
      setSaving(false);
    }
  };

  const handleReset = async () => {
    const defaults = await onResetDefault();
    setDraftRegions(defaults);
    setDirty(true);
    onNotify("已载入默认 16:9 坐标，点击保存即可生效");
  };

  return (
    <div className="space-y-4">
      {/* Header & Controls */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold text-white">可视化识别校准</h1>
          <p className="text-xs text-slate-400">
            适配带鱼屏、16:10 或 S19 新版 UI：拖拽方框对准 3 张强化符文标题即可，坐标按比例自动适应所有分辨率。
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={capturing}
            onClick={handleCaptureLive}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-900 px-3 py-2 text-xs font-medium text-slate-200 transition hover:border-cyan-500/50 hover:text-cyan-200 disabled:opacity-50"
          >
            <Camera className="h-3.5 w-3.5 text-cyan-400" />
            {capturing ? "抓帧中..." : "抓取游戏画面"}
          </button>

          <button
            type="button"
            onClick={() => fileInputRef.current?.click()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-900 px-3 py-2 text-xs font-medium text-slate-200 transition hover:border-slate-500 hover:text-white"
          >
            <ImagePlus className="h-3.5 w-3.5 text-amber-400" />
            导入本地截图
          </button>
          <input
            ref={fileInputRef}
            type="file"
            accept="image/png,image/jpeg,image/bmp,image/webp"
            className="hidden"
            onChange={(e) => {
              const file = e.target.files?.[0];
              if (file) loadLocalFile(file);
              e.target.value = "";
            }}
          />

          <button
            type="button"
            onClick={handleReset}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-800 bg-slate-900/60 px-3 py-2 text-xs text-slate-400 transition hover:border-slate-600 hover:text-slate-200"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            恢复默认
          </button>

          <button
            type="button"
            disabled={saving || !dirty}
            onClick={handleSave}
            className="inline-flex items-center gap-1.5 rounded-xl bg-cyan-500 px-3.5 py-2 text-xs font-semibold text-slate-950 transition hover:bg-cyan-400 disabled:cursor-not-allowed disabled:opacity-45"
          >
            {dirty ? <Save className="h-3.5 w-3.5" /> : <Check className="h-3.5 w-3.5" />}
            {saving ? "保存中..." : dirty ? "保存坐标" : "已保存"}
          </button>
        </div>
      </div>

      {/* Layer Switch + Test Action Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-800/80 bg-[#0d131f] px-4 py-2.5 text-xs">
        <div className="flex items-center gap-2">
          <span className="text-slate-400">当前编辑层：</span>
          <button
            type="button"
            onClick={() => setLayer("name_box")}
            className={`rounded-lg px-2.5 py-1 font-medium transition ${
              layer === "name_box"
                ? "bg-cyan-500/20 text-cyan-200 ring-1 ring-cyan-400/40"
                : "text-slate-400 hover:text-slate-200"
            }`}
          >
            符文名称 OCR 框（主）
          </button>
          <button
            type="button"
            onClick={() => setLayer("icon_box")}
            className={`rounded-lg px-2.5 py-1 font-medium transition ${
              layer === "icon_box"
                ? "bg-amber-400/20 text-amber-200 ring-1 ring-amber-400/40"
                : "text-slate-400 hover:text-slate-200"
            }`}
          >
            图标阶位取色框（辅）
          </button>
          <span className="ml-2 text-slate-500">{imageMeta}</span>
        </div>

        <div className="flex items-center gap-3">
          <label className="inline-flex cursor-pointer items-center gap-1.5 text-slate-300">
            <input
              type="checkbox"
              checked={showOnOverlay}
              onChange={(e) => setShowOnOverlay(e.target.checked)}
              className="rounded border-slate-600 bg-slate-900 accent-cyan-400"
            />
            <Eye className="h-3.5 w-3.5 text-cyan-400" />
            同时在桌面悬浮层预览
          </label>
          <button
            type="button"
            disabled={!imageUrl || testing}
            onClick={handleRunTest}
            className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-500/90 px-3 py-1.5 font-semibold text-slate-950 transition hover:bg-emerald-400 disabled:cursor-not-allowed disabled:opacity-45"
          >
            <ScanSearch className="h-3.5 w-3.5" />
            {testing ? "测试中..." : "模拟 OCR 测试"}
          </button>
        </div>
      </div>

      {/* Interactive Canvas */}
      <div
        onDragOver={(e) => e.preventDefault()}
        onDrop={(e) => {
          e.preventDefault();
          const file = e.dataTransfer.files?.[0];
          if (file && file.type.startsWith("image/")) {
            loadLocalFile(file);
          }
        }}
        className="overflow-hidden rounded-2xl border border-slate-800 bg-[#070a10] p-2"
      >
        {imageUrl ? (
          <div
            ref={canvasRef}
            className="relative mx-auto w-full select-none overflow-hidden rounded-xl"
          >
            <img
              src={imageUrl}
              alt="校准截图"
              draggable={false}
              className="block h-auto w-full object-contain"
            />

            {/* 非当前层做淡化参考线 */}
            {draftRegions.map((slot, idx) => {
              const otherBox = layer === "name_box" ? slot.icon_box : slot.name_box;
              return (
                <div
                  key={`ref-${idx}`}
                  className="pointer-events-none absolute border border-dashed border-white/25"
                  style={{
                    left: `${otherBox.x1 * 100}%`,
                    top: `${otherBox.y1 * 100}%`,
                    width: `${(otherBox.x2 - otherBox.x1) * 100}%`,
                    height: `${(otherBox.y2 - otherBox.y1) * 100}%`,
                  }}
                />
              );
            })}

            {/* 当前编辑层：可拖拽 + 右下角缩放 */}
            {draftRegions.map((slot, idx) => {
              const box = slot[layer];
              const color = SLOT_COLORS[idx % SLOT_COLORS.length];
              const matched = testResult?.slots[idx];

              return (
                <div
                  key={`edit-${idx}`}
                  onPointerDown={(e) => startDrag(e, idx, "move")}
                  className={`absolute cursor-move border-2 ${color.border} ${color.bg}`}
                  style={{
                    left: `${box.x1 * 100}%`,
                    top: `${box.y1 * 100}%`,
                    width: `${(box.x2 - box.x1) * 100}%`,
                    height: `${(box.y2 - box.y1) * 100}%`,
                  }}
                >
                  <div
                    className={`pointer-events-none absolute -top-5 left-0 whitespace-nowrap rounded px-1.5 py-0.5 text-[10px] font-bold ${color.tag}`}
                  >
                    #{idx + 1} {layer === "name_box" ? "标题" : "图标"}
                    {matched?.matched_name ? ` · ${matched.tier} ${matched.matched_name}` : ""}
                  </div>

                  {/* 右下角缩放手柄 */}
                  <div
                    onPointerDown={(e) => startDrag(e, idx, "resize")}
                    title="拖动调整选框大小"
                    className="absolute -right-1.5 -bottom-1.5 h-3.5 w-3.5 cursor-nwse-resize rounded-sm border border-slate-950 bg-white shadow"
                  />
                </div>
              );
            })}
          </div>
        ) : (
          <div className="flex aspect-video w-full flex-col items-center justify-center rounded-xl border border-dashed border-slate-800 bg-[#0a0f1a] text-center">
            <ImagePlus className="h-10 w-10 text-slate-600" />
            <p className="mt-3 text-sm font-medium text-slate-300">
              拖入一张 S19 强化符文截图，或点击上方“抓取游戏画面 / 导入本地截图”
            </p>
            <p className="mt-1 text-xs text-slate-500">
              支持在不启动游戏的情况下完整测试 Windows 原生 OCR、模糊匹配和悬浮层展示效果
            </p>
          </div>
        )}
      </div>

      {/* Live Test Output */}
      {testResult && (
        <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
          {testResult.slots.map((slot) => (
            <div
              key={slot.slot_index}
              className="rounded-xl border border-slate-800 bg-[#0d131f] p-3.5 text-xs"
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <TierBadge tier={slot.tier} size="md" />
                  <div>
                    <div className="text-sm font-bold text-white">
                      {slot.matched_name ?? "未匹配"}
                    </div>
                    <div className="mt-0.5 flex items-center gap-1.5">
                      <RarityChip rarity={slot.rarity} />
                      <span className="text-slate-400">
                        置信度 {Math.round(slot.confidence * 100)}%
                      </span>
                    </div>
                  </div>
                </div>
                <span className="font-mono text-slate-500">#{slot.slot_index + 1}</span>
              </div>
              <div className="mt-2.5 space-y-1 border-t border-slate-800/80 pt-2 font-mono text-[11px] text-slate-400">
                <div className="truncate">OCR 文本: {slot.raw_ocr || "<空>"}</div>
                <div>图标色系: {RARITY_LABELS[slot.detected_rarity]}</div>
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
