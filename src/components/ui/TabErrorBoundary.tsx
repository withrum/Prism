import { Component, type ErrorInfo, type ReactNode } from "react";
import { AlertCircle, RotateCcw } from "lucide-react";
import { useI18n } from "../../i18n";

interface BoundaryProps {
  resetKey: string;
  title: string;
  retryLabel: string;
  children: ReactNode;
}

interface BoundaryState {
  error: Error | null;
}

class InnerTabErrorBoundary extends Component<BoundaryProps, BoundaryState> {
  state: BoundaryState = { error: null };

  static getDerivedStateFromError(error: Error): BoundaryState {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("Tab render error:", error, info.componentStack);
  }

  componentDidUpdate(prevProps: BoundaryProps) {
    if (prevProps.resetKey !== this.props.resetKey && this.state.error) {
      this.setState({ error: null });
    }
  }

  private handleReset = () => {
    this.setState({ error: null });
  };

  render() {
    if (this.state.error) {
      return (
        <div className="flex flex-1 items-center justify-center p-4">
          <div className="content-card flex w-full max-w-md flex-col items-center gap-3 p-6 text-center">
            <div className="flex h-11 w-11 items-center justify-center rounded-full bg-[var(--sem-red-soft)] text-[var(--sem-red)]">
              <AlertCircle className="h-5 w-5" strokeWidth={2} />
            </div>
            <h2 className="text-[0.9375rem] font-semibold text-ink">{this.props.title}</h2>
            <p className="selectable w-full break-words rounded-field bg-surface-pane px-3 py-2 font-mono text-[0.75rem] text-[var(--sem-red-fg)]">
              {this.state.error.message || String(this.state.error)}
            </p>
            <button
              type="button"
              onClick={this.handleReset}
              className="btn-tonal-primary mt-1 inline-flex h-9 items-center gap-2 rounded-full px-4 text-[0.75rem] font-semibold"
            >
              <RotateCcw className="h-3.5 w-3.5" strokeWidth={2} />
              {this.props.retryLabel}
            </button>
          </div>
        </div>
      );
    }

    return this.props.children;
  }
}

export function TabErrorBoundary({
  resetKey,
  children,
}: {
  resetKey: string;
  children: ReactNode;
}) {
  const { t } = useI18n();
  return (
    <InnerTabErrorBoundary
      resetKey={resetKey}
      title={t.common.tabCrashTitle}
      retryLabel={t.common.retry}
    >
      {children}
    </InnerTabErrorBoundary>
  );
}
