import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// Tauri expects a fixed dev port and handles its own console output.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  // Desktop app loads from disk; MapLibre alone is ~1 MB, so the web-oriented 500 kB warning is noise.
  build: { target: "chrome120", sourcemap: true, chunkSizeWarningLimit: 2000 },
});
