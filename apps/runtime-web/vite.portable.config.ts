import { createHash } from "node:crypto";
import { mergeConfig, type Plugin } from "vite";
import runtime from "./vite.config.ts";

// Browsers block ES module file imports from an extracted ZIP. Keep the
// runtime in one document and authorize only its exact script and local socket.
const inlineRuntime: Plugin = {
  name: "portable-runtime",
  enforce: "post",
  generateBundle(_, bundle) {
    const page = bundle["index.html"];
    const scripts = Object.values(bundle).filter((file) => file.type === "chunk");
    const styles = Object.values(bundle).filter((file) => file.fileName.endsWith(".css"));
    const style = styles[0];
    if (page?.type !== "asset" || scripts.length !== 1 || styles.length !== 1 || style.type !== "asset") {
      this.error("Expected one portable HTML entry with one script and one stylesheet");
    }
    const script = scripts[0];
    const code = script.code.replaceAll("\r\n", "\n");
    const css = String(style.source);
    const html = String(page.source);
    if (script.imports.length || script.dynamicImports.length || /<\/script/i.test(code)
      || /<\/style/i.test(css) || !html.includes(script.fileName) || !html.includes(style.fileName)) {
      this.error("Unexpected portable runtime assets");
    }
    const digest = createHash("sha256").update(code).digest("base64");
    const policy = `default-src 'none'; script-src 'sha256-${digest}'; style-src 'unsafe-inline'; `
      + "connect-src ws://127.0.0.1:8080; img-src data:; base-uri 'none'; form-action 'none'";
    page.source = html
      .replace("<head>", `<head><meta http-equiv="Content-Security-Policy" content="${policy}">`)
      .replace(/<script [^>]*src="[^"]+\.js"[^>]*><\/script>/, "")
      .replace(/<link [^>]*href="[^"]+\.css"[^>]*>/, () => `<style>body{margin:0}${css}</style>`)
      .replace("</body>", () => `<script type="module">${code}</script></body>`);
    delete bundle[script.fileName];
    delete bundle[style.fileName];
  },
};

process.env.NODE_ENV = "production";
export default mergeConfig(runtime, {
  plugins: [inlineRuntime],
  build: { outDir: "build/portable", modulePreload: false },
});
