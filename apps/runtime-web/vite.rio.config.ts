import { mergeConfig } from "vite";
import runtime from "./vite.config.ts";
export default mergeConfig(runtime, {
  base: "./",
  build: { outDir: "build/rio", rolldownOptions: { input: "rio.html" } },
});
