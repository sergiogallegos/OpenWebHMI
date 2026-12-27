import { mergeConfig } from "vite";
import runtime from "./vite.config.ts";

export default mergeConfig(runtime, {
  base: "./",
  build: {
    outDir: "build/pump",
    rolldownOptions: { input: "pump.html" },
  },
});
