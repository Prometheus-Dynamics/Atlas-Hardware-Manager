import { readdirSync, readFileSync, rmSync, statSync } from "node:fs";
import { extname, join, relative, resolve } from "node:path";
import { gzipSync } from "node:zlib";
import { defineConfig, type Plugin } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Two build switches, for a build that is stored where space is short (a board's flash):
//   VITE_ATLAS_3D=off          the 3D code (three.js, its controls and loaders, the studio scene) is not built in;
//                              the 3D views show the state they already have for "3D cannot start" (src/lib/3d/load.ts).
//   VITE_ATLAS_MODELS=<names>  only these models of public/models are kept (file names without .glb, comma
//                              separated); "none" keeps none. A view whose model is absent draws its plain stand-in.
// With neither set the build is the whole UI, as the desktop app embeds it.
const NO_3D = process.env.VITE_ATLAS_3D === "off";
const MODELS = NO_3D ? "none" : process.env.VITE_ATLAS_MODELS;

function files(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true })
    .flatMap((entry) => (entry.isDirectory() ? files(join(dir, entry.name)) : [join(dir, entry.name)]))
    .sort();
}

const KINDS: Record<string, string> = {
  ".js": "js",
  ".css": "css",
  ".woff2": "fonts",
  ".woff": "fonts",
  ".glb": "models",
  ".html": "html",
};

/// After a build: drops the models the build was told to leave out, then prints what the output weighs, so a
/// jump shows up wherever the build's log is read. gzip is level 9 for each file on its own, which is how a board
/// stores the files.
function outputSize(): Plugin {
  let out = "dist";
  return {
    name: "atlas-output-size",
    apply: "build",
    enforce: "post",
    configResolved(config) {
      out = resolve(config.root, config.build.outDir);
    },
    closeBundle() {
      if (MODELS !== undefined) {
        const keep = new Set(MODELS.split(",").map((name) => name.trim()).filter((name) => name && name !== "none"));
        const models = join(out, "models");
        for (const file of statSync(models, { throwIfNoEntry: false }) ? files(models) : []) {
          if (!keep.has(relative(models, file).replace(/\.glb$/, ""))) rmSync(file);
        }
        if (statSync(models, { throwIfNoEntry: false }) && files(models).length === 0) rmSync(models, { recursive: true });
      }
      const kinds = new Map<string, { raw: number; gzip: number }>();
      let count = 0;
      let raw = 0;
      let gzip = 0;
      for (const file of files(out)) {
        const bytes = readFileSync(file);
        const packed = gzipSync(bytes, { level: 9 }).length;
        const kind = KINDS[extname(file)] ?? "other";
        const sum = kinds.get(kind) ?? { raw: 0, gzip: 0 };
        kinds.set(kind, { raw: sum.raw + bytes.length, gzip: sum.gzip + packed });
        count += 1;
        raw += bytes.length;
        gzip += packed;
      }
      const parts = [...kinds].map(([kind, sum]) => `${kind} ${sum.raw}/${sum.gzip}`).join(", ");
      console.log(
        `\n${relative(process.cwd(), out) || "."} size: ${count} files, ${raw} bytes raw, ${gzip} bytes gzip -9 ` +
          `(raw/gzip by kind: ${parts})`,
      );
    },
  };
}

// The UI is a plain single page: no server rendering, no router library. `dist/` is what Tauri
// embeds and what the UI bridge serves.
export default defineConfig({
  plugins: [svelte(), outputSize()],
  clearScreen: false,
  build: { outDir: "dist", emptyOutDir: true, target: "es2022", sourcemap: false },
  server: { port: 1422, strictPort: true },
});
