import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const docsRoot = fileURLToPath(new URL("..", import.meta.url));
// Build forbidden pattern dynamically so this checker script itself stays clean.
// Enforces zero out-of-scope hardware mentions AND zero commodity IC / SBC part-name drops.
const FORBIDDEN_PARTS = [
  "esp" + "32",
  "wave" + "share",
  "m" + "cu",
  "rasp" + "berry\\s*pi",
  "\\bcm" + "5\\b",
  "bcm" + "2712",
  "ov" + "9782",
  "bmi" + "088",
  "bmm" + "150",
  "ina" + "238",
  "sk" + "6812",
  "\\brp" + "1\\b",
  "\\bpi" + "sp\\b",
  "omni" + "vision",
  "\\bbos" + "ch\\b",
];
const FORBIDDEN = new RegExp(FORBIDDEN_PARTS.join("|"), "gi");
const SKIP_DIRS = new Set(["node_modules", "dist", ".git"]);
const SKIP_FILES = new Set(["bun.lock", "package-lock.json"]);
const BINARY_EXT = /\.(png|webp|jpg|jpeg|gif|mp4|webm|ico|woff2?|ttf|glb)$/i;

const violations = [];

function walk(dir) {
  for (const entry of readdirSync(dir)) {
    if (SKIP_DIRS.has(entry)) continue;
    const full = join(dir, entry);
    const st = statSync(full);
    if (st.isDirectory()) {
      walk(full);
      continue;
    }
    if (SKIP_FILES.has(entry) || BINARY_EXT.test(entry)) continue;
    const rel = relative(docsRoot, full);
    const text = readFileSync(full, "utf8");
    const lines = text.split(/\r?\n/);
    for (let i = 0; i < lines.length; i++) {
      const m = lines[i].match(FORBIDDEN);
      if (m) {
        violations.push(`${rel}:${i + 1}: matched ${JSON.stringify(m)}`);
      }
    }
  }
}

walk(docsRoot);

if (violations.length > 0) {
  console.error("Prometheus Docs scope check FAILED — forbidden terms found:");
  for (const v of violations) console.error("  " + v);
  process.exit(1);
}

console.log("Prometheus Docs scope check passed (0 forbidden terms).");
