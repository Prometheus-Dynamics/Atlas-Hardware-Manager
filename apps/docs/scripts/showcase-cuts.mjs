// The showcase cuts, as data: which shots, how many of the song's bars each, and which shot takes the drop.
// capture-showcase.mjs builds any of them from the recorded sections (`--cut <name>`); a new cut costs no recording.
//
// A shot is one of:
//   { shot: "<turntable shot>", from, to }  a span (in the shot's own authored seconds) of a turntable shot
//                                            (showcase-turntable.ts), drawn at exactly its bars: never re-recorded.
//   { rec: "<Atlas section>", from, to }     a span (seconds) of a recorded Atlas section (sections/<rec>.mp4), played
//                                            as fast as it must be to fill its bars (0.75 to 2 times, else refused).
// `view: [x, y, zoom, x, y, zoom]` on a turntable shot is a close-up: the 1920 by 1080 point in the middle of the
// picture and how near, where the shot starts and where it ends.
// `bars` may be a half bar or one beat, a quarter (the cut lands on the song's half-bar or beat line). `drop: true` marks the shot whose first frame
// is the song's drop: it must start on a whole bar. Each cut's song carries its attribution, as the song's own video
// grants it (CLAIMS, Music); `read` is the date its terms were read there.

// The grant each song's own video gives (read there on the date its `read` says), in its words; Bandcamp shows these
// songs as "all rights reserved", so this clause is the grant relied on.
export const grantOf = (song) =>
  `You can use this song in monetized YouTube videos alongside your own original content if you include the following attribution clause: Song "${song.title}" by Creo ${song.link} — You can not re-upload any audio or visual content by itself for promotional purposes or otherwise.`;

const RESTLESS = {
  file: "/home/sozo/Documents/music/creo/Creo - Restless.flac",
  title: "Restless",
  link: "https://youtu.be/SjuTaXwlNoE",
  read: "2026-12-10",
};
const RED_HORIZON = {
  file: "/home/sozo/Documents/music/creo/Creo - Red Horizon.flac",
  title: "Red Horizon",
  link: "https://youtu.be/kmYgwc4QYhE",
  read: "2026-12-10",
};
const HEATSEEKER = {
  file: "/home/sozo/Documents/music/creo/Creo - Heatseeker.flac",
  title: "Heatseeker",
  link: "https://youtu.be/lqqTl943nS0",
  read: "2026-12-10",
};
const INTO_THE_NIGHT = {
  file: "/home/sozo/Documents/music/creo/Creo - Into the Night.flac",
  title: "Into the Night",
  link: "https://youtu.be/pTaMImXesvA",
  read: "2026-12-09",
};

// The races are one turntable shot (Raze 0 to 8 s, SystemCore 8 to 12 s, capture-showcase.mjs RACES), the accelerator
// another. Each is one whole picture, then close-ups of it, so no bar of the song holds a still.
const race = (from, to, bars, view) => ({ shot: "race", from, to, bars, ...(view && { view }) });
const npu = (from, to, bars, view) => ({ shot: "npu", from, to, bars, ...(view && { view }) });
const OURS = [900, 450, 1.15, 1240, 430, 2.1]; // the first race's winning bar and its fps
const OTHERS = [960, 600, 1.2, 1240, 620, 2.1]; // the two under it
const TIMES = [640, 960, 1.6, 630, 960, 1.78]; // how many times, and the near tie under it
const SC_OURS = [900, 440, 1.2, 1270, 410, 2.1];
const SC_TIMES = [540, 810, 1.6, 520, 810, 1.95];
const NPU_FPS = [640, 380, 1.4, 500, 310, 1.9];
const NPU_MS = [860, 560, 1.08, 800, 575, 1.2];
const NPU_CPU = [520, 810, 1.5, 430, 815, 2.1];

export const CUTS = {
  // 1. SPEED: performance against others only. The drop is the Raze race's first frame.
  speed: {
    song: RESTLESS,
    shots: [
      { shot: "open", from: 1.6, to: 8, bars: 2 },
      { ...race(0.35, 1.95, 1), drop: true },
      race(1.8, 3.4, 1, OURS),
      race(3.2, 4.8, 1, OTHERS),
      race(4.8, 6.4, 1, TIMES),
      race(6.0, 7.6, 1),
      race(8, 9.6, 1),
      race(9.6, 10.4, 0.5, SC_OURS),
      race(10.6, 11.4, 0.5, SC_TIMES),
      race(10.2, 11.6, 1),
      npu(0, 1.6, 1, NPU_FPS),
      npu(0.9, 2.5, 1, NPU_MS),
      npu(2.8, 4.4, 1, NPU_CPU),
      npu(4, 5.6, 1),
      // Once more, on the half bars.
      race(5, 5.8, 0.5, OURS),
      race(5.6, 6.4, 0.5, TIMES),
      race(10.4, 11.2, 0.5, SC_OURS),
      npu(4, 4.8, 0.5, NPU_FPS),
      { shot: "close", from: 0, to: 8, bars: 3 },
    ],
  },
  // 2. THE FULL RUN: v2.3 on a new song, quicker, with what has landed since (Add-ons, Capture Diagnostics).
  // The drop is the Raze race's first frame. Up to it the turning board is the spine, with one-beat glimpses of what is
  // coming: one a bar, then two a bar in the two bars before the drop. It shows no graph: a pipeline's step times on
  // the simulated board are figures it made up.
  full: {
    song: RED_HORIZON,
    shots: [
      { shot: "open", from: 1.0, to: 3.2, bars: 1 },
      { shot: "open", from: 3.2, to: 4.7, bars: 0.75 },
      { rec: "see", from: 0.4, to: 0.9, bars: 0.25 }, // the tags
      { shot: "lens", from: 0, to: 1, bars: 0.5 },
      { rec: "where", from: 2.1, to: 2.6, bars: 0.25 }, // the field
      { shot: "lens", from: 1.4, to: 1.95, bars: 0.25 },
      { shot: "ports", from: 0, to: 1, bars: 0.5 },
      { rec: "depth", from: 3.9, to: 4.4, bars: 0.25 },
      { shot: "ports", from: 1.4, to: 1.95, bars: 0.25 },
      { shot: "inside", from: 0.3, to: 0.8, bars: 0.25 },
      { rec: "where", from: 5.2, to: 5.7, bars: 0.25 }, // the field from the camera's place
      { shot: "inside", from: 1.3, to: 1.8, bars: 0.25 },
      { rec: "depth", from: 0.3, to: 0.8, bars: 0.25 },
      { shot: "open", from: 5.2, to: 5.75, bars: 0.25 },
      { rec: "see", from: 3.5, to: 4, bars: 0.25 }, // the game pieces and a robot
      { shot: "open", from: 6.2, to: 6.75, bars: 0.25 },
      race(0.55, 1.1, 0.25), // the race's bar filling
      { ...race(0.35, 2.15, 1), drop: true },
      race(2, 3.8, 1, OURS),
      race(3.8, 5.4, 1, TIMES),
      race(5.8, 7.6, 1),
      race(8, 9.8, 1),
      race(9.8, 11.6, 1, SC_TIMES),
      npu(0, 1.8, 1, NPU_FPS),
      npu(0.9, 2.7, 1, NPU_MS),
      npu(2.7, 5.4, 1),
      { rec: "plug", bars: 3 },
      { rec: "see", bars: 3 },
      { rec: "where", bars: 4 },
      { rec: "depth", bars: 2 },
      { rec: "ai", bars: 2 },
      { rec: "setup", bars: 1.5 },
      { rec: "mount", bars: 2 },
      { rec: "leds", bars: 1 },
      { rec: "addons", bars: 2.5 },
      { rec: "capture", bars: 1.5 },
      { shot: "close", from: 0, to: 8, bars: 3.5 },
    ],
  },
  // 3. PLUG IN TO POSE: one story. The drop is the first frame of the tags.
  pose: {
    song: HEATSEEKER,
    shots: [
      { rec: "plug", bars: 3 },
      { rec: "tags", bars: 3, drop: true },
      { rec: "where", bars: 4 },
      { rec: "depth", bars: 2.5 },
      { shot: "close", from: 0, to: 8, bars: 2.5 },
    ],
  },
  // v2.3 as it was cut (2026-12-09), kept as a description so it can be built again (without its graph heatmap).
  "v2.3": {
    song: INTO_THE_NIGHT,
    shots: [
      { shot: "open", from: 0, to: 8, bars: 4 },
      { shot: "lens", from: 0, to: 2, bars: 1 },
      { shot: "ports", from: 0, to: 2, bars: 1 },
      { shot: "inside", from: 0, to: 2, bars: 1 },
      { shot: "race", from: 0, to: 12, bars: 6, drop: true },
      { shot: "npu", from: 0, to: 6, bars: 3 },
      { rec: "plug", bars: 3 },
      { rec: "see", bars: 3 },
      { rec: "where", bars: 4 },
      { rec: "depth", bars: 2 },
      { rec: "ai", bars: 2 },
      { rec: "setup", bars: 2 },
      { rec: "mount", bars: 2 },
      { rec: "leds", bars: 1 },
      { rec: "slots", bars: 1 },
      { rec: "diag", bars: 1 },
      { shot: "close", from: 0, to: 8, bars: 4 },
    ],
  },
};
