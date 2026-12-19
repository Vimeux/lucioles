import { defineConfig } from "vite";

// In development the API runs with `cargo run` on 127.0.0.1:8080.
export default defineConfig({
  server: {
    proxy: { "/api": "http://127.0.0.1:8080" },
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
    // The map chunk is MapLibre (~1 MB, ~300 KB gzipped), loaded only on the map screen.
    chunkSizeWarningLimit: 1200,
  },
});
