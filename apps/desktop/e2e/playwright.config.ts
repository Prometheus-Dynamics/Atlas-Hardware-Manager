// The click tests: the built UI, served by the UI bridge (the real core with the simulated
// devices), in headless Chromium. Run through scripts/ui-gate.sh, which builds both first.
import { defineConfig } from "@playwright/test";
import { LOAD_FACTOR } from "./load";

export default defineConfig({
  testDir: ".",
  outputDir: process.env.ATLAS_E2E_OUT ?? "../test-results",
  fullyParallel: true,
  // 8 workers: the suite's tests mostly wait on the app's own timers, not the CPU. At nice 10 and
  // load 55-73 (2026-11-24): 4 workers 52-54 s, 6 workers 35-50 s, 8 workers 32-35 s for 15% more
  // CPU. 8 had been refused at nice 19, where other deps' builds starved the suite.
  workers: 8,
  retries: 0,
  reporter: [["list"]],
  // A test's waits for the app key off the app being ready (`Bridge.ready`, `acted` in bridge.ts),
  // not off a time: on a computer whose CPUs a neighbour's compile takes, the app is slow and the
  // test waits for it (scripts/ui-starve.sh, a diagnostic). The timeout only ends a test that hangs.
  // The 8 s of an `expect` is left for the page drawing what the app already holds. The timeout is
  // 120 s on an idle computer and grows with the load per CPU (load.ts): at a gate's load of about
  // 100 on 26 CPUs a whole flash and two boot tries took longer than 120 s (2026-12-01).
  timeout: Math.round(120_000 * LOAD_FACTOR),
  expect: { timeout: 8_000 },
  use: {
    browserName: "chromium",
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
