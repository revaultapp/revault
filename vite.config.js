import { defineConfig } from "vite";
import { sveltekit } from "@sveltejs/kit/vite";
import adapter from "@sveltejs/adapter-static";
import { readFileSync } from "node:fs";

const host = process.env.TAURI_DEV_HOST;
const pkg = JSON.parse(readFileSync(new URL("./package.json", import.meta.url), "utf-8"));

// https://vite.dev/config/
export default defineConfig(async () => ({
  // Tauri has no Node server for SSR: adapter-static with an index.html
  // fallback builds an SPA (ssr = false lives in src/routes/+layout.ts).
  // https://svelte.dev/docs/kit/single-page-apps
  // https://v2.tauri.app/start/frontend/sveltekit/
  plugins: [sveltekit({ adapter: adapter({ fallback: "index.html" }) })],

  // Build-time constant — see src/app.d.ts for the ambient declaration.
  // Read from package.json so the Settings → About version never drifts.
  define: {
    __APP_VERSION__: JSON.stringify(pkg.version),
  },

  // Tauri uses Chromium (WebView2) on Windows and WebKit on macOS/Linux.
  // Targets from the Tauri v2 Vite guide; Vite 8's default (safari16.4)
  // would stop lowering JS syntax for older macOS WebKit.
  build: {
    target: process.env.TAURI_ENV_PLATFORM == "windows" ? "chrome105" : "safari13",
  },

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri` (and the local media corpus, thousands of files)
      ignored: ["**/src-tauri/**", "**/test-corpus/**"],
    },
  },

  // Svelte 5 runes (and rAF-driven primitives like Tween) require the
  // "browser" condition to resolve to the client build under Vitest+jsdom.
  // Must be top-level `resolve`, not nested under `test` — Vitest doesn't
  // read `test.resolve`.
  resolve: {
    conditions: process.env.VITEST ? ["browser"] : undefined,
  },

  // Vitest configuration for frontend tests
  test: {
    environment: "jsdom",
    globals: true,
    include: ["src/**/*.test.ts"],
    setupFiles: ["./src/test-setup.ts"],
  },
}));
