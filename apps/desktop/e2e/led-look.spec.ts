// An LED state's look (src/lib/led/ledLook.ts): the pattern text the board keeps, read, written and drawn as Lemnos
// draws it.
import { expect, test } from "@playwright/test";
import { drawLook, lookText, parseLook } from "../src/lib/led/ledLook";

test("a look reads and writes back as the board keeps it", () => {
  for (const text of [
    "breathe #0040ff period=4000 brightness=31",
    "comet #00c8ff period=1200 tail=6 brightness=31",
    "solid #00ff40 brightness=38",
    "halves #ff8000 #000000 period=1000 brightness=38",
    "breathe #0040ff period=4000 fast=500 floor=10 brightness=31",
    "off",
  ]) {
    expect(lookText(parseLook(text)!)).toBe(text);
  }
  expect(parseLook("solid #f00")!.colour).toBe("#ff0000");
  expect(parseLook("sparkle #ffffff")).toBeNull();
});

test("a look is drawn as the board draws it", () => {
  const lit = (text: string, at: number) => drawLook(parseLook(text)!, 16, at).map((p) => Math.round(p[2]!));
  // Its head goes once round in a period, its tail behind it.
  expect(lit("comet #0000ff period=1600 tail=2 brightness=255", 300).map((b, i) => (b ? [i, b] : null)).filter(Boolean)).toEqual([[2, 128], [3, 255]]);
  // At the bottom of its breath it keeps Lemnos's floor.
  expect(lit("breathe #0000ff period=1000 brightness=255", 0)[0]).toBe(24);
  expect(lit("breathe #0000ff period=1000 brightness=255", 500)[0]).toBe(255);
  expect(lit("blink #0000ff period=1000 brightness=128", 400)[0]).toBe(128);
  expect(lit("blink #0000ff period=1000 brightness=128", 600)[0]).toBe(0);
  const halves = lit("halves #0000ff #000000 period=1000 brightness=255", 0);
  expect([halves[0], halves[15]]).toEqual([255, 0]);
});
