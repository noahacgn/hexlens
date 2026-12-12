import { useEffect, useRef, useState } from "react";
import {
  Check,
  FolderOpen,
  Globe,
  Monitor,
  RefreshCw,
  Save,
  Sliders,
} from "lucide-react";
import { HotkeyRecorder } from "../components/HotkeyRecorder";
import type { AppConfig, SystemStatus } from "../types/hexlens";

interface SettingsPageProps {
  config: AppConfig;
  status: SystemStatus;
  syncing: boolean;
  onSave: (next: AppConfig) => Promise<void>;
  onUpdateHotkey: (nextHotkey: string) => Promise<void>;
  onSync: () => Promise<void>;
  onOpenDataDir: () => void;
}

export function SettingsPage({
  config,
  status,
  syncing,
  onSave,
  onUpdateHotkey,
  onSync,
  onOpenDataDir,
}: SettingsPageProps) {
  const [draft, setDraft] = useState<AppConfig>(config);
  const [processText, setProcessText] = useState(config.process_names.join("\n"));
  const [titleText, setTitleText] = useState(config.window_titles.join("\n"));
  const [saving, setSaving] = useState(false);
  const [dirty, setDirty] = useState(false);
  const prevConfigRef = useRef<AppConfig>(config);

  useEffect(() => {
    const prev = prevConfigRef.current;
    prevConfigRef.current = config;

    // 快捷键独立即时保存时，不覆盖页面上其他尚未保存的草稿项
    const onlyHotkeyChanged =
      prev !== config &&
      prev.hotkey !== config.hotkey &&
      JSON.stringify({ ...prev, hotkey: "" }) ===
        JSON.stringify({ ...config, hotkey: "" });

    if (onlyHotkeyChanged) {
      setDraft((curr) => ({ ...curr, hotkey: config.hotkey }));
      return;
    }

    setDraft(config);
    setProcessText(config.process_names.join("\n"));
    setTitleText(config.window_titles.join("\n"));
    setDirty(false);
  }, [config]);

  const patch = <K extends keyof AppConfig>(key: K, value: AppConfig[K]) => {
    setDraft((prev) => ({ ...prev, [key]: value }));
    setDirty(true);
  };

  const buildFinalConfig = (): AppConfig => ({
    ...draft,
    hotkey: config.hotkey,
    process_names: processText
      .split(/\r?\n|,/)
      .map((s) => s.trim())
      .filter(Boolean),
    window_titles: titleText
      .split(/\r?\n|,/)
      .map((s) => s.trim())
      .filter(Boolean),
  });

  const handleSave = async () => {
    setSaving(true);
    try {
      await onSave(buildFinalConfig());
      setDirty(false);
    } finally {
      setSaving(false);
    }
  };

  const handleSaveAndSync = async () => {
    setSaving(true);
    try {
      await onSave(buildFinalConfig());
      setDirty(false);
    } finally {
      setSaving(false);
    }
    await onSync();
  };

  return (
    <div className="space-y-5 pb-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold text-white">系统设置</h1>
          <p className="text-xs text-slate-400">
            自定义全局快捷键、悬浮层样式、MetaTFT 网络代理与客户端窗口识别规则。
          </p>
        </div>

        <button
          type="button"
          disabled={saving || !dirty}
          onClick={handleSave}
          className="inline-flex items-center gap-1.5 rounded-xl bg-cyan-500 px-4 py-2 text-sm font-semibold text-slate-950 transition hover:bg-cyan-400 disabled:cursor-not-allowed disabled:opacity-45"
        >
          {dirty ? <Save className="h-4 w-4" /> : <Check className="h-4 w-4" />}
          {saving ? "保存中..." : dirty ? "保存设置" : "已保存"}
        </button>
      </div>

      {/* Hotkey & Overlay Section */}
      <section className="space-y-4 rounded-2xl border border-slate-800/80 bg-[#0d131f] p-5">
        <div className="flex items-center gap-2 text-sm font-semibold text-white">
          <Sliders className="h-4 w-4 text-cyan-400" />
          快捷键与悬浮层
        </div>

        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          <div>
            <label className="mb-1.5 block text-xs font-medium text-slate-300">
              全局识别快捷键（自动区分强化符文 / 装备武器库）
            </label>
            <HotkeyRecorder
              value={config.hotkey}
              active={status.hotkey_active}
              error={status.hotkey_error}
              onCommit={onUpdateHotkey}
            />
            <p className="mt-1.5 text-[11px] text-slate-500">
              支持自由录制任意单键（如 <code className="text-cyan-300">`</code>、
              <code className="text-cyan-300">F3</code>、小键盘）或组合键，录制或选择预设后立即生效。
            </p>
          </div>

          <div>
            <label className="mb-1.5 flex items-center justify-between text-xs font-medium text-slate-300">
              <span>悬浮标签自动隐藏时长</span>
              <span className="font-mono text-cyan-300">
                {draft.overlay_duration_secs === 0
                  ? "常驻（手动隐藏）"
                  : `${draft.overlay_duration_secs} 秒`}
              </span>
            </label>
            <input
              type="range"
              min={0}
              max={30}
              step={1}
              value={draft.overlay_duration_secs}
              onChange={(e) => patch("overlay_duration_secs", Number(e.target.value))}
              className="mt-2 w-full accent-cyan-400"
            />
            <div className="mt-1 flex justify-between text-[11px] text-slate-500">
              <span>0 秒（常驻）</span>
              <span>12 秒（推荐）</span>
              <span>30 秒</span>
            </div>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-3 border-t border-slate-800/80 pt-4 md:grid-cols-3">
          <ToggleRow
            label="显示极简附注"
            desc="在徽章旁显示名称、符文类型/阶段或装备均名/前四率"
            checked={draft.show_annotation}
            onChange={(v) => patch("show_annotation", v)}
          />
          <ToggleRow
            label="显示调试识别框"
            desc="在悬浮层叠加 OCR 框线与原始识别文本"
            checked={draft.show_debug_boxes}
            onChange={(v) => patch("show_debug_boxes", v)}
          />
          <ToggleRow
            label="关闭窗口最小化到托盘"
            desc="点击右上角关闭时后台静默待命"
            checked={draft.minimize_to_tray}
            onChange={(v) => patch("minimize_to_tray", v)}
          />
        </div>
      </section>

      {/* Network & MetaTFT Sync */}
      <section className="space-y-4 rounded-2xl border border-slate-800/80 bg-[#0d131f] p-5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2 text-sm font-semibold text-white">
            <Globe className="h-4 w-4 text-cyan-400" />
            MetaTFT 数据同步与网络
          </div>
          <button
            type="button"
            disabled={syncing || saving}
            onClick={handleSaveAndSync}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs font-medium text-cyan-300 transition hover:border-cyan-500/40 disabled:opacity-50"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${syncing ? "animate-spin" : ""}`} />
            {syncing ? "同步中..." : "保存并立即测试同步"}
          </button>
        </div>

        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          <div>
            <label className="mb-1.5 block text-xs font-medium text-slate-300">
              HTTP / SOCKS5 代理地址（可选）
            </label>
            <input
              type="text"
              value={draft.proxy_url}
              onChange={(e) => patch("proxy_url", e.target.value)}
              placeholder="例如 http://127.0.0.1:7890 或 socks5://127.0.0.1:7891"
              className="w-full rounded-xl border border-slate-700/80 bg-slate-950/70 px-3 py-2 font-mono text-xs text-slate-100 placeholder:text-slate-600 focus:border-cyan-400/60 focus:outline-none"
            />
          </div>

          <div>
            <label className="mb-1.5 block text-xs font-medium text-slate-300">
              自定义反代镜像前缀（可选）
            </label>
            <input
              type="text"
              value={draft.mirror_base_url}
              onChange={(e) => patch("mirror_base_url", e.target.value)}
              placeholder="例如 https://your-worker.example.com/ 或含 {url} 占位符"
              className="w-full rounded-xl border border-slate-700/80 bg-slate-950/70 px-3 py-2 font-mono text-xs text-slate-100 placeholder:text-slate-600 focus:border-cyan-400/60 focus:outline-none"
            />
          </div>
        </div>

        <ToggleRow
          label="启动时后台自动拉取最新 MetaTFT 符文与装备评级"
          desc="网络不可达时会自动沿用本地缓存或内置 S19 种子数据，不影响使用"
          checked={draft.auto_sync_on_startup}
          onChange={(v) => patch("auto_sync_on_startup", v)}
        />
      </section>

      {/* Window Matching & Storage */}
      <section className="space-y-4 rounded-2xl border border-slate-800/80 bg-[#0d131f] p-5">
        <div className="flex items-center gap-2 text-sm font-semibold text-white">
          <Monitor className="h-4 w-4 text-cyan-400" />
          S19 客户端窗口规则与便携存储
        </div>

        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          <div>
            <label className="mb-1.5 block text-xs font-medium text-slate-300">
              目标进程名（每行一个，优先匹配）
            </label>
            <textarea
              rows={3}
              value={processText}
              onChange={(e) => {
                setProcessText(e.target.value);
                setDirty(true);
              }}
              className="w-full rounded-xl border border-slate-700/80 bg-slate-950/70 p-2.5 font-mono text-xs text-slate-200 focus:border-cyan-400/60 focus:outline-none"
            />
          </div>

          <div>
            <label className="mb-1.5 block text-xs font-medium text-slate-300">
              窗口标题关键词（每行一个，兜底匹配）
            </label>
            <textarea
              rows={3}
              value={titleText}
              onChange={(e) => {
                setTitleText(e.target.value);
                setDirty(true);
              }}
              className="w-full rounded-xl border border-slate-700/80 bg-slate-950/70 p-2.5 font-mono text-xs text-slate-200 focus:border-cyan-400/60 focus:outline-none"
            />
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-800 bg-slate-950/60 px-4 py-3 text-xs">
          <div className="min-w-0">
            <div className="text-slate-300">
              当前存储模式：
              <span className="font-semibold text-cyan-300">
                {status.storage_mode === "portable"
                  ? "便携同目录（检测到 portable 标记）"
                  : "系统用户目录（LocalAppData）"}
              </span>
            </div>
            <div className="mt-0.5 truncate font-mono text-[11px] text-slate-500">
              {status.storage_dir}
            </div>
            <div className="mt-1 text-[11px] text-slate-500">
              提示：若需把配置与缓存随程序放在同一文件夹，在 HexLens.exe 同级新建名为{" "}
              <code className="text-slate-300">portable</code> 或{" "}
              <code className="text-slate-300">portable.txt</code> 的空文件后重启即可。
            </div>
          </div>
          <button
            type="button"
            onClick={onOpenDataDir}
            className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 font-medium text-slate-200 transition hover:border-slate-500"
          >
            <FolderOpen className="h-3.5 w-3.5 text-cyan-400" />
            打开目录
          </button>
        </div>
      </section>
    </div>
  );
}

function ToggleRow({
  label,
  desc,
  checked,
  onChange,
}: {
  label: string;
  desc: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <label className="flex cursor-pointer items-start justify-between gap-3 rounded-xl border border-slate-800/80 bg-slate-950/40 p-3 transition hover:border-slate-700">
      <div>
        <div className="text-xs font-medium text-slate-200">{label}</div>
        <div className="mt-0.5 text-[11px] text-slate-500">{desc}</div>
      </div>
      <input
        type="checkbox"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
        className="mt-0.5 h-4 w-4 shrink-0 rounded border-slate-600 accent-cyan-400"
      />
    </label>
  );
}
