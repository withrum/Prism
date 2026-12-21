import { motion } from "framer-motion";
import {
  Activity,
  ChevronLeft,
  ChevronRight,
  Globe,
  Info,
  Plus,
  Settings,
  Terminal,
} from "lucide-react";
import { usePrismStore } from "../store/usePrismStore";
import type { AppTab } from "../types/prism";

const NAV_ITEMS: { id: AppTab; label: string; icon: typeof Globe }[] = [
  { id: "servers", label: "Servers", icon: Globe },
  { id: "settings", label: "Settings", icon: Settings },
  { id: "statistics", label: "Statistics", icon: Activity },
  { id: "logs", label: "Logs", icon: Terminal },
];

export function Sidebar() {
  const collapsed = usePrismStore((s) => s.sidebarCollapsed);
  const toggleSidebar = usePrismStore((s) => s.toggleSidebar);
  const activeTab = usePrismStore((s) => s.activeTab);
  const setActiveTab = usePrismStore((s) => s.setActiveTab);
  const setAddModalOpen = usePrismStore((s) => s.setAddModalOpen);
  const serverCount = usePrismStore((s) => s.snapshot?.servers.length ?? 0);

  return (
    <motion.aside
      animate={{ width: collapsed ? 64 : 212 }}
      transition={{ type: "spring", stiffness: 380, damping: 32 }}
      className="glass-sidebar flex shrink-0 flex-col justify-between overflow-hidden px-2 py-2.5"
    >
      <div className="flex flex-col gap-1.5">
        {/* Collapse toggle */}
        <div className={`flex ${collapsed ? "justify-center" : "justify-end"}`}>
          <motion.button
            whileTap={{ scale: 0.95 }}
            onClick={toggleSidebar}
            title={collapsed ? "Expand sidebar" : "Collapse sidebar"}
            aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"}
            className="hit-target flex items-center justify-center rounded-[12px] text-ink-2 transition-colors hover:bg-white/[0.08] hover:text-ink"
          >
            {collapsed ? (
              <ChevronRight className="h-4 w-4" strokeWidth={1.85} />
            ) : (
              <ChevronLeft className="h-4 w-4" strokeWidth={1.85} />
            )}
          </motion.button>
        </div>

        {/* + Add Configuration */}
        <motion.button
          whileTap={{ scale: 0.95 }}
          onClick={() => setAddModalOpen(true)}
          title="Add Configuration"
          className={`flex h-[44px] items-center rounded-[12px] border border-[#0A84FF]/40 bg-[#0A84FF]/18 text-ink transition-colors hover:bg-[#0A84FF]/28 ${
            collapsed ? "justify-center px-0" : "gap-3 px-3"
          }`}
        >
          <Plus className="h-4 w-4 shrink-0 text-[#64D2FF]" strokeWidth={2.2} />
          {!collapsed && <span className="truncate text-[13px] font-medium">Add</span>}
        </motion.button>

        <div className="my-1 h-px bg-white/[0.08]" />

        {/* Main navigation */}
        {NAV_ITEMS.map(({ id, label, icon: Icon }) => {
          const active = activeTab === id;
          return (
            <button
              key={id}
              onClick={() => setActiveTab(id, id === "settings" ? null : null)}
              title={collapsed ? label : undefined}
              className={`relative flex h-[44px] items-center rounded-[12px] transition-colors ${
                collapsed ? "justify-center px-0" : "gap-3 px-3"
              } ${active ? "text-ink" : "text-ink-2 hover:bg-white/[0.06] hover:text-ink"}`}
            >
              {active && (
                <motion.span
                  layoutId="sidebar-active"
                  transition={{ type: "spring", stiffness: 380, damping: 30 }}
                  className="absolute inset-0 rounded-[12px] border border-white/15 bg-white/[0.11]"
                />
              )}
              <Icon
                className="relative z-10 h-4 w-4 shrink-0"
                style={{ color: active ? "#64D2FF" : undefined }}
                strokeWidth={1.85}
              />
              {!collapsed && (
                <span className="relative z-10 flex flex-1 items-center justify-between truncate text-[13px] font-medium">
                  <span>{label}</span>
                  {id === "servers" && serverCount > 0 && (
                    <span className="rounded-full bg-white/[0.09] px-1.5 py-0.5 text-[11px] font-medium text-ink-2">
                      {serverCount}
                    </span>
                  )}
                </span>
              )}
            </button>
          );
        })}
      </div>

      {/* Bottom pinned: About */}
      <button
        onClick={() => setActiveTab("about")}
        title={collapsed ? "About" : undefined}
        className={`relative flex h-[44px] items-center rounded-[12px] transition-colors ${
          collapsed ? "justify-center px-0" : "gap-3 px-3"
        } ${activeTab === "about" ? "text-ink" : "text-ink-2 hover:bg-white/[0.06] hover:text-ink"}`}
      >
        {activeTab === "about" && (
          <motion.span
            layoutId="sidebar-active"
            transition={{ type: "spring", stiffness: 380, damping: 30 }}
            className="absolute inset-0 rounded-[12px] border border-white/15 bg-white/[0.11]"
          />
        )}
        <Info className="relative z-10 h-4 w-4 shrink-0" strokeWidth={1.85} />
        {!collapsed && <span className="relative z-10 truncate text-[13px] font-medium">About</span>}
      </button>
    </motion.aside>
  );
}
