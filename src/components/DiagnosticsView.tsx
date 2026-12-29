import { useState, type FormEvent } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Copy,
  Globe,
  RefreshCw,
  Search,
  ShieldAlert,
  ShieldCheck,
  ShieldQuestion,
  XCircle,
} from "lucide-react";
import { useI18n } from "../i18n";
import { copyTextSafe } from "../lib/clipboard";
import { formatDnsSummary, formatServiceDetail } from "../lib/errors";
import { formatTime, maskSensitive, sanitizeDisplayText } from "../lib/format";
import { usePrismStore } from "../store/usePrismStore";
import type { ServiceCheckItem } from "../types/prism";
import { ExpressiveLoader, ExpressiveShapeBadge } from "./ui/ExpressiveShape";

export function DiagnosticsView() {
  const report = usePrismStore((s) => s.diagnosticsReport);
  const webrtc = usePrismStore((s) => s.webrtcResult);
  const customResult = usePrismStore((s) => s.customServiceResult);
  const isRunning = usePrismStore((s) => s.isRunningDiagnostics);
  const isRefreshingServices = usePrismStore((s) => s.isRefreshingServices);
  const isCheckingCustom = usePrismStore((s) => s.isCheckingCustomService);
  const runDiagnostics = usePrismStore((s) => s.runNetworkDiagnostics);
  const refreshServices = usePrismStore((s) => s.refreshServiceChecks);
  const checkCustomService = usePrismStore((s) => s.checkCustomService);
  const pushToast = usePrismStore((s) => s.pushToast);
  const privacy = usePrismStore((s) => s.snapshot?.settings.privacy_mode ?? false);
  const isConnected = usePrismStore((s) => s.snapshot?.connection.status === "connected");
  const { t, lang } = useI18n();
  const d = t.stats.diagnostics;

  const [customTarget, setCustomTarget] = useState("");

  const copyIp = async (ip: string) => {
    const res = await copyTextSafe(ip);
    if (res.ok) pushToast("success", d.ipCopied);
    else pushToast("error", t.errors.clipboardWriteFailed);
  };

  const handleCustomSubmit = (e: FormEvent) => {
    e.preventDefault();
    if (!customTarget.trim()) return;
    void checkCustomService(customTarget);
  };

  const routeBadgeLabel = (() => {
    if (!report) return "";
    switch (report.route_kind) {
      case "http_proxy":
        return `${d.routeHttpProxy} · ${report.route_detail}`;
      case "socks5_proxy":
        return `${d.routeSocksProxy} · ${report.route_detail}`;
      case "tun":
        return d.routeTun;
      default:
        return d.routeDirect;
    }
  })();

  const routeBadgeClass =
    report?.route_kind === "direct" ? "badge-warn" : "badge-info";

  const availableCount = report
    ? report.services.filter((s) => s.status === "available").length
    : 0;

  return (
    <div className="flex flex-col gap-4">
      {/* Header & Action Bar */}
      <div className="flex shrink-0 flex-wrap items-start justify-between gap-3">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h1 className="m3-headline-small text-ink">{d.title}</h1>
            {report && (
              <span className={`${routeBadgeClass} rounded-full px-2.5 py-0.5 font-mono text-[0.75rem] font-medium`}>
                {routeBadgeLabel}
              </span>
            )}
          </div>
          <p className="mt-1 text-[0.8125rem] text-ink-2">
            {d.subtitle}
            {report && (
              <span className="ml-2 font-mono text-[0.75rem] text-ink-3">
                · {d.lastChecked} {formatTime(report.checked_at, lang)}
              </span>
            )}
          </p>
        </div>

        <button
          type="button"
          disabled={isRunning}
          onClick={() => void runDiagnostics()}
          className={`${
            report ? "btn-tonal-primary" : "btn-filled-primary"
          } inline-flex h-10 shrink-0 items-center gap-2 rounded-full px-4 text-[0.8125rem] font-semibold`}
        >
          {isRunning ? (
            <>
              <ExpressiveLoader size={16} />
              <span>{d.running}</span>
            </>
          ) : (
            <>
              <ShieldCheck className="h-4 w-4" strokeWidth={2} />
              <span>{report ? d.recheckAll : d.runCheck}</span>
            </>
          )}
        </button>
      </div>

      {/* Empty State */}
      {!report && !isRunning && (
        <section className="content-card flex flex-col items-center justify-center gap-3 px-6 py-12 text-center">
          <ExpressiveShapeBadge shape="cookie9" size={56}>
            <ShieldCheck className="h-6 w-6" strokeWidth={1.85} />
          </ExpressiveShapeBadge>
          <div className="max-w-md space-y-1">
            <h2 className="m3-title-medium text-ink">{d.emptyTitle}</h2>
            <p className="text-[0.8125rem] text-ink-2">{d.emptyHint}</p>
            {!isConnected && (
              <p className="pt-1 text-[0.75rem] text-[var(--sem-orange-fg)]">{d.vpnOffHint}</p>
            )}
          </div>
          <button
            type="button"
            onClick={() => void runDiagnostics()}
            className="btn-filled-primary mt-1 inline-flex h-10 items-center gap-2 rounded-full px-5 text-[0.8125rem] font-semibold"
          >
            <ShieldCheck className="h-4 w-4" strokeWidth={2} />
            <span>{d.runCheck}</span>
          </button>
        </section>
      )}

      {/* Initial Loading State */}
      {!report && isRunning && (
        <section className="content-card flex flex-col items-center justify-center gap-3 px-6 py-12 text-center">
          <ExpressiveLoader size={32} color="var(--accent)" />
          <p className="text-[0.8125rem] font-medium text-ink-2">{d.running}</p>
        </section>
      )}

      {/* Report Content */}
      {report && (
        <>
          {!report.vpn_connected && (
            <div className="badge-warn flex items-center gap-2.5 rounded-card px-4 py-3 text-[0.8125rem]">
              <AlertTriangle className="h-4 w-4 shrink-0" />
              <span>{d.vpnOffHint}</span>
            </div>
          )}

          {/* Top 2-column grid: External IP + DNS/WebRTC */}
          <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
            {/* External IP & Geolocation */}
            <section className="content-card flex flex-col gap-3 p-5">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <Globe className="h-4 w-4 text-accent" strokeWidth={1.9} />
                  <h2 className="m3-title-medium text-ink">{d.ipCardTitle}</h2>
                </div>
                {report.ip_geo.country_code && (
                  <span className="badge-info rounded-full px-2.5 py-0.5 font-mono text-[0.75rem] font-semibold">
                    {privacy ? "••" : sanitizeDisplayText(report.ip_geo.country_code.toUpperCase())}
                  </span>
                )}
              </div>

              {report.ip_geo.error && !report.ip_geo.ipv4 && !report.ip_geo.ipv6 ? (
                <p className="text-[0.8125rem] text-[var(--sem-red-fg)]">
                  {d.ipUnavailable}:{" "}
                  {privacy ? t.logs.privacyHiddenHint : sanitizeDisplayText(report.ip_geo.error)}
                </p>
              ) : (
                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                  {/* IPv4 */}
                  <div className="content-pane flex flex-col gap-1 px-3 py-2.5">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[0.75rem] text-ink-3">{d.ipv4}</span>
                      {report.ip_geo.ipv4 && !privacy && (
                        <button
                          type="button"
                          onClick={() => void copyIp(report.ip_geo.ipv4!)}
                          title={d.copyIp}
                          aria-label={d.copyIp}
                          className="flex h-8 w-8 items-center justify-center rounded-full text-ink-3 transition-colors hover:bg-surface-hover hover:text-ink"
                        >
                          <Copy className="h-3.5 w-3.5" />
                        </button>
                      )}
                    </div>
                    <span className="selectable truncate font-mono text-[0.875rem] font-semibold text-ink">
                      {report.ip_geo.ipv4
                        ? maskSensitive(report.ip_geo.ipv4, privacy)
                        : "—"}
                    </span>
                  </div>

                  {/* IPv6 */}
                  <div className="content-pane flex flex-col gap-1 px-3 py-2.5">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[0.75rem] text-ink-3">{d.ipv6}</span>
                      {report.ip_geo.ipv6 && !privacy && (
                        <button
                          type="button"
                          onClick={() => void copyIp(report.ip_geo.ipv6!)}
                          title={d.copyIp}
                          aria-label={d.copyIp}
                          className="flex h-8 w-8 items-center justify-center rounded-full text-ink-3 transition-colors hover:bg-surface-hover hover:text-ink"
                        >
                          <Copy className="h-3.5 w-3.5" />
                        </button>
                      )}
                    </div>
                    {report.ip_geo.ipv6 ? (
                      <span className="selectable truncate font-mono text-[0.75rem] font-semibold text-ink">
                        {maskSensitive(report.ip_geo.ipv6, privacy)}
                      </span>
                    ) : (
                      <span className="text-[0.75rem] font-medium text-[var(--sem-green-fg)]">
                        {d.ipv6Protected}
                      </span>
                    )}
                  </div>

                  {/* Location */}
                  <div className="content-pane flex flex-col gap-1 px-3 py-2.5">
                    <span className="text-[0.6875rem] text-ink-3">{d.location}</span>
                    <span className="truncate text-[0.8125rem] font-medium text-ink">
                      {privacy
                        ? "••••••"
                        : [report.ip_geo.country, report.ip_geo.city]
                            .filter(Boolean)
                            .map((s) => sanitizeDisplayText(s!))
                            .join(", ") || d.unknown}
                    </span>
                  </div>

                  {/* ISP / ASN */}
                  <div className="content-pane flex flex-col gap-1 px-3 py-2.5">
                    <span className="text-[0.6875rem] text-ink-3">
                      {d.isp}
                      {report.ip_geo.asn ? ` · ${maskSensitive(report.ip_geo.asn, privacy)}` : ""}
                    </span>
                    <span className="truncate text-[0.8125rem] font-medium text-ink">
                      {report.ip_geo.isp ? maskSensitive(report.ip_geo.isp, privacy) : d.unknown}
                    </span>
                  </div>
                </div>
              )}
            </section>

            {/* DNS & WebRTC Leak Check */}
            <section className="content-card flex flex-col gap-3 p-5">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <DnsStatusIcon status={report.dns_leak.status} />
                  <h2 className="m3-title-medium text-ink">{d.leakCardTitle}</h2>
                </div>
                <DnsVerdictBadge status={report.dns_leak.status} />
              </div>

              {/* DNS Resolvers */}
              <div className="flex flex-col gap-1.5">
                <span className="text-[0.6875rem] font-medium text-ink-2">{d.dnsTitle}</span>
                {report.dns_leak.resolvers.length === 0 ? (
                  <p className="content-pane px-3 py-2 text-[0.75rem] text-ink-3">
                    {formatDnsSummary(report.dns_leak.summary, t) || d.dnsEmpty}
                  </p>
                ) : (
                  <div className="flex max-h-32 flex-col gap-1.5 overflow-y-auto pr-1">
                    {report.dns_leak.resolvers.map((r) => (
                      <div
                        key={r.ip}
                        className="content-pane flex flex-wrap items-center justify-between gap-2 px-3 py-1.5 text-[0.75rem]"
                      >
                        <div className="flex min-w-0 items-center gap-2">
                          <span className="selectable font-mono font-medium text-ink">
                            {maskSensitive(r.ip, privacy)}
                          </span>
                          {r.country_code && (
                            <span className="rounded bg-surface-subtle px-1.5 py-0.5 font-mono text-[0.6875rem] text-ink-2">
                              {privacy ? "••" : sanitizeDisplayText(r.country_code)}
                            </span>
                          )}
                        </div>
                        <span className="truncate text-[0.6875rem] text-ink-3">
                          {r.isp
                            ? maskSensitive(r.isp, privacy)
                            : r.country
                              ? maskSensitive(r.country, privacy)
                              : d.unknown}
                        </span>
                      </div>
                    ))}
                  </div>
                )}
              </div>

              {/* WebRTC */}
              <div className="flex flex-col gap-1.5 border-t border-line-subtle pt-3">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[0.6875rem] font-medium text-ink-2">{d.webrtcTitle}</span>
                  {webrtc && <WebRtcBadge status={webrtc.status} />}
                </div>
                {!webrtc ? (
                  <p className="text-[0.75rem] text-ink-3">—</p>
                ) : (() => {
                  const webrtcDetail =
                    webrtc.detailCode === "unsupported"
                      ? d.webrtcUnsupported
                      : webrtc.detailCode === "vpn_disconnected"
                        ? d.webrtcSkippedVpnOff
                        : webrtc.detailCode === "no_exit_ip"
                          ? d.webrtcNoExitIp
                          : webrtc.detail
                            ? sanitizeDisplayText(webrtc.detail)
                            : "";
                  return webrtc.publicIps.length === 0 && webrtc.localIps.length === 0 ? (
                    <p className="text-[0.75rem] text-ink-3">
                      {webrtcDetail || d.webrtcNoPublic}
                    </p>
                  ) : (
                    <div className="flex flex-col gap-1 text-[0.75rem]">
                      {webrtc.publicIps.length > 0 && (
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="text-[0.6875rem] text-ink-3">{d.webrtcPublicExposed}:</span>
                          {webrtc.publicIps.map((ip) => (
                            <span
                              key={ip}
                              className="selectable rounded bg-surface-pane px-2 py-0.5 font-mono text-[0.6875rem] text-ink"
                            >
                              {maskSensitive(ip, privacy)}
                            </span>
                          ))}
                        </div>
                      )}
                      {webrtc.localIps.length > 0 && (
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="text-[0.6875rem] text-ink-3">{d.webrtcLocalExposed}:</span>
                          {webrtc.localIps.map((ip) => (
                            <span
                              key={ip}
                              className="selectable rounded bg-surface-pane px-2 py-0.5 font-mono text-[0.6875rem] text-ink-2"
                            >
                              {maskSensitive(ip, privacy)}
                            </span>
                          ))}
                        </div>
                      )}
                      {webrtcDetail && (
                        <p className="text-[0.6875rem] text-ink-3">{webrtcDetail}</p>
                      )}
                    </div>
                  );
                })()}
              </div>
            </section>
          </div>

          {/* Service Availability */}
          <section className="content-card flex flex-col gap-3.5 p-5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <h2 className="m3-title-medium text-ink">{d.servicesTitle}</h2>
                <span className="badge-info rounded-full px-2.5 py-0.5 font-mono text-[0.75rem] font-semibold tabular-nums">
                  {availableCount} / {report.services.length} {d.servicesCount}
                </span>
              </div>
              <button
                type="button"
                disabled={isRefreshingServices || isRunning}
                onClick={() => void refreshServices()}
                className="btn-secondary inline-flex h-9 items-center gap-1.5 rounded-full px-3.5 text-[0.75rem] font-medium"
              >
                {isRefreshingServices ? (
                  <ExpressiveLoader size={14} />
                ) : (
                  <RefreshCw className="h-3.5 w-3.5" />
                )}
                <span>{d.recheckServices}</span>
              </button>
            </div>

            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
              {report.services.map((item) => (
                <ServiceCard key={item.id} item={item} />
              ))}
            </div>

            {/* Custom Domain Probe */}
            <form
              onSubmit={handleCustomSubmit}
              className="flex flex-col gap-2 border-t border-line-subtle pt-3 sm:flex-row sm:items-center"
            >
              <div className="relative flex-1">
                <Search className="pointer-events-none absolute top-1/2 left-3 h-3.5 w-3.5 -translate-y-1/2 text-ink-3" />
                <input
                  value={customTarget}
                  onChange={(e) => setCustomTarget(e.target.value)}
                  placeholder={d.customPlaceholder}
                  aria-label={d.customLabel}
                  className="content-input h-9 w-full pr-3 pl-9 font-mono text-[0.75rem]"
                />
              </div>
              <button
                type="submit"
                disabled={isCheckingCustom || !customTarget.trim()}
                className="btn-secondary inline-flex h-9 shrink-0 items-center justify-center gap-2 rounded-full px-4 text-[0.75rem] font-medium disabled:opacity-50"
              >
                {isCheckingCustom ? <ExpressiveLoader size={14} /> : null}
                <span>{d.customCheck}</span>
              </button>
            </form>

            {customResult && (
              <div className="max-w-sm">
                <ServiceCard item={customResult} />
              </div>
            )}
          </section>
        </>
      )}
    </div>
  );
}

function ServiceCard({ item }: { item: ServiceCheckItem }) {
  const { t } = useI18n();
  const d = t.stats.diagnostics;

  const badgeClass =
    item.status === "available"
      ? "badge-ok"
      : item.status === "restricted"
        ? "badge-warn"
        : "badge-error";
  const label =
    item.status === "available"
      ? d.statusAvailable
      : item.status === "restricted"
        ? d.statusRestricted
        : d.statusBlocked;

  return (
    <div className="content-pane flex flex-col gap-2 px-3.5 py-2.5">
      <div className="flex items-center justify-between gap-2">
        <span className="truncate text-[0.875rem] font-semibold text-ink">{item.name}</span>
        <span className={`${badgeClass} shrink-0 rounded-full px-2 py-0.5 text-[0.6875rem] font-semibold`}>
          {label}
        </span>
      </div>
      <div className="flex items-center justify-between gap-2 text-[0.6875rem]">
        <span className="truncate text-ink-3">{formatServiceDetail(item.detail, t) || "—"}</span>
        <span className="shrink-0 font-mono tabular-nums text-ink-2">
          {item.latency_ms != null ? `${item.latency_ms} ms` : "—"}
        </span>
      </div>
    </div>
  );
}

function DnsStatusIcon({ status }: { status: string }) {
  if (status === "safe") return <ShieldCheck className="h-4 w-4 text-[var(--sem-green)]" />;
  if (status === "leak") return <ShieldAlert className="h-4 w-4 text-[var(--sem-red)]" />;
  if (status === "warning") return <AlertTriangle className="h-4 w-4 text-[var(--sem-orange)]" />;
  return <ShieldQuestion className="h-4 w-4 text-ink-3" />;
}

function DnsVerdictBadge({ status }: { status: string }) {
  const { t } = useI18n();
  const d = t.stats.diagnostics;
  const map: Record<string, { cls: string; label: string }> = {
    safe: { cls: "badge-ok", label: d.dnsSafe },
    warning: { cls: "badge-warn", label: d.dnsWarning },
    leak: { cls: "badge-error", label: d.dnsLeak },
    direct: { cls: "badge-info", label: d.dnsDirect },
    unavailable: { cls: "badge-warn", label: d.dnsUnavailable },
  };
  const info = map[status] ?? { cls: "badge-warn", label: d.dnsUnavailable };
  return (
    <span className={`${info.cls} shrink-0 rounded-full px-2.5 py-0.5 text-[0.6875rem] font-semibold`}>
      {info.label}
    </span>
  );
}

function WebRtcBadge({ status }: { status: string }) {
  const { t } = useI18n();
  const d = t.stats.diagnostics;
  if (status === "protected") {
    return (
      <span className="badge-ok inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[0.6875rem] font-semibold">
        <CheckCircle2 className="h-3 w-3" />
        {d.webrtcProtected}
      </span>
    );
  }
  if (status === "local_only") {
    return (
      <span className="badge-info inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[0.6875rem] font-semibold">
        <AlertTriangle className="h-3 w-3" />
        {d.webrtcLocalOnly}
      </span>
    );
  }
  if (status === "leak") {
    return (
      <span className="badge-error inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[0.6875rem] font-semibold">
        <XCircle className="h-3 w-3" />
        {d.webrtcLeak}
      </span>
    );
  }
  return (
    <span className="badge-warn rounded-full px-2 py-0.5 text-[0.6875rem] font-semibold">
      {d.webrtcUnavailable}
    </span>
  );
}
