// The core-link hold-off (src/lib/api/linkHold.ts): a board already shown connected is declared gone only after
// one retry cycle of silence, a link that never connected shows at once, and a real loss still shows.
import { expect, test } from "@playwright/test";
import { RETRY_CAP_MS, holdLeft, shownLoss } from "../src/lib/api/linkHold";

test("a 1.5 s blip on a connected link is not shown (the banner flicker)", () => {
  const loss = { reason: "fetch failed", since: 10_000 };
  expect(shownLoss(loss, 10_000 + 1500, true)).toBe("");
  expect(holdLeft(loss, 10_000 + 1500, true)).toBe(RETRY_CAP_MS - 1500);
});

test("a loss that outlasts the hold is shown with its reason", () => {
  const loss = { reason: "fetch failed", since: 10_000 };
  expect(shownLoss(loss, 10_000 + RETRY_CAP_MS - 1, true)).toBe("");
  expect(shownLoss(loss, 10_000 + RETRY_CAP_MS, true)).toBe("fetch failed");
  expect(shownLoss(loss, 10_000 + 60_000, true)).toBe("fetch failed");
  expect(holdLeft(loss, 10_000 + RETRY_CAP_MS, true)).toBe(0);
});

test("a link that never connected shows its state at once", () => {
  const loss = { reason: "no route", since: 10_000 };
  expect(shownLoss(loss, 10_000, false)).toBe("no route");
  expect(holdLeft(loss, 10_000, false)).toBe(0);
});

test("no loss shows nothing", () => {
  expect(shownLoss(null, 10_000, true)).toBe("");
  expect(shownLoss(null, 10_000, false)).toBe("");
});
