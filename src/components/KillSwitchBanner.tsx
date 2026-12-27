import { AnimatePresence, motion } from "framer-motion";
import { Shield, ShieldAlert, ShieldOff, Zap } from "lucide-react";
import { useI18n } from "../i18n";
import { useMotionTokens } from "../lib/motion";
import { usePrismStore } from "../store/usePrismStore";
import { ExpressiveLoader } from "./ui/ExpressiveShape";

/**
 * High-contrast global Failsafe banner rendered across all tabs whenever Kill Switch
 * is actively blocking non-tunnel traffic (Always-On disconnected, core crash in Session,
 * or recovery after an unexpected Prism exit).
 */
export function KillSwitchBanner() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const pendingDeletedIds = usePrismStore((s) => s.pendingDeletedServerIds);
  const disableKillSwitch = usePrismStore((s) => s.disableKillSwitch);
  const toggleConnect = usePrismStore((s) => s.toggleConnect);
  const setupLinuxPrivileges = usePrismStore((s) => s.setupLinuxPrivileges);
  const relaunchAsAdmin = usePrismStore((s) => s.relaunchAsAdmin);
  const isUpdatingKillSwitch = usePrismStore((s) => s.isUpdatingKillSwitch);
  const isConnecting = usePrismStore((s) => s.isConnecting);
  const isSettingUpPrivileges = usePrismStore((s) => s.isSettingUpPrivileges);
  const { t } = useI18n();
  const tokens = useMotionTokens();

  const ks = snapshot?.kill_switch;
  const show = Boolean(ks?.blocking_traffic);
  const platform = snapshot?.platform;
  const hasServers = (snapshot?.servers ?? []).some((srv) => !pendingDeletedIds.has(srv.id));
  const statusConnecting = snapshot?.connection.status === "connecting";
  const connectingVisual = statusConnecting || isConnecting;

  const title = ks?.recovered_from_crash
    ? t.killSwitch.bannerRecoveredTitle
    : ks?.armed_mode === "always_on"
      ? t.killSwitch.bannerAlwaysOnTitle
      : t.killSwitch.bannerSessionTitle;
  const desc = ks?.recovered_from_crash
    ? t.killSwitch.bannerRecoveredDesc
    : ks?.armed_mode === "always_on"
      ? t.killSwitch.bannerAlwaysOnDesc
      : t.killSwitch.bannerSessionDesc;

  return (
    <AnimatePresence initial={false}>
      {show && (
        <motion.div
          key="ks-failsafe-banner"
          role="alert"
          aria-live="assertive"
          initial={{ opacity: 0, height: 0 }}
          animate={{ opacity: 1, height: "auto" }}
          exit={{ opacity: 0, height: 0 }}
          transition={tokens.effectsFast}
          className="shrink-0 overflow-hidden px-4 pt-3"
        >
          <div className="badge-error flex flex-wrap items-center justify-between gap-3 rounded-card border border-[var(--sem-red)]/40 px-4 py-3 shadow-sm">
            <div className="flex min-w-0 flex-1 items-start gap-3">
              <ShieldAlert className="mt-0.5 h-5 w-5 shrink-0" strokeWidth={2.1} />
              <div className="min-w-0 flex-1">
                <p className="text-[0.8125rem] font-semibold leading-snug">{title}</p>
                <p className="mt-0.5 text-[0.6875rem] leading-relaxed opacity-90">{desc}</p>
                {!hasServers && (
                  <p className="mt-1 text-[0.6875rem] font-medium leading-relaxed">
                    {t.killSwitch.bannerNoServersHint}
                  </p>
                )}
              </div>
            </div>
            <div className="flex shrink-0 flex-wrap items-center gap-2">
              {!ks?.has_privilege && platform === "windows" && (
                <button
                  type="button"
                  onClick={() => void relaunchAsAdmin()}
                  className="btn-secondary inline-flex h-9 items-center gap-1.5 rounded-full px-3.5 text-[0.75rem] font-semibold"
                >
                  <Shield className="h-3.5 w-3.5" />
                  {t.killSwitch.relaunchAdmin}
                </button>
              )}
              {!ks?.has_privilege && platform === "linux" && (
                <button
                  type="button"
                  disabled={isSettingUpPrivileges || !snapshot?.linux_privileges.nft_available}
                  onClick={() => void setupLinuxPrivileges()}
                  className="btn-secondary inline-flex h-9 items-center gap-1.5 rounded-full px-3.5 text-[0.75rem] font-semibold disabled:opacity-60"
                >
                  {isSettingUpPrivileges ? (
                    <ExpressiveLoader size={14} />
                  ) : (
                    <Shield className="h-3.5 w-3.5" />
                  )}
                  {t.servers.setupLinuxPrivileges}
                </button>
              )}
              {hasServers && (
                <button
                  type="button"
                  disabled={isConnecting || isUpdatingKillSwitch}
                  onClick={() => void toggleConnect()}
                  className="btn-secondary inline-flex h-9 items-center gap-1.5 rounded-full px-3.5 text-[0.75rem] font-semibold disabled:opacity-60"
                >
                  {connectingVisual ? (
                    <ExpressiveLoader size={14} />
                  ) : (
                    <Zap className="h-3.5 w-3.5" />
                  )}
                  {statusConnecting ? t.servers.cancelConnecting : t.killSwitch.bannerConnect}
                </button>
              )}
              <button
                type="button"
                disabled={isUpdatingKillSwitch}
                onClick={() => void disableKillSwitch()}
                className="inline-flex h-9 items-center gap-1.5 rounded-full bg-[var(--sem-red)] px-4 text-[0.75rem] font-semibold text-[var(--sem-red-on)] transition-opacity hover:opacity-90 disabled:opacity-60"
              >
                {isUpdatingKillSwitch ? (
                  <ExpressiveLoader size={14} color="var(--sem-red-on)" />
                ) : (
                  <ShieldOff className="h-3.5 w-3.5" />
                )}
                {t.killSwitch.bannerDisable}
              </button>
            </div>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
