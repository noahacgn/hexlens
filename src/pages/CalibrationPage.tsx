import { useCallback, useEffect, useRef, useState } from "react";
import {
  Camera,
  Check,
  Eye,
  ImagePlus,
  RotateCcw,
  Save,
  ScanSearch,
  Shield,
  Sparkles,
} from "lucide-react";
import { api } from "../lib/api";
import { ItemCategoryChip, RarityChip, TierBadge } from "../components/TierBadge";
import type {
  ArmoryRegion,
  AugmentSlotRegion,
  RecognitionRunResult,
  RelativeBox,
} from "../types/hexlens";
import {
  formatAvgPlace,
  formatPercent,
  ITEM_CATEGORY_LABELS,
  RARITY_LABELS,
} from "../types/hexlens";

interface CalibrationPageProps {
  regions: AugmentSlotRegion[];
  armoryRegion: ArmoryRegion;
  onSaveRegions: (next: AugmentSlotRegion[]) => Promise<void>;
  onSaveArmoryRegion: (next: ArmoryRegion) => Promise<void>;
  onResetDefaultRegions: () => Promise<AugmentSlotRegion[]>;
  onResetDefaultArmoryRegion: () => Promise<ArmoryRegion>;
  onNotify: (msg: string, isError?: boolean) => void;
}

type CalibrationTarget = "augment" | "armory";
type AugmentEditLayer = "name_box" | "icon_box";
type ArmoryEditLayer = "panel_box" | "name_band";

interface DragState {
  target: CalibrationTarget;
  slotIndex: number;
  armoryLayer: ArmoryEditLayer;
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
  armoryRegion,
  onSaveRegions,
  onSaveArmoryRegion,
  onResetDefaultRegions,
  onResetDefaultArmoryRegion,
  onNotify,
}: CalibrationPageProps) {
  const [target, setTarget] = useState<CalibrationTarget>("augment");
  const [draftRegions, setDraftRegions] = useState<AugmentSlotRegion[]>(regions);
  const [draftArmory, setDraftArmory] = useState<ArmoryRegion>(armoryRegion);
  const [augmentDirty, setAugmentDirty] = useState(false);
  const [armoryDirty, setArmoryDirty] = useState(false);

  const [augmentLayer, setAugmentLayer] = useState<AugmentEditLayer>("name_box");
  const [armoryLayer, setArmoryLayer] = useState<ArmoryEditLayer>("panel_box");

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
    setAugmentDirty(false);
  }, [regions]);

  useEffect(() => {
    setDraftArmory(armoryRegion);
    setArmoryDirty(false);
  }, [armoryRegion]);

  const activeDirty = target === "augment" ? augmentDirty : armoryDirty;

  const updateAugmentBox = useCallback(
    (slotIndex: number, nextBox: RelativeBox) => {
      setDraftRegions((prev) =>
        prev.map((slot, idx) => {
          if (idx !== slotIndex) return slot;
          if (augmentLayer === "name_box") {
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
      setAugmentDirty(true);
    },
    [augmentLayer],
  );

  const updateArmoryBox = useCallback((field: ArmoryEditLayer, nextBox: RelativeBox) => {
    setDraftArmory((prev) => {
      if (field === "panel_box") {
        const nextBadgeY = Number(Math.max(0.05, nextBox.y1 - 0.034).toFixed(4));
        return {
          ...prev,
          panel_box: nextBox,
          badge_y: nextBadgeY,
        };
      }
      return {
        ...prev,
        name_band: nextBox,
      };
    });
    setArmoryDirty(true);
  }, []);

  useEffect(() => {
    const onPointerMove = (e: PointerEvent) => {
      const drag = dragRef.current;
      if (!drag) return;
      const dx = (e.clientX - drag.startClientX) / drag.canvasWidth;
      const dy = (e.clientY - drag.startClientY) / drag.canvasHeight;
      const o = drag.originBox;

      let nextBox: RelativeBox;
      if (drag.mode === "move") {
        const w = o.x2 - o.x1;
        const h = o.y2 - o.y1;
        const nx1 = Math.min(Math.max(o.x1 + dx, 0), 1 - w);
        const ny1 = Math.min(Math.max(o.y1 + dy, 0), 1 - h);
        nextBox = {
          x1: Number(nx1.toFixed(4)),
          y1: Number(ny1.toFixed(4)),
          x2: Number((nx1 + w).toFixed(4)),
          y2: Number((ny1 + h).toFixed(4)),
        };
      } else {
        const minW = drag.target === "armory" ? 0.2 : 0.02;
        const minH = drag.target === "armory" && drag.armoryLayer === "panel_box" ? 0.05 : 0.015;
        const nx2 = Math.min(Math.max(o.x2 + dx, o.x1 + minW), 1);
        const ny2 = Math.min(Math.max(o.y2 + dy, o.y1 + minH), 1);
        nextBox = {
          x1: o.x1,
          y1: o.y1,
          x2: Number(nx2.toFixed(4)),
          y2: Number(ny2.toFixed(4)),
        };
      }

      if (drag.target === "augment") {
        updateAugmentBox(drag.slotIndex, nextBox);
      } else {
        updateArmoryBox(drag.armoryLayer, nextBox);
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
  }, [updateAugmentBox, updateArmoryBox]);

  const startAugmentDrag = (
    e: React.PointerEvent,
    slotIndex: number,
    mode: "move" | "resize",
  ) => {
    e.preventDefault();
    e.stopPropagation();
    const rect = canvasRef.current?.getBoundingClientRect();
    if (!rect || rect.width === 0 || rect.height === 0) return;

    const originBox = draftRegions[slotIndex][augmentLayer];
    dragRef.current = {
      target: "augment",
      slotIndex,
      armoryLayer: "panel_box",
      mode,
      startClientX: e.clientX,
      startClientY: e.clientY,
      originBox,
      canvasWidth: rect.width,
      canvasHeight: rect.height,
    };
  };

  const startArmoryDrag = (
    e: React.PointerEvent,
    field: ArmoryEditLayer,
    mode: "move" | "resize",
  ) => {
    e.preventDefault();
    e.stopPropagation();
    const rect = canvasRef.current?.getBoundingClientRect();
    if (!rect || rect.width === 0 || rect.height === 0) return;

    const originBox = draftArmory[field];
    dragRef.current = {
      target: "armory",
      slotIndex: 0,
      armoryLayer: field,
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
      const res = await api.recognizeImageBase64(imageUrl, {
        mode: target === "augment" ? "augment" : "item",
        regions: draftRegions,
        armoryRegion: draftArmory,
        showOnOverlay,
      });
      setTestResult(res);
      const label = target === "augment" ? "强化符文" : `装备武器库（${res.slots.length} 槽）`;
      onNotify(`${label}模拟识别完成，耗时 ${res.elapsed_ms} ms`);
    } catch (err) {
      onNotify(String(err), true);
    } finally {
      setTesting(false);
    }
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      if (target === "augment") {
        await onSaveRegions(draftRegions);
        setAugmentDirty(false);
      } else {
        await onSaveArmoryRegion(draftArmory);
        setArmoryDirty(false);
      }
      onNotify("识别区域坐标已保存生效");
    } catch (err) {
      onNotify(String(err), true);
    } finally {
      setSaving(false);
    }
  };

  const handleReset = async () => {
    if (target === "augment") {
      const defaults = await onResetDefaultRegions();
      setDraftRegions(defaults);
      setAugmentDirty(true);
    } else {
      const defaults = await onResetDefaultArmoryRegion();
      setDraftArmory(defaults);
      setArmoryDirty(true);
    }
    onNotify("已载入默认 16:9 坐标，点击保存即可生效");
  };

  const armoryTestMatchesTarget = testResult && testResult.task_id === "item";
  const augmentTestMatchesTarget = testResult && testResult.task_id === "augment";

  return (
    <div className="space-y-4">
      {/* Header & Controls */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold text-white">可视化识别校准</h1>
          <p className="text-xs text-slate-400">
            适配带鱼屏、16:10 或 S19 UI 微调：支持分别校准强化符文 3 槽与底部武器库基准区（自动适配 3/4/5 选 1 卡片）。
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
            disabled={saving || !activeDirty}
            onClick={handleSave}
            className="inline-flex items-center gap-1.5 rounded-xl bg-cyan-500 px-3.5 py-2 text-xs font-semibold text-slate-950 transition hover:bg-cyan-400 disabled:cursor-not-allowed disabled:opacity-45"
          >
            {activeDirty ? <Save className="h-3.5 w-3.5" /> : <Check className="h-3.5 w-3.5" />}
            {saving ? "保存中..." : activeDirty ? "保存坐标" : "已保存"}
          </button>
        </div>
      </div>

      {/* Target Mode Switch + Layer Switch + Test Action Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-800/80 bg-[#0d131f] px-4 py-2.5 text-xs">
        <div className="flex flex-wrap items-center gap-2.5">
          <div className="inline-flex rounded-lg border border-slate-800 bg-slate-950/70 p-0.5">
            <button
              type="button"
              onClick={() => {
                setTarget("augment");
                setTestResult(null);
              }}
              className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 font-semibold transition ${
                target === "augment"
                  ? "bg-cyan-500/20 text-cyan-200 ring-1 ring-cyan-400/40"
                  : "text-slate-400 hover:text-slate-200"
              }`}
            >
              <Sparkles className="h-3 w-3" />
              强化符文 (3 槽)
            </button>
            <button
              type="button"
              onClick={() => {
                setTarget("armory");
                setTestResult(null);
              }}
              className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 font-semibold transition ${
                target === "armory"
                  ? "bg-amber-400/20 text-amber-200 ring-1 ring-amber-400/40"
                  : "text-slate-400 hover:text-slate-200"
              }`}
            >
              <Shield className="h-3 w-3" />
              装备武器库 (3/4/5 槽)
            </button>
          </div>

          <span className="text-slate-600">|</span>

          {target === "augment" ? (
            <>
              <button
                type="button"
                onClick={() => setAugmentLayer("name_box")}
                className={`rounded-lg px-2.5 py-1 font-medium transition ${
                  augmentLayer === "name_box"
                    ? "bg-cyan-500/20 text-cyan-200 ring-1 ring-cyan-400/40"
                    : "text-slate-400 hover:text-slate-200"
                }`}
              >
                符文名称 OCR 框（主）
              </button>
              <button
                type="button"
                onClick={() => setAugmentLayer("icon_box")}
                className={`rounded-lg px-2.5 py-1 font-medium transition ${
                  augmentLayer === "icon_box"
                    ? "bg-amber-400/20 text-amber-200 ring-1 ring-amber-400/40"
                    : "text-slate-400 hover:text-slate-200"
                }`}
              >
                图标阶位取色框（辅）
              </button>
            </>
          ) : (
            <>
              <button
                type="button"
                onClick={() => setArmoryLayer("panel_box")}
                className={`rounded-lg px-2.5 py-1 font-medium transition ${
                  armoryLayer === "panel_box"
                    ? "bg-amber-400/20 text-amber-200 ring-1 ring-amber-400/40"
                    : "text-slate-400 hover:text-slate-200"
                }`}
              >
                武器库卡片总区（探测 3/4/5 槽）
              </button>
              <button
                type="button"
                onClick={() => setArmoryLayer("name_band")}
                className={`rounded-lg px-2.5 py-1 font-medium transition ${
                  armoryLayer === "name_band"
                    ? "bg-cyan-500/20 text-cyan-200 ring-1 ring-cyan-400/40"
                    : "text-slate-400 hover:text-slate-200"
                }`}
              >
                装备名称文字带（OCR 裁剪）
              </button>
              <label className="inline-flex items-center gap-1.5 text-slate-400">
                <span>徽章线 Y</span>
                <input
                  type="range"
                  min={0.65}
                  max={0.86}
                  step={0.002}
                  value={draftArmory.badge_y}
                  onChange={(e) => {
                    setDraftArmory((prev) => ({
                      ...prev,
                      badge_y: Number(e.target.value),
                    }));
                    setArmoryDirty(true);
                  }}
                  className="w-20 accent-amber-400"
                />
                <span className="font-mono text-[11px] text-amber-300">
                  {(draftArmory.badge_y * 100).toFixed(1)}%
                </span>
              </label>
            </>
          )}

          <span className="text-slate-500">{imageMeta}</span>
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

            {target === "augment" ? (
              <>
                {/* 强化符文：非当前层淡化参考线 */}
                {draftRegions.map((slot, idx) => {
                  const otherBox = augmentLayer === "name_box" ? slot.icon_box : slot.name_box;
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

                {/* 强化符文：当前编辑层可拖拽 + 右下角缩放 */}
                {draftRegions.map((slot, idx) => {
                  const box = slot[augmentLayer];
                  const color = SLOT_COLORS[idx % SLOT_COLORS.length];
                  const matched = augmentTestMatchesTarget ? testResult.slots[idx] : undefined;

                  return (
                    <div
                      key={`edit-${idx}`}
                      onPointerDown={(e) => startAugmentDrag(e, idx, "move")}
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
                        #{idx + 1} {augmentLayer === "name_box" ? "标题" : "图标"}
                        {matched?.matched_name ? ` · ${matched.tier} ${matched.matched_name}` : ""}
                      </div>

                      <div
                        onPointerDown={(e) => startAugmentDrag(e, idx, "resize")}
                        title="拖动调整选框大小"
                        className="absolute -right-1.5 -bottom-1.5 h-3.5 w-3.5 cursor-nwse-resize rounded-sm border border-slate-950 bg-white shadow"
                      />
                    </div>
                  );
                })}
              </>
            ) : (
              <>
                {/* 装备武器库：徽章悬浮基准线 */}
                <div
                  className="pointer-events-none absolute right-0 left-0 border-t border-dashed border-amber-300/70"
                  style={{ top: `${draftArmory.badge_y * 100}%` }}
                >
                  <span className="absolute right-2 -top-4 rounded bg-amber-400/90 px-1.5 py-0.5 text-[10px] font-bold text-slate-950">
                    悬浮徽章锚线 ({(draftArmory.badge_y * 100).toFixed(1)}%)
                  </span>
                </div>

                {/* 非当前编辑层淡化参考线 */}
                {(() => {
                  const refBox =
                    armoryLayer === "panel_box" ? draftArmory.name_band : draftArmory.panel_box;
                  return (
                    <div
                      className="pointer-events-none absolute border border-dashed border-white/30"
                      style={{
                        left: `${refBox.x1 * 100}%`,
                        top: `${refBox.y1 * 100}%`,
                        width: `${(refBox.x2 - refBox.x1) * 100}%`,
                        height: `${(refBox.y2 - refBox.y1) * 100}%`,
                      }}
                    />
                  );
                })()}

                {/* 模拟测试后，绘制视觉自动探测出的各个卡槽 OCR 框 */}
                {armoryTestMatchesTarget &&
                  testResult.slots.map((slot) => (
                    <div
                      key={`det-${slot.slot_index}`}
                      className="pointer-events-none absolute border-2 border-emerald-400 bg-emerald-400/12"
                      style={{
                        left: `${slot.name_box.x1 * 100}%`,
                        top: `${slot.name_box.y1 * 100}%`,
                        width: `${(slot.name_box.x2 - slot.name_box.x1) * 100}%`,
                        height: `${(slot.name_box.y2 - slot.name_box.y1) * 100}%`,
                      }}
                    >
                      <div className="absolute -top-5 left-0 whitespace-nowrap rounded bg-emerald-400 px-1.5 py-0.5 text-[10px] font-bold text-slate-950">
                        #{slot.slot_index + 1} {slot.tier}{" "}
                        {slot.matched_name ?? slot.raw_ocr ?? "未匹配"}
                      </div>
                    </div>
                  ))}

                {/* 武器库当前编辑层（panel_box 或 name_band） */}
                {(() => {
                  const activeBox = draftArmory[armoryLayer];
                  const isPanel = armoryLayer === "panel_box";
                  return (
                    <div
                      onPointerDown={(e) => startArmoryDrag(e, armoryLayer, "move")}
                      className={`absolute cursor-move border-2 ${
                        isPanel
                          ? "border-amber-400 bg-amber-400/10"
                          : "border-cyan-400 bg-cyan-400/15"
                      }`}
                      style={{
                        left: `${activeBox.x1 * 100}%`,
                        top: `${activeBox.y1 * 100}%`,
                        width: `${(activeBox.x2 - activeBox.x1) * 100}%`,
                        height: `${(activeBox.y2 - activeBox.y1) * 100}%`,
                      }}
                    >
                      <div
                        className={`pointer-events-none absolute -top-5 left-0 whitespace-nowrap rounded px-1.5 py-0.5 text-[10px] font-bold ${
                          isPanel
                            ? "bg-amber-400 text-slate-950"
                            : "bg-cyan-400 text-slate-950"
                        }`}
                      >
                        {isPanel
                          ? "武器库卡片总区（自动探测 3/4/5 槽）"
                          : "装备名称文字带（OCR 裁剪）"}
                      </div>

                      <div
                        onPointerDown={(e) => startArmoryDrag(e, armoryLayer, "resize")}
                        title="拖动调整选框大小"
                        className="absolute -right-1.5 -bottom-1.5 h-3.5 w-3.5 cursor-nwse-resize rounded-sm border border-slate-950 bg-white shadow"
                      />
                    </div>
                  );
                })()}
              </>
            )}
          </div>
        ) : (
          <div className="flex aspect-video w-full flex-col items-center justify-center rounded-xl border border-dashed border-slate-800 bg-[#0a0f1a] text-center">
            <ImagePlus className="h-10 w-10 text-slate-600" />
            <p className="mt-3 text-sm font-medium text-slate-300">
              拖入一张 S19 强化符文或装备武器库截图，或点击上方“抓取游戏画面 / 导入本地截图”
            </p>
            <p className="mt-1 text-xs text-slate-500">
              支持在不启动游戏的情况下完整测试 Windows 原生 OCR、动态卡槽探测和悬浮层展示效果
            </p>
          </div>
        )}
      </div>

      {/* Live Test Output */}
      {testResult && (
        <div
          className={
            testResult.slots.length >= 5
              ? "grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-5"
              : testResult.slots.length === 4
                ? "grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-4"
                : "grid grid-cols-1 gap-3 md:grid-cols-3"
          }
        >
          {testResult.slots.map((slot) => (
            <div
              key={slot.slot_index}
              className="rounded-xl border border-slate-800 bg-[#0d131f] p-3.5 text-xs"
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2 min-w-0">
                  <TierBadge tier={slot.tier} size="md" />
                  <div className="min-w-0">
                    <div className="truncate text-sm font-bold text-white">
                      {slot.matched_name ?? "未匹配"}
                    </div>
                    <div className="mt-0.5 flex flex-wrap items-center gap-1.5">
                      {testResult.task_id === "item" ? (
                        slot.item_category && (
                          <ItemCategoryChip category={slot.item_category} />
                        )
                      ) : (
                        <RarityChip rarity={slot.rarity} />
                      )}
                      <span className="text-slate-400">
                        置信度 {Math.round(slot.confidence * 100)}%
                      </span>
                    </div>
                  </div>
                </div>
                <span className="shrink-0 font-mono text-slate-500">#{slot.slot_index + 1}</span>
              </div>

              <div className="mt-2.5 space-y-1 border-t border-slate-800/80 pt-2 font-mono text-[11px] text-slate-400">
                <div className="truncate">OCR 文本: {slot.raw_ocr || "<空>"}</div>
                {testResult.task_id === "item" ? (
                  <div>
                    均名 {formatAvgPlace(slot.avg_place)} · 前四 {formatPercent(slot.top4_rate, 1)}
                    {slot.item_category ? ` · ${ITEM_CATEGORY_LABELS[slot.item_category]}` : ""}
                  </div>
                ) : (
                  <div>图标色系: {RARITY_LABELS[slot.detected_rarity]}</div>
                )}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
