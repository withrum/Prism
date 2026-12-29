import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  Globe,
  Info,
  Plus,
  Settings,
  Terminal,
  Waypoints,
} from "lucide-react";
import { useI18n } from "../i18n";
import { usePrismStore } from "../store/usePrismStore";
import { useAppTheme, useMotionTokens } from "../lib/motion";
import type { AppTab } from "../types/prism";

export function Sidebar() {
  const collapsed = usePrismStore((s) => s.sidebarCollapsed);
  const activeTab = usePrismStore((s) => s.activeTab);
  const setActiveTab = usePrismStore((s) => s.setActiveTab);
  const setAddModalOpen = usePrismStore((s) => s.setAddModalOpen);
  const serverCount = usePrismStore((s) => s.snapshot?.servers.length ?? 0);
  const routingEnabled = usePrismStore((s) => s.snapshot?.settings.routing_enabled ?? false);
  const { t } = useI18n();
  const theme = useAppTheme();
  const tokens = useMotionTokens();
  const isM3 = theme === "material3";
  const activePillRadius = isM3 ? "rounded-full" : "rounded-row";

  const navItems: { id: AppTab; label: string; icon: typeof Globe }[] = [
    { id: "servers", label: t.sidebar.servers, icon: Globe },
    { id: "routing", label: t.sidebar.routing, icon: Waypoints },
    { id: "settings", label: t.sidebar.settings, icon: Settings },
    { id: "statistics", label: t.sidebar.statistics, icon: Activity },
    { id: "logs", label: t.sidebar.logs, icon: Terminal },
  ];

  return (
    <motion.aside
      animate={{ width: collapsed ? "4.5rem" : "13.25rem" }}
      transition={tokens.spatialDefault}
      className="prism-sidebar flex shrink-0 flex-col justify-between overflow-hidden px-2.5 pt-2 pb-3"
    >
      <div className="flex flex-col gap-1.5">
        {/* M3 Extended FAB / Rail FAB — distinct 16px rounded-2xl geometry & Elevation 1 */}
        <motion.button
          type="button"
          whileTap={{ scale: 0.96, transition: tokens.spatialFast }}
          onClick={() => setAddModalOpen(true)}
          title={t.sidebar.addConfig}
          aria-label={t.sidebar.addConfig}
          className={`btn-fab-primary mb-2 flex h-12 items-center ${
            isM3 ? "rounded-2xl" : "rounded-row"
          } ${collapsed ? "mx-auto w-12 justify-center px-0" : "w-full gap-3 px-4"}`}
        >
          <Plus className="h-[1.125rem] w-[1.125rem] shrink-0" strokeWidth={2.3} />
          <AnimatePresence initial={false}>
            {!collapsed && (
              <motion.span
                initial={{ opacity: 0, x: -6 }}
                animate={{ opacity: 1, x: 0 }}
                exit={{ opacity: 0, x: -6 }}
                transition={tokens.effectsFast}
                className="m3-label-large truncate"
              >
                {t.sidebar.add}
              </motion.span>
            )}
          </AnimatePresence>
        </motion.button>

        <nav aria-label="Primary navigation" className="flex flex-col gap-1">
          {navItems.map(({ id, label, icon: Icon }) => {
            const active = activeTab === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => setActiveTab(id, null)}
                title={collapsed ? label : undefined}
                aria-label={label}
                aria-current={active ? "page" : undefined}
                className={`relative flex h-11 items-center transition-colors ${activePillRadius} ${
                  collapsed ? "justify-center px-0" : "gap-3 px-3.5"
                } ${
                  active
                    ? isM3
                      ? "text-[var(--on-secondary-container)]"
                      : "text-ink"
                    : "text-ink-2 hover:bg-surface-hover hover:text-ink"
                }`}
              >
                {active && (
                  <motion.span
                    layoutId="sidebar-active"
                    transition={tokens.spatialDefault}
                    className={`pointer-events-none absolute ${
                      collapsed && isM3
                        ? "inset-x-0 inset-y-1.5 rounded-full"
                        : `inset-0 ${activePillRadius}`
                    } ${isM3 ? "bg-[var(--secondary-container)]" : ""}`}
                    style={
                      isM3
                        ? undefined
                        : {
                            background: "var(--fluid-nav-active-bg, var(--accent-soft))",
                            border: "1px solid var(--fluid-nav-active-border, var(--border-card))",
                            boxShadow: "var(--fluid-nav-active-shadow, none)",
                          }
                    }
                  >
                    {!isM3 && (
                      <span
                        aria-hidden="true"
                        className={`absolute top-2.5 bottom-2.5 w-[3px] rounded-full ${
                          collapsed ? "left-1" : "left-1.5"
                        }`}
                        style={{
                          backgroundColor: "var(--accent-vivid, var(--accent))",
                          boxShadow:
                            "0 0 8px color-mix(in srgb, var(--accent-vivid, var(--accent)) 65%, transparent)",
                        }}
                      />
                    )}
                  </motion.span>
                )}
                <Icon
                  className="relative z-10 h-[1.125rem] w-[1.125rem] shrink-0"
                  style={{
                    color: active
                      ? isM3
                        ? "var(--on-secondary-container)"
                        : "var(--accent)"
                      : undefined,
                  }}
                  strokeWidth={active ? 2.25 : 1.75}
                />
                {!collapsed && (
                  <span
                    className={`relative z-10 flex flex-1 items-center justify-between truncate text-[0.875rem] ${
                      active ? "font-semibold" : "font-medium"
                    }`}
                  >
                    <span className="truncate">{label}</span>
                    {id === "servers" && serverCount > 0 && (
                      <span
                        className={`ml-2 shrink-0 rounded-full px-2 py-0.5 text-[0.6875rem] font-semibold tabular-nums ${
                          active && isM3
                            ? "bg-[color-mix(in_srgb,var(--on-secondary-container)_12%,transparent)] text-[var(--on-secondary-container)]"
                            : "bg-surface-subtle text-ink-2"
                        }`}
                      >
                        {serverCount}
                      </span>
                    )}
                    {id === "routing" && (
                      <span
                        title={
                          routingEnabled
                            ? t.settings.routing.enabled
                            : t.settings.routing.bypassed
                        }
                        className="ml-2 h-2 w-2 shrink-0 rounded-full"
                        style={{
                          backgroundColor: routingEnabled
                            ? "var(--sem-green)"
                            : "var(--text-tertiary)",
                          boxShadow:
                            !isM3 && routingEnabled
                              ? "0 0 6px color-mix(in srgb, var(--sem-green) 70%, transparent)"
                              : undefined,
                        }}
                      />
                    )}
                  </span>
                )}
              </button>
            );
          })}
        </nav>
      </div>

      <button
        type="button"
        onClick={() => setActiveTab("about")}
        title={collapsed ? t.sidebar.about : undefined}
        aria-label={t.sidebar.about}
        aria-current={activeTab === "about" ? "page" : undefined}
        className={`relative flex h-11 items-center transition-colors ${activePillRadius} ${
          collapsed ? "justify-center px-0" : "gap-3 px-3.5"
        } ${
          activeTab === "about"
            ? isM3
              ? "text-[var(--on-secondary-container)]"
              : "text-ink"
            : "text-ink-2 hover:bg-surface-hover hover:text-ink"
        }`}
      >
        {activeTab === "about" && (
          <motion.span
            layoutId="sidebar-active"
            transition={tokens.spatialDefault}
            className={`pointer-events-none absolute ${
              collapsed && isM3
                ? "inset-x-0 inset-y-1.5 rounded-full"
                : `inset-0 ${activePillRadius}`
            } ${isM3 ? "bg-[var(--secondary-container)]" : ""}`}
            style={
              isM3
                ? undefined
                : {
                    background: "var(--fluid-nav-active-bg, var(--accent-soft))",
                    border: "1px solid var(--fluid-nav-active-border, var(--border-card))",
                    boxShadow: "var(--fluid-nav-active-shadow, none)",
                  }
            }
          >
            {!isM3 && (
              <span
                aria-hidden="true"
                className={`absolute top-2.5 bottom-2.5 w-[3px] rounded-full ${
                  collapsed ? "left-1" : "left-1.5"
                }`}
                style={{
                  backgroundColor: "var(--accent-vivid, var(--accent))",
                  boxShadow:
                    "0 0 8px color-mix(in srgb, var(--accent-vivid, var(--accent)) 65%, transparent)",
                }}
              />
            )}
          </motion.span>
        )}
        <Info
          className="relative z-10 h-[1.125rem] w-[1.125rem] shrink-0"
          style={{
            color:
              activeTab === "about"
                ? isM3
                  ? "var(--on-secondary-container)"
                  : "var(--accent)"
                : undefined,
          }}
          strokeWidth={activeTab === "about" ? 2.25 : 1.75}
        />
        {!collapsed && (
          <span
            className={`relative z-10 truncate text-[0.875rem] ${
              activeTab === "about" ? "font-semibold" : "font-medium"
            }`}
          >
            {t.sidebar.about}
          </span>
        )}
      </button>
    </motion.aside>
  );
}
