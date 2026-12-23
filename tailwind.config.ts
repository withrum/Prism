import type { Config } from "tailwindcss";

export default {
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        ink: {
          DEFAULT: "var(--text-primary)",
          2: "var(--text-secondary)",
          3: "var(--text-tertiary)",
        },
        line: {
          DEFAULT: "var(--border-card)",
          subtle: "var(--border-subtle)",
          strong: "var(--border-strong)",
        },
        accent: {
          DEFAULT: "var(--accent)",
          soft: "var(--accent-soft)",
          border: "var(--accent-border)",
          on: "var(--on-accent)",
          2: "var(--accent-2)",
          "2-soft": "var(--accent-2-soft)",
          blue: "var(--accent)",
          green: "var(--sem-green)",
          orange: "var(--sem-orange)",
          red: "var(--sem-red)",
          cyan: "var(--accent-2)",
        },
        surface: {
          card: "var(--surface-card)",
          row: "var(--surface-row)",
          "row-hover": "var(--surface-row-hover)",
          pane: "var(--surface-pane)",
          subtle: "var(--surface-subtle)",
          hover: "var(--surface-hover)",
          active: "var(--surface-active)",
        },
      },
      borderRadius: {
        sheet: "var(--radius-sheet)",
        panel: "var(--radius-panel)",
        card: "var(--radius-card)",
        row: "var(--radius-row)",
        field: "var(--radius-field)",
        tag: "0.375rem",
      },
      fontFamily: {
        sans: [
          "Inter Variable",
          "Inter",
          "ui-sans-serif",
          "system-ui",
          "-apple-system",
          "Segoe UI",
          "Roboto",
          "sans-serif",
        ],
        mono: [
          "JetBrains Mono Variable",
          "JetBrains Mono",
          "ui-monospace",
          "SFMono-Regular",
          "Menlo",
          "Consolas",
          "monospace",
        ],
      },
    },
  },
  plugins: [],
} satisfies Config;
