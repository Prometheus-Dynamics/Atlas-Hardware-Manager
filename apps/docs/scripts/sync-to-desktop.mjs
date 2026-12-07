import { cpSync, existsSync, mkdirSync, rmSync } from "node:fs";
import { fileURLToPath } from "node:url";

const distDir = fileURLToPath(new URL("../dist", import.meta.url));
const desktopPublicDocs = fileURLToPath(new URL("../../desktop/public/docs", import.meta.url));

if (!existsSync(distDir)) {
  console.error("apps/docs/dist does not exist. Run `bun run build` in apps/docs first.");
  process.exit(1);
}

rmSync(desktopPublicDocs, { recursive: true, force: true });
mkdirSync(desktopPublicDocs, { recursive: true });
cpSync(distDir, desktopPublicDocs, { recursive: true });
console.log(`Synced ${distDir} -> ${desktopPublicDocs}`);
