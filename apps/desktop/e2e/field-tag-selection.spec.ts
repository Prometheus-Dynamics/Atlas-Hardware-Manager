import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

// Reported: on the Results page's 3D field a tag was always selected (tag 20 on load) and nothing cleared it. Now:
// nothing on load, a click on a tag selects it, a click on anything else or Escape clears it, a drag to orbit
// keeps it, and the Tag viewpoint frames a tag without selecting it. The field's host carries the tag its last
// frame drew as selected (data-selected-tag, "" for none).
test("the 3D field selects a tag only on a click on it, and a click away or Escape clears it", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  const ws = app.locator('[data-workspace="field"]');
  const host = ws.locator(".three-host");
  await expect.poll(async () => Number((await host.getAttribute("data-tags-shown")) ?? -1), SETTLE).toBeGreaterThan(0);
  await expect(host).toHaveAttribute("data-selected-tag", "");

  // The Tag viewpoint frames a tag, and selects nothing.
  await ws.locator('[data-space="tag"]').click();
  await expect(host).toHaveAttribute("data-tags-shown", "1", SETTLE);
  await app.waitForTimeout(300);
  await expect(host).toHaveAttribute("data-selected-tag", "");
  await ws.locator('[data-space="field"]').click();
  await expect.poll(async () => Number((await host.getAttribute("data-tags-shown")) ?? -1), SETTLE).toBeGreaterThan(1);

  // A tag on the canvas, clear of the side panel and the notice over the view (the host lists where each drawn tag
  // is); the click on it is a real pointer click.
  const canvas = host.locator("canvas");
  const box = (await canvas.boundingBox())!;
  const dock = (await ws.locator("aside.field-dock").first().boundingBox())!;
  const tagAt = async () => {
    for (const entry of ((await host.getAttribute("data-tags-at")) ?? "").split(" ").filter(Boolean)) {
      const [key, xy] = entry.split("@");
      const [x, y] = xy!.split(",").map(Number);
      const px = box.x + x!;
      const py = box.y + y!;
      if (px > box.x + 20 && px < dock.x - 20 && py > box.y + box.height * 0.4 && py < box.y + box.height - 20) return { key: key!, x: px, y: py };
    }
    return null;
  };
  await expect.poll(tagAt, SETTLE).not.toBeNull();
  const tag = (await tagAt())!;
  const away = { x: box.x + 24, y: box.y + box.height - 24 };

  await app.mouse.click(tag.x, tag.y);
  await expect(host).toHaveAttribute("data-selected-tag", tag.key);

  // A click on empty space or the floor clears it.
  await app.mouse.click(away.x, away.y);
  await expect(host).toHaveAttribute("data-selected-tag", "");

  // Escape clears it too.
  await app.mouse.click(tag.x, tag.y);
  await expect(host).toHaveAttribute("data-selected-tag", tag.key);
  await app.keyboard.press("Escape");
  await expect(host).toHaveAttribute("data-selected-tag", "");

  // A drag to orbit is not a click away.
  await app.mouse.click(tag.x, tag.y);
  await expect(host).toHaveAttribute("data-selected-tag", tag.key);
  await app.mouse.move(away.x, away.y);
  await app.mouse.down();
  await app.mouse.move(away.x + 80, away.y - 30, { steps: 8 });
  await app.mouse.up();
  await app.waitForTimeout(300);
  await expect(host).toHaveAttribute("data-selected-tag", tag.key);
});
