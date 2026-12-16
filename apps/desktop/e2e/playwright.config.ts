// The click tests: the built UI, served by the UI bridge (the real core with the simulated
// devices), in headless Chromium. Run through scripts/ui-gate.sh, which builds both first.
import { availableParallelism } from "node:os";
import { defineConfig } from "@playwright/test";
import { LOAD_FACTOR } from "./load";

// Scale Playwright workers to the runner's CPU budget: 8 on multi-core workstations, 2 on small
// 2-4 vCPU CI runners where 8 Chromium processes starve frame-rate and rAF timing assertions.
const CPUS = availableParallelism();
// The tests reach nothing of the desktop: no display, no compositor socket, no session bus (the browser, given one,
// leaves the cgroup it was started in; see launchOptions). Set here, before the workers start, so the workers, the
// bridges and the browsers they start all go without.
delete process.env.DISPLAY;
delete process.env.WAYLAND_DISPLAY;
process.env.DBUS_SESSION_BUS_ADDRESS = "disabled:";
const WORKERS = process.env.ATLAS_E2E_WORKERS
  ? Math.max(1, Number(process.env.ATLAS_E2E_WORKERS))
  : process.env.CI
    ? Math.max(2, Math.min(4, Math.floor(CPUS / 2)))
    : Math.max(2, Math.min(8, CPUS));

export default defineConfig({
  testDir: ".",
  outputDir: process.env.ATLAS_E2E_OUT ?? "../test-results",
  fullyParallel: true,
  workers: WORKERS,
  retries: 0,
  reporter: [["list"]],
  // A test's waits for the app key off the app being ready (`Bridge.ready`, `acted` in bridge.ts),
  // not off a time: on a computer whose CPUs a neighbour's compile takes, the app is slow and the
  // test waits for it (scripts/ui-starve.sh, a diagnostic). The timeout only ends a test that hangs.
  // Both test timeout and expect timeout scale with LOAD_FACTOR so slow/contended runners don't flake.
  timeout: Math.round(120_000 * LOAD_FACTOR),
  expect: { timeout: Math.round(8_000 * Math.min(4, LOAD_FACTOR)) },
  use: {
    browserName: "chromium",
    // The browser runs without the desktop (the environment above): given a session bus, Chromium asks systemd for its
    // own scope (app-org.chromium.Chromium-<pid>.scope in app.slice) and leaves the cgroup it was started in, so a run
    // in the host's timed slice drew its frames outside it, beside every desktop app (2026-12-09, e2e/conditions.ts).
    // ATLAS_E2E_GPU=1: the page draws on the host's GPU through its render node (ANGLE over EGL, offscreen; no display,
    // no window) instead of in software (SwiftShader took 3.8-5.2 cores for one 3D view, 2026-12-09). Off by default:
    // CI has no GPU; ui-gate.sh turns it on for its timed runs on the bench host (coordinator, 2026-12-09).
    launchOptions: {
      env: { ...process.env },
      args: process.env.ATLAS_E2E_GPU === "1" ? ["--use-angle=gl-egl", "--ignore-gpu-blocklist"] : [],
    },
    colorScheme: "dark",
    deviceScaleFactor: 1,
    viewport: { width: 1320, height: 860 },
    // A red test is explained from its own run: Playwright's page snapshot at the failure
    // (error-context.md), a screenshot, the bridge's request log and the app's log (see
    // bridge.ts); a test that passes keeps none. The full trace is off unless ATLAS_E2E_TRACE=1:
    // recorded for every test it cost 45% of the suite's CPU (2026-11-24, load ~85-165:
    // 196 CPU-s with it, 106 without, 83 tests at 4 workers).
    trace: process.env.ATLAS_E2E_TRACE === "1" ? "retain-on-failure" : "off",
    screenshot: "only-on-failure",
  },
});
