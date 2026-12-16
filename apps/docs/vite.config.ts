import { defineConfig, type Plugin } from "vite";

function stripCrossOrigin(): Plugin {
  return {
    name: "strip-crossorigin",
    transformIndexHtml(html) {
      return html.replace(/\s+crossorigin(?:="[^"]*")?/gi, "");
    },
  };
}

export default defineConfig({
  base: "./",
  plugins: [stripCrossOrigin()],
  build: {
    outDir: "dist",
    emptyOutDir: true,
    assetsInlineLimit: 4096,
    target: "es2022",
    rollupOptions: {
      output: {
        entryFileNames: "assets/docs.js",
        chunkFileNames: "assets/[name].js",
        assetFileNames: "assets/[name][extname]",
      },
    },
  },
});
