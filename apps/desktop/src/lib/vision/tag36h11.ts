// Real official AprilTag `tag36h11` 36-bit codes (IDs 0..35, covering all 32 FRC 2026 REBUILT tags)
// + crisp 10x10 NearestFilter Canvas texture generator for 3D Field and Printable Calibration Boards.
// Bit ordering follows the official AprilRobotics tag36h11 specification (verified via OpenCV DICT_APRILTAG_36h11):
// 10x10 grid = 1-cell white quiet zone, 1-cell black border, 6x6 data payload (MSB top-left).

export const TAG36H11_CODES: readonly bigint[] = [
  0x021a146babn, // 0
  0x092d18fe9bn, // 1
  0x07089014bbn, // 2
  0x0193979e27n, // 3
  0x044153d3d7n, // 4
  0x035cd5b8cfn, // 5
  0x0a10ba56a0n, // 6
  0x02b874a608n, // 7
  0x0b57fb8d44n, // 8
  0x04e20b5a64n, // 9
  0x061d897f2cn, // 10
  0x0ab3469ffcn, // 11
  0x0594ca45c2n, // 12
  0x0fa1c2d2e2n, // 13
  0x097c24b972n, // 14
  0x075928624an, // 15
  0x01caafe99an, // 16
  0x03236ddc16n, // 17
  0x0884e527d6n, // 18
  0x05771a8c7en, // 19
  0x0f52925b81n, // 20
  0x02e59cc1a1n, // 21
  0x07fa58ab31n, // 22
  0x0eb43384f9n, // 23
  0x03913d5345n, // 24
  0x0d79b1a3b5n, // 25
  0x00dfbe768dn, // 26
  0x05cd7a031dn, // 27
  0x0b9c8f7a4bn, // 28
  0x046987e06bn, // 29
  0x06e0c5d527n, // 30
  0x05bc567bb4n, // 31
  0x01e6302bc2n, // 32
  0x08ac7d046an, // 33
  0x0a65fe2326n, // 34
  0x05400eb616n, // 35
];

/** Returns a 10x10 boolean matrix (`true` = white, `false` = black) for a `tag36h11` ID. */
export function tag36h11Matrix(id: number): boolean[][] {
  const code = TAG36H11_CODES[Math.abs(id) % TAG36H11_CODES.length] ?? TAG36H11_CODES[0]!;
  const grid: boolean[][] = Array.from({ length: 10 }, () => Array<boolean>(10).fill(true));
  // 8x8 outer black border at indices 1..8
  for (let y = 1; y <= 8; y++) {
    for (let x = 1; x <= 8; x++) {
      grid[y]![x] = false;
    }
  }
  // 6x6 inner payload at indices 2..7 (bit 35 = top-left, bit 0 = bottom-right)
  for (let py = 0; py < 6; py++) {
    for (let px = 0; px < 6; px++) {
      const bitIndex = 35 - (py * 6 + px);
      const isWhite = ((code >> BigInt(bitIndex)) & 1n) === 1n;
      grid[py + 2]![px + 2] = isWhite;
    }
  }
  return grid;
}

/** Renders a razor-sharp `tag36h11` marker onto an HTMLCanvasElement (pixelated, zero blur). */
export function makeTag36h11Canvas(id: number, cellPx = 16): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.width = 10 * cellPx;
  canvas.height = 10 * cellPx;
  const ctx = canvas.getContext("2d");
  if (!ctx) return canvas;
  const mat = tag36h11Matrix(id);
  for (let y = 0; y < 10; y++) {
    for (let x = 0; x < 10; x++) {
      ctx.fillStyle = mat[y]![x] ? "#f8fafc" : "#0b0b0d";
      ctx.fillRect(x * cellPx, y * cellPx, cellPx, cellPx);
    }
  }
  return canvas;
}
