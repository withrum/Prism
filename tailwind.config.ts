import type { Config } from "tailwindcss";

export default {
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        ink: { DEFAULT: "#F5F5F7", 2: "rgba(235,235,245,0.60)", 3: "rgba(235,235,245,0.36)" },
        accent: {
          blue: "#0A84FF",
          green: "#30D158",
          orange: "#FF9F0A",
          red: "#FF453A",
          cyan: "#64D2FF",
        },
      },
      borderRadius: {
        sheet: "24px",
        card: "16px",
        row: "12px",
        field: "10px",
        tag: "6px",
      },
      fontFamily: {
        sans: [
          "Inter",
          "ui-sans-serif",
          "system-ui",
          "-apple-system",
          "Segoe UI",
          "Roboto",
          "sans-serif",
        ],
        mono: ["JetBrains Mono", "ui-monospace", "SFMono-Regular", "Menlo", "Consolas", "monospace"],
      },
      fontSize: { xs2: ["11px", "16px"] },
    },
  },
  plugins: [],
} satisfies Config;
