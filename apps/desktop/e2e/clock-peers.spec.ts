import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

// Two-board sync (HeliOS docs/two-board-sync.md): a board's Overview shows its clock against each peer it hears, from
// board.clock.peers: in sync while the board leans on a fresh method, drifting when none is fresh.
const ID = DEMO.running.id;
const peer = (using: string | null, offsetNs: number, sigmaNs: number) => ({
  node: "raze-b",
  at_ns: 5_000_000_000,
  offset_ns: offsetNs,
  sigma_ns: sigmaNs,
  drift_ppb: 3.1,
  drift_sigma_ppb: 0.4,
  using,
  methods: [{ method: "orion_exchange", accepted: 40, refused: 2 }],
});

test("a board's Overview shows its clock against each peer: in sync with its method, drifting with none fresh", async ({ app, bridge }) => {
  await demoSettled(app);
  await bridge.call("sim.node", { helios_catalog: 3 });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id: ID })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.clock.peers");
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  const info = app.locator("[data-board-info]");
  await expect(info).toBeVisible(SETTLE);
  // The board hears no peer: no clock chip.
  await expect(info.locator("[data-clock-peer]")).toHaveCount(0);

  await bridge.call("sim.node", { clock_peers: [peer("orion_exchange", 12_400, 800)] });
  const chip = info.locator('[data-clock-peer="raze-b"]');
  await expect(chip).toHaveText("Clock vs raze-b: In sync · +12.4 µs ± 0.8 µs · network exchange", SETTLE);
  await expect(chip).toHaveAttribute("data-clock-state", "in-sync");

  // No method fresh: the offset is carried by drift alone.
  await bridge.call("sim.node", { clock_peers: [peer(null, -2_350_000, 410_000)] });
  await expect(chip).toHaveText("Clock vs raze-b: Drifting · −2.35 ms ± 0.41 ms", SETTLE);
  await expect(chip).toHaveAttribute("data-clock-state", "drifting");

  await bridge.call("sim.node", { clock_peers: [] });
  await expect(info.locator("[data-clock-peer]")).toHaveCount(0, SETTLE);
});
