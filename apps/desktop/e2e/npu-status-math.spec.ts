// npuStatus as a function: the one verdict the Overview, the Hardware page and an AI pipeline show.
import { expect, test } from "@playwright/test";
import { npuStatus } from "../src/lib/board/npuStatus";
import type { BoardDevice } from "../src/lib/board/types";

const dev = (over: Partial<BoardDevice>): BoardDevice => ({
  name: "lemnos.npu",
  shown: "npu",
  bus: "usb",
  kind: "compute",
  state: "running",
  reason: null,
  health: "ok",
  health_reason: null,
  contracts: ["npu/1"],
  listed: true,
  not_answering_for: null,
  readings: [],
  ...over,
});

test("a degraded or failed NPU never reads Ready, whatever its state", () => {
  for (const state of ["running", "retrying", "off", null] as const) {
    for (const health of ["degraded", "failed", "held"]) {
      const s = npuStatus([dev({ state, health, health_reason: "why" })]);
      expect(s.state, `${state} ${health}`).not.toBe("ready");
      expect(s.word).not.toContain("Ready");
    }
  }
  expect(npuStatus([dev({ health: "degraded", health_reason: "bringing the chip up" })])).toEqual({
    state: "degraded",
    word: "Degraded",
    reason: "bringing the chip up",
    device: "npu",
  });
});

test("Ready needs running and ok; retrying is Not ready with the board's reason; none is Not present", () => {
  expect(npuStatus([dev({})]).state).toBe("ready");
  expect(npuStatus([dev({ health: null })]).state).toBe("not-ready");
  expect(npuStatus([dev({ state: "retrying", reason: "retrying: attempt 3" })])).toMatchObject({
    state: "not-ready",
    word: "Not ready",
    reason: "retrying: attempt 3",
  });
  expect(npuStatus([]).word).toBe("Not present");
  // Not listed, or not an NPU: not present.
  expect(npuStatus([dev({ listed: false })]).state).toBe("absent");
  expect(npuStatus([dev({ contracts: ["sim.gauge/1"] })]).state).toBe("absent");
  // Two NPUs: the worst shows.
  expect(npuStatus([dev({}), dev({ shown: "npu2", health: "degraded" })]).device).toBe("npu2");
});
