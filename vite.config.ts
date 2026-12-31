import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  build: {
    target: ["es2020", "chrome95", "edge95"],
    rollupOptions: {
      input: {
        main: "index.html",
        glow: "glow.html",
        lyrics: "lyrics.html",
      },
    },
  },
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
});
