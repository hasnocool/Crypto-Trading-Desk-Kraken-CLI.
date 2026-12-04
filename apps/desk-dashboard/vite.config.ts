import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// The dashboard is a static client of the local Rust API. In development the
// dev server proxies API calls to the loopback API started with `desk serve`.
export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    proxy: {
      "/api": {
        target: "http://127.0.0.1:8488",
        change: true,
      },
      "/health": {
        target: "http://127.0.0.1:8488",
        change: true,
      },
    },
  },
});
