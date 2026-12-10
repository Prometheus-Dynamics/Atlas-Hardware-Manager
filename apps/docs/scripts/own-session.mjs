// A recording runs in a session of its own, never the desktop's (scripts/headless.sh says why): it refuses to start in
// any other, and says so, failing, if the desktop's document mount is gone when it ends.

import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const check = join(dirname(fileURLToPath(import.meta.url)), "../../../scripts/session-check.sh");

function docMounted() {
  const at = `/run/user/${process.getuid()}/doc`;
  return readFileSync("/proc/self/mountinfo", "utf8").split("\n").some((line) => line.split(" ")[4] === at);
}

export function requireOwnSession() {
  if (process.platform !== "linux") return;
  if (spawnSync(check, ["--own"], { stdio: "inherit" }).status !== 0) process.exit(1);
  if (!docMounted()) return;
  process.on("exit", () => {
    if (docMounted()) return;
    console.error("the desktop's document mount went away during this run: Flatpak apps do not start until `systemctl --user restart xdg-document-portal`");
    process.exitCode = 1;
  });
}
