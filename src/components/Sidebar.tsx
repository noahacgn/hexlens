import {
  Crosshair,
  LayoutDashboard,
  Library,
  Settings,
  Sparkles,
} from "lucide-react";
import { formatHotkeyLabel } from "../lib/hotkey";

export type NavTab = "dashboard" | "calibration" | "explorer" | "settings";

interface SidebarProps {
  active: NavTab;
  onChange: (tab: NavTab) => void;
  tftSet: string;
  patchVersion: string;
  hotkey: string;
  gameConnected: boolean;
}

const ITEMS: { id: NavTab; label: string; desc: string; icon: typeof LayoutDashboard }[] = [
  { id: "dashboard", label: "仪表盘", desc: "状态与识别记录", icon: LayoutDashboard },
  { id: "calibration", label: "识别校准", desc: "拖框定位与测试", icon: Crosshair },
  { id: "explorer", label: "评级速查", desc: "符文与装备图鉴", icon: Library },
  { id: "settings", label: "系统设置", desc: "热键、悬浮与代理", icon: Settings },
];

export function Sidebar({
  active,
  onChange,
  tftSet,
  patchVersion,
  hotkey,
  gameConnected,
}: SidebarProps) {
  return (
    <aside className="flex w-56 shrink-0 flex-col border-r border-slate-800/80 bg-[#0c111b]">
      {/* Brand */}
      <div className="flex items-center gap-3 border-b border-slate-800/70 px-4 py-4">
        <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-gradient-to-br from-cyan-400/20 to-amber-400/20 ring-1 ring-amber-300/40">
          <Sparkles className="h-5 w-5 text-cyan-300" />
        </div>
        <div className="min-w-0">
          <div className="flex items-center gap-1.5">
            <span className="text-base font-bold tracking-tight text-slate-100">
              HexLens
            </span>
            <span className="rounded bg-cyan-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-cyan-300">
              {tftSet.replace("TFTSet", "S")}
            </span>
          </div>
          <p className="truncate text-[11px] text-slate-400">
            海克斯视界{patchVersion ? ` · v${patchVersion}` : ""}
          </p>
        </div>
      </div>

      {/* Navigation */}
      <nav className="flex-1 space-y-1 p-3">
        {ITEMS.map((item) => {
          const Icon = item.icon;
          const isActive = active === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => onChange(item.id)}
              className={`group flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-left transition ${
                isActive
                  ? "bg-cyan-500/12 text-cyan-100 ring-1 ring-cyan-400/30"
                  : "text-slate-400 hover:bg-slate-800/60 hover:text-slate-200"
              }`}
            >
              <Icon
                className={`h-4 w-4 shrink-0 ${
                  isActive ? "text-cyan-300" : "text-slate-500 group-hover:text-slate-300"
                }`}
              />
              <div className="min-w-0">
                <div className="text-sm font-medium leading-tight">{item.label}</div>
                <div className="text-[11px] text-slate-500">{item.desc}</div>
              </div>
            </button>
          );
        })}
      </nav>

      {/* Live status pill */}
      <div className="border-t border-slate-800/70 p-3">
        <div className="rounded-xl border border-slate-800 bg-slate-900/70 px-3 py-2.5 text-xs">
          <div className="flex items-center justify-between">
            <span className="text-slate-400">游戏窗口</span>
            <span
              className={`inline-flex items-center gap-1.5 font-medium ${
                gameConnected ? "text-emerald-400" : "text-slate-500"
              }`}
            >
              <span
                className={`h-2 w-2 rounded-full ${
                  gameConnected ? "bg-emerald-400 shadow-[0_0_8px_#34d399]" : "bg-slate-600"
                }`}
              />
              {gameConnected ? "已检测" : "未运行"}
            </span>
          </div>
          <div className="mt-2 flex items-center justify-between border-t border-slate-800/80 pt-2">
            <span className="text-slate-400">识别热键</span>
            <button
              type="button"
              title="点击前往系统设置自定义快捷键"
              onClick={() => onChange("settings")}
              className="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[11px] text-cyan-300 ring-1 ring-slate-700 transition hover:bg-slate-700 hover:ring-cyan-500/50"
            >
              {formatHotkeyLabel(hotkey)}
            </button>
          </div>
        </div>
      </div>
    </aside>
  );
}
