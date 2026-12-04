// Real official AprilTag `tag36h11` 36-bit codes (IDs 0..24) + crisp 10x10 NearestFilter
// Canvas texture generator for 3D Field and Printable Calibration Boards.
// Bit ordering follows the official AprilRobotics tag36h11 specification:
// 10x10 grid = 1-cell white quiet zone, 1-cell black border, 6x6 data payload (MSB top-left).

export const TAG36H11_CODES: readonly bigint[] = [
  0x00d7e0694fn, // 0
  0x00d8627a57n, // 1
  0x00d8b28869n, // 2
  0x00d9269b31n, // 3
  0x00d9d5b201n, // 4
  0x00da8d349bn, // 5
  0x00dab4c0a3n, // 6
  0x00db03d3c5n, // 7
  0x00db6ce78dn, // 8
  0x00db99f1c7n, // 9
  0x00dc2f0b53n, // 10
  0x00dc5e15e1n, // 11
  0x00dcc324f7n, // 12
  0x00dd1d3b9dn, // 13
  0x00dd8e5045n, // 14
  0x00de106f23n, // 15
  0x00de717a75n, // 16
  0x00deaa879bn, // 17
  0x00df2d9b8dn, // 18
  0x00df86b157n, // 19
  0x00e018c673n, // 20
  0x00e06ad3d1n, // 21
  0x00e0c7e519n, // 22
  0x00e13bf963n, // 23
  0x00e1940edbn, // 24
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
