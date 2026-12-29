import { mergeConfig } from "vite";
import runtime from "./vite.config.ts";
export default mergeConfig(runtime, {
  base: "./",
  build: { outDir: "build/arroyo", rolldownOptions: { input: "arroyo.html" } },
});
