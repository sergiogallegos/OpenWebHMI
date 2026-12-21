import { mergeConfig } from "vite";
import runtime from "./vite.config.ts";

// An inherited development environment must never enable local setup in distributed demos.
process.env.NODE_ENV = "production";

export default mergeConfig(runtime, {
  build: {
    outDir: "build/automated-cell-1",
    rolldownOptions: { input: "automated-cell-1.html" },
  },
});
