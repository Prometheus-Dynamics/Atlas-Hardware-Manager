// How a team's robot model is lit (studioScene's createRobotModelMesh): its parts' own colours read, and a
// see-through part is seen through. A CAD export colours most parts by their vertices with no material, and glTF's
// default for those is metal, which under the studio's room reflections went near-white whatever the colour (Jack's
// green and grey parts read white in Calibration). A polycarbonate part is a BLEND material with alpha 0.25, and must
// show what is behind it. The model here is made up: a green block (vertex colours, no material), the same block
// inside a clear shell (alpha 0.25), and a block of CAD's light grey (Jack's frame: what made the hopper read as a
// solid white box), each seen in Calibration's mount view and judged by their pixels.
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";
import { countScreenDraws, drawnAtRest, screenDraws } from "./frames";

type Box = { min: number[]; max: number[]; rgb?: [number, number, number]; material?: number };

/** A GLB of boxes (glTF axes: x forward, y up), each coloured by its vertices or given a material. */
function boxesGlb(boxes: Box[], materials: object[]): string {
  const parts: Buffer[] = [];
  const views: object[] = [];
  const accessors: object[] = [];
  let offset = 0;
  const add = (buf: Buffer, acc: object) => {
    views.push({ buffer: 0, byteOffset: offset, byteLength: buf.length });
    accessors.push({ bufferView: views.length - 1, ...acc });
    parts.push(buf);
    offset += buf.length;
    return accessors.length - 1;
  };
  const meshes = boxes.map((b) => {
    const pos = new Float32Array(24);
    for (let i = 0; i < 8; i++) pos.set([i & 1 ? b.max[0]! : b.min[0]!, i & 2 ? b.max[1]! : b.min[1]!, i & 4 ? b.max[2]! : b.min[2]!], i * 3);
    // prettier-ignore
    const idx = new Uint16Array([0,2,1, 1,2,3, 4,5,6, 5,7,6, 0,1,4, 1,5,4, 2,6,3, 3,6,7, 0,4,2, 2,4,6, 1,3,5, 3,7,5]);
    const attributes: Record<string, number> = {
      POSITION: add(Buffer.from(pos.buffer), { componentType: 5126, count: 8, type: "VEC3", min: b.min, max: b.max }),
    };
    if (b.rgb) {
      const col = Buffer.alloc(32);
      for (let i = 0; i < 8; i++) col.set([...b.rgb, 255], i * 4);
      attributes.COLOR_0 = add(col, { componentType: 5121, normalized: true, count: 8, type: "VEC4" });
    }
    const indices = add(Buffer.from(idx.buffer), { componentType: 5123, count: idx.length, type: "SCALAR" });
    return { primitives: [{ attributes, indices, ...(b.material === undefined ? {} : { material: b.material }) }] };
  });
  const bin = Buffer.concat(parts);
  const doc = {
    asset: { version: "2.0" },
    scene: 0,
    scenes: [{ nodes: boxes.map((_, i) => i) }],
    nodes: boxes.map((_, i) => ({ name: `part ${i}`, mesh: i })),
    meshes,
    materials,
    accessors,
    bufferViews: views,
    buffers: [{ byteLength: bin.length }],
  };
  let text = Buffer.from(JSON.stringify(doc));
  text = Buffer.concat([text, Buffer.alloc((4 - (text.length % 4)) % 4, 0x20)]);
  const chunk = (len: number, kind: string) => {
    const c = Buffer.alloc(8);
    c.writeUInt32LE(len, 0);
    c.write(kind, 4, "latin1");
    return c;
  };
  const head = Buffer.alloc(12);
  head.write("glTF", 0);
  head.writeUInt32LE(2, 4);
  head.writeUInt32LE(12 + 8 + text.length + 8 + bin.length, 8);
  return Buffer.concat([head, chunk(text.length, "JSON"), text, chunk(bin.length, "BIN\0"), bin]).toString("base64");
}

const GREY: Box = { min: [-0.25, 0, -0.25], max: [0.25, 0.5, 0.25], rgb: [198, 208, 216] };
const GREEN: Box = { min: [-0.25, 0, -0.25], max: [0.25, 0.5, 0.25], rgb: [40, 170, 60] };
const SHELL: Box = { min: [-0.4, 0, -0.4], max: [0.4, 0.65, 0.4], material: 0 };
const POLYCARBONATE = {
  name: "polycarbonate",
  pbrMetallicRoughness: { baseColorFactor: [0.7, 0.78, 0.92, 0.25], metallicFactor: 0, roughnessFactor: 0.1 },
  alphaMode: "BLEND",
  doubleSided: true,
};

test("a robot model's own colours read, and its see-through parts are seen through", async ({ app, bridge }) => {
  test.setTimeout(180_000);
  await demoSettled(app);
  await bridge.call("sim.node", { helios: true, styx: true });
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="calibration"]').click();
  const calib = app.locator('[data-workspace="calibration"]');
  await calib.locator("[data-calib-flow]").getByRole("tab", { name: /Mount/ }).click();
  const host = calib.locator(".three-host");
  const canvas = host.locator("canvas");
  await countScreenDraws(app);

  /** Sends `glb_b64` as the robot model, and reads the view's pixels once it is drawn and still: how many are the
   * block's green, and how many are blown out to near-white. */
  let drawn = "";
  const look = async (glb_b64: string) => {
    const since = await screenDraws(canvas);
    await bridge.call("robot_model.put", { name: "look", glb_b64 });
    await expect.poll(async () => {
      const now = (await host.getAttribute("data-robot-model")) ?? "";
      return now.startsWith("look#") && now !== drawn ? now : "";
    }, SETTLE).not.toBe("");
    drawn = (await host.getAttribute("data-robot-model"))!;
    await drawnAtRest(app, canvas, since);
    const png = (await host.screenshot()).toString("base64");
    return app.evaluate(async (b64) => {
      const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
      const bmp = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
      const canvas = new OffscreenCanvas(bmp.width, bmp.height);
      const g = canvas.getContext("2d")!;
      g.drawImage(bmp, 0, 0);
      const px = g.getImageData(0, 0, bmp.width, bmp.height).data;
      let green = 0;
      let white = 0;
      for (let i = 0; i < px.length; i += 4) {
        const [r, gg, b] = [px[i]!, px[i + 1]!, px[i + 2]!];
        // The block's (40, 170, 60) is linear, as glTF vertex colours are: about (110, 214, 134) on screen, shaded.
        if (gg > 80 && gg > r * 1.2 && gg > b * 1.2) green++;
        if (r > 225 && gg > 225 && b > 225) white++;
      }
      return { green, white, all: px.length / 4 };
    }, png);
  };

  const plain = await look(boxesGlb([GREEN], []));
  console.log("plain", plain);
  // The block reads green: thousands of its pixels, and nothing blown out to white.
  expect(plain.green).toBeGreaterThan(plain.all * 0.01);
  expect(plain.white).toBeLessThan(plain.all * 0.002);

  const shelled = await look(boxesGlb([GREEN, SHELL], [POLYCARBONATE]));
  console.log("shelled", shelled);
  // Seen through the clear shell, the block still reads green; an opaque shell would hide it entirely.
  expect(shelled.green).toBeGreaterThan(plain.green * 0.4);
  expect(shelled.white).toBeLessThan(shelled.all * 0.002);

  // CAD's light grey (an uncoloured aluminium part) reads as grey metal, not blown out to white: the block covers
  // about a fifth of the view; drawn as paint under the studio's light it was 15% near-white, as metal under 2%
  // (the top's sheen).
  const grey = await look(boxesGlb([GREY], []));
  console.log("grey", grey);
  expect(grey.white).toBeLessThan(grey.all * 0.04);
  await bridge.call("robot_model.clear", {});
});
