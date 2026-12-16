// Real official AprilTag 3.4.5 `tag36h11` 36-bit codes (IDs 0..63, matching Eidos `dict_apriltag_36h11`)
// + crisp 10x10 NearestFilter Canvas texture generator for 3D Field and Printable Calibration Boards.
// Bit ordering follows the official AprilRobotics tag36h11 specification:
// 10x10 grid = 1-cell white quiet zone, 1-cell black border, 6x6 data payload (MSB = row 0 col 0, 1 = white, 0 = black).

export const TAG36H11_CODES: readonly bigint[] = [
  0xd5d628584n, // 0
  0xd97f18b49n, // 1
  0xdd280910en, // 2
  0xe479e9c98n, // 3
  0xebcbca822n, // 4
  0xf31dab3acn, // 5
  0x056a5d085n, // 6
  0x10652e1d4n, // 7
  0x22b1dfeadn, // 8
  0x265ad0472n, // 9
  0x34fe91b86n, // 10
  0x3ff962cd5n, // 11
  0x43a25329an, // 12
  0x474b4385fn, // 13
  0x4e9d243e9n, // 14
  0x5246149aen, // 15
  0x5997f5538n, // 16
  0x683bb6c4cn, // 17
  0x6be4a7211n, // 18
  0x7e3158eean, // 19
  0x81da494afn, // 20
  0x858339a74n, // 21
  0x8cd51a5fen, // 22
  0x9f21cc2d7n, // 23
  0xa2cabc89cn, // 24
  0xadc58d9ebn, // 25
  0xb16e7dfb0n, // 26
  0xb8c05eb3an, // 27
  0xd25ef139dn, // 28
  0xd607e1962n, // 29
  0xe4aba3076n, // 30
  0x2dde6a3dan, // 31
  0x43d40c678n, // 32
  0x5620be351n, // 33
  0x64c47fa65n, // 34
  0x686d7002an, // 35
  0x6c16605efn, // 36
  0x6fbf50bb4n, // 37
  0x8d06d39dcn, // 38
  0x9f53856b5n, // 39
  0xadf746dc9n, // 40
  0xbc9b084ddn, // 41
  0xd290aa77bn, // 42
  0xd9e28b305n, // 43
  0xe4dd5c454n, // 44
  0xfad2fe6f2n, // 45
  0x181a8151an, // 46
  0x26be42c2en, // 47
  0x2e10237b8n, // 48
  0x405cd5491n, // 49
  0x7742eab1cn, // 50
  0x85e6ac230n, // 51
  0x8d388cdban, // 52
  0x9f853ea93n, // 53
  0xc41ea2445n, // 54
  0xcf1973594n, // 55
  0x14a34a333n, // 56
  0x31eacd15bn, // 57
  0x6c79d2dabn, // 58
  0x73cbb3935n, // 59
  0x89c155bd3n, // 60
  0x8d6a46198n, // 61
  0x91133675dn, // 62
  0xa708d89fbn, // 63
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
