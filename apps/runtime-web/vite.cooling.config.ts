import { defineConfig, mergeConfig } from "vite";
import runtime from "./vite.config.ts";
export default defineConfig(({ mode }) =>
  mergeConfig(runtime, {
    base: "./",
    build: {
      outDir: mode === "offline" ? "build/cooling" : "build/cooling-connected",
      rolldownOptions: { input: "cooling.html" },
    },
  }),
);
