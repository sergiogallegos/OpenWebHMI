import { defineConfig, mergeConfig } from "vite";
import runtime from "./vite.config.ts";

export default defineConfig(({ mode }) =>
  mergeConfig(runtime, {
    base: "./",
    build: {
      outDir: mode === "offline" ? "build/packml" : "build/packml-connected",
      rolldownOptions: { input: "packml.html" },
    },
  }),
);
