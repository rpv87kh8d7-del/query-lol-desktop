import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import pkg from "./package.json";

// @ts-expect-error process is a nodejs global
const host = process.env.TAURI_DEV_HOST;

// Build info shown at the bottom of Settings, so an installed build can be
// told apart even when the version number did not change. GitHub Actions
// sets GITHUB_RUN_NUMBER and GITHUB_SHA; a local build shows "local".
// @ts-expect-error process is a nodejs global
const env = process.env;
const buildInfo = {
  version: pkg.version,
  run: env.GITHUB_RUN_NUMBER ? String(env.GITHUB_RUN_NUMBER) : "",
  sha: env.GITHUB_SHA ? String(env.GITHUB_SHA).slice(0, 7) : "",
  date: new Date().toISOString().slice(0, 10),
};

// https://vite.dev/config/
export default defineConfig(async () => ({
  plugins: [react()],
  define: {
    __BUILD_INFO__: JSON.stringify(buildInfo),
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
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
}));
