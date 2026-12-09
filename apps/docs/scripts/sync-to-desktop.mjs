import { cpSync, existsSync, mkdirSync, rmSync } from "node:fs";
import { fileURLToPath } from "node:url";

const distDir = fileURLToPath(new URL("../dist", import.meta.url));
const srcDir = fileURLToPath(new URL("../src", import.meta.url));
const desktopPublicDocs = fileURLToPath(new URL("../../desktop/public/docs", import.meta.url));
const desktopSiteSrc = fileURLToPath(new URL("../../desktop/src/lib/docs/site", import.meta.url));

if (!existsSync(distDir)) {
  console.error("apps/docs/dist does not exist. Run `bun run build` in apps/docs first.");
  process.exit(1);
}

// 1. Sync standalone static site (`:5800/docs/index.html` + single shared `docs/media/*.webp` copy)
// The walkthrough GIFs stay out of the app (70 MB, more than the rest of it): the app shows each one's still from
// media/posters and plays the GIF from the online docs (src/onlineDocs.ts).
rmSync(desktopPublicDocs, { recursive: true, force: true });
mkdirSync(desktopPublicDocs, { recursive: true });
cpSync(distDir, desktopPublicDocs, { recursive: true, filter: (src) => !src.endsWith(".gif") });

// 2. Sync self-contained TypeScript + CSS module for direct zero-iframe mounting in Atlas Desktop/Web
rmSync(desktopSiteSrc, { recursive: true, force: true });
mkdirSync(desktopSiteSrc, { recursive: true });
cpSync(srcDir, desktopSiteSrc, {
  recursive: true,
  filter: (src) => !src.endsWith("standalone.ts"),
});

console.log(`Synced ${distDir} -> ${desktopPublicDocs}`);
console.log(`Synced ${srcDir} -> ${desktopSiteSrc}`);
