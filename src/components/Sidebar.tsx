import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  BarChart3,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Globe,
  Info,
  Plus,
  Settings,
  ShieldCheck,
  Terminal,
  Waypoints,
} from "lucide-react";
import { useI18n } from "../i18n";
import { usePrismStore } from "../store/usePrismStore";
import { useAppTheme, useMotionTokens } from "../lib/motion";
import type { AppTab, StatisticsSection } from "../types/prism";

export function Sidebar() {
  const collapsed = usePrismStore((s) => s.sidebarCollapsed);
  const toggleSidebar = usePrismStore((s) => s.toggleSidebar);
  const activeTab = usePrismStore((s) => s.activeTab);
  const setActiveTab = usePrismStore((s) => s.setActiveTab);
  const statisticsSection = usePrismStore((s) => s.statisticsSection);
  const setStatisticsSection = usePrismStore((s) => s.setStatisticsSection);
  const setAddModalOpen = usePrismStore((s) => s.setAddModalOpen);
  const serverCount = usePrismStore((s) => s.snapshot?.servers.length ?? 0);
  const routingEnabled = usePrismStore((s) => s.snapshot?.settings.routing_enabled ?? false);
  const [statsExpanded, setStatsExpanded] = useState(activeTab === "statistics");
  const { t } = useI18n();
  const theme = useAppTheme();
  const tokens = useMotionTokens();
  const activePillRadius = theme === "material3" ? "rounded-full" : "rounded-row";

  useEffect(() => {
    if (activeTab === "statistics") {
      setStatsExpanded(true);
    }
  }, [activeTab]);

  const navItems: { id: AppTab; label: string; icon: typeof Globe }[] = [
    { id: "servers", label: t.sidebar.servers, icon: Globe },
    { id: "routing", label: t.sidebar.routing, icon: Waypoints },
    { id: "settings", label: t.sidebar.settings, icon: Settings },
    { id: "statistics", label: t.sidebar.statistics, icon: Activity },
    { id: "logs", label: t.sidebar.logs, icon: Terminal },
  ];

  const statsSubItems: { id: StatisticsSection; label: string; icon: typeof BarChart3 }[] = [
    { id: "traffic", label: t.sidebar.statsTraffic, icon: BarChart3 },
    { id: "diagnostics", label: t.sidebar.statsDiagnostics, icon: ShieldCheck },
  ];

  return (
    <motion.aside
      animate={{ width: collapsed ? "4rem" : "13.25rem" }}
      transition={tokens.spatialDefault}
      className="prism-sidebar flex shrink-0 flex-col justify-between overflow-hidden px-2 py-2.5"
    >
      <div className="flex flex-col gap-1.5">
        <div className={`flex ${collapsed ? "justify-center" : "justify-end"}`}>
          <motion.button
            whileTap={{ scale: 0.94, transition: tokens.spatialFast }}
            onClick={toggleSidebar}
            title={collapsed ? t.sidebar.expand : t.sidebar.collapse}
            aria-label={collapsed ? t.sidebar.expand : t.sidebar.collapse}
            className="hit-target flex items-center justify-center rounded-full text-ink-2 transition-colors hover:bg-surface-hover hover:text-ink"
          >
            {collapsed ? (
              <ChevronRight className="h-4 w-4" strokeWidth={1.85} />
            ) : (
              <ChevronLeft className="h-4 w-4" strokeWidth={1.85} />
            )}
          </motion.button>
        </div>

        <motion.button
          type="button"
          whileTap={{ scale: 0.95, transition: tokens.spatialFast }}
          onClick={() => setAddModalOpen(true)}
          title={t.sidebar.addConfig}
          aria-label={t.sidebar.addConfig}
          className={`btn-tonal-primary flex h-11 items-center ${activePillRadius} ${
            collapsed ? "justify-center px-0" : "gap-3 px-3"
          }`}
        >
          <Plus className="h-4 w-4 shrink-0" strokeWidth={2.2} />
          <AnimatePresence initial={false}>
            {!collapsed && (
              <motion.span
                initial={{ opacity: 0, x: -6 }}
                animate={{ opacity: 1, x: 0 }}
                exit={{ opacity: 0, x: -6 }}
                transition={tokens.effectsFast}
                className="truncate text-[0.8125rem] font-semibold"
              >
                {t.sidebar.add}
              </motion.span>
            )}
          </AnimatePresence>
        </motion.button>

        <div className="my-1 h-px bg-line-subtle" />

        {navItems.map(({ id, label, icon: Icon }) => {
          const isStats = id === "statistics";
          const active = activeTab === id;
          const showParentPill = isStats
            ? active && (collapsed || !statsExpanded)
            : active;
          const highlightParentText = isStats && active && !collapsed && statsExpanded;

          return (
            <div key={id} className="flex flex-col">
              <button
                type="button"
                onClick={() => {
                  if (isStats) {
                    if (activeTab !== "statistics") {
                      setActiveTab("statistics", null);
                      setStatsExpanded(true);
                    } else if (!collapsed) {
                      setStatsExpanded((v) => !v);
                    }
                  } else {
                    setActiveTab(id, null);
                  }
                }}
                title={collapsed ? label : undefined}
                aria-label={label}
                aria-current={showParentPill ? "page" : undefined}
                aria-expanded={isStats && !collapsed ? statsExpanded : undefined}
                className={`relative flex h-11 items-center transition-colors ${activePillRadius} ${
                  collapsed ? "justify-center px-0" : "gap-3 px-3"
                } ${
                  showParentPill
                    ? theme === "material3"
                      ? "text-[var(--on-secondary-container)]"
                      : "text-ink"
                    : highlightParentText
                      ? "text-ink"
                      : "text-ink-2 hover:bg-surface-hover hover:text-ink"
                }`}
              >
                {showParentPill && (
                  <motion.span
                    layoutId="sidebar-active"
                    transition={tokens.spatialDefault}
                    className={`absolute inset-0 ${activePillRadius} ${
                      theme === "material3"
                        ? "bg-[var(--secondary-container)]"
                        : "border border-accent-border bg-accent-soft"
                    }`}
                  />
                )}
                <Icon
                  className="relative z-10 h-4 w-4 shrink-0"
                  style={{
                    color: showParentPill
                      ? theme === "material3"
                        ? "var(--on-secondary-container)"
                        : "var(--accent)"
                      : highlightParentText
                        ? "var(--accent)"
                        : undefined,
                  }}
                  strokeWidth={1.85}
                />
                {!collapsed && (
                  <span className="relative z-10 flex flex-1 items-center justify-between truncate text-[0.8125rem] font-medium">
                    <span className="truncate">{label}</span>
                    {id === "servers" && serverCount > 0 && (
                      <span className="ml-2 shrink-0 rounded-full bg-surface-subtle px-1.5 py-0.5 text-[0.6875rem] font-medium tabular-nums text-ink-2">
                        {serverCount}
                      </span>
                    )}
                    {id === "routing" && (
                      <span
                        className="ml-2 h-1.5 w-1.5 shrink-0 rounded-full"
                        style={{
                          backgroundColor: routingEnabled ? "var(--sem-green)" : "var(--text-tertiary)",
                        }}
                      />
                    )}
                    {isStats && (
                      <motion.span
                        animate={{ rotate: statsExpanded ? 180 : 0 }}
                        transition={tokens.effectsFast}
                        className="ml-2 flex shrink-0 items-center text-ink-3"
                        aria-hidden="true"
                      >
                        <ChevronDown className="h-3.5 w-3.5" strokeWidth={2} />
                      </motion.span>
                    )}
                  </span>
                )}
              </button>

              {isStats && !collapsed && (
                <AnimatePresence initial={false}>
                  {statsExpanded && (
                    <motion.div
                      key="stats-subnav"
                      initial={{ height: 0, opacity: 0 }}
                      animate={{ height: "auto", opacity: 1 }}
                      exit={{ height: 0, opacity: 0 }}
                      transition={tokens.effectsFast}
                      className="flex flex-col gap-0.5 overflow-hidden pt-0.5 pl-4"
                    >
                      {statsSubItems.map(({ id: subId, label: subLabel, icon: SubIcon }) => {
                        const subActive = activeTab === "statistics" && statisticsSection === subId;
                        return (
                          <button
                            type="button"
                            key={subId}
                            onClick={() => setStatisticsSection(subId)}
                            aria-current={subActive ? "page" : undefined}
                            className={`relative flex h-9 items-center gap-2.5 px-3 text-left transition-colors ${activePillRadius} ${
                              subActive
                                ? theme === "material3"
                                  ? "text-[var(--on-secondary-container)]"
                                  : "text-ink"
                                : "text-ink-2 hover:bg-surface-hover hover:text-ink"
                            }`}
                          >
                            {subActive && (
                              <motion.span
                                layoutId="sidebar-active"
                                transition={tokens.spatialDefault}
                                className={`absolute inset-0 ${activePillRadius} ${
                                  theme === "material3"
                                    ? "bg-[var(--secondary-container)]"
                                    : "border border-accent-border bg-accent-soft"
                                }`}
                              />
                            )}
                            <SubIcon
                              className="relative z-10 h-3.5 w-3.5 shrink-0"
                              style={{
                                color: subActive
                                  ? theme === "material3"
                                    ? "var(--on-secondary-container)"
                                    : "var(--accent)"
                                  : undefined,
                              }}
                              strokeWidth={1.85}
                            />
                            <span className="relative z-10 truncate text-[0.75rem] font-medium">
                              {subLabel}
                            </span>
                          </button>
                        );
                      })}
                    </motion.div>
                  )}
                </AnimatePresence>
              )}
            </div>
          );
        })}
      </div>

      <button
        type="button"
        onClick={() => setActiveTab("about")}
        title={collapsed ? t.sidebar.about : undefined}
        aria-label={t.sidebar.about}
        aria-current={activeTab === "about" ? "page" : undefined}
        className={`relative flex h-11 items-center transition-colors ${activePillRadius} ${
          collapsed ? "justify-center px-0" : "gap-3 px-3"
        } ${
          activeTab === "about"
            ? theme === "material3"
              ? "text-[var(--on-secondary-container)]"
              : "text-ink"
            : "text-ink-2 hover:bg-surface-hover hover:text-ink"
        }`}
      >
        {activeTab === "about" && (
          <motion.span
            layoutId="sidebar-active"
            transition={tokens.spatialDefault}
            className={`absolute inset-0 ${activePillRadius} ${
              theme === "material3"
                ? "bg-[var(--secondary-container)]"
                : "border border-accent-border bg-accent-soft"
            }`}
          />
        )}
        <Info
          className="relative z-10 h-4 w-4 shrink-0"
          style={{
            color:
              activeTab === "about"
                ? theme === "material3"
                  ? "var(--on-secondary-container)"
                  : "var(--accent)"
                : undefined,
          }}
          strokeWidth={1.85}
        />
        {!collapsed && (
          <span className="relative z-10 truncate text-[0.8125rem] font-medium">{t.sidebar.about}</span>
        )}
      </button>
    </motion.aside>
  );
}
