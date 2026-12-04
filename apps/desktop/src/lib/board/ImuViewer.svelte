<script lang="ts">
  // Zero-dependency 3D IMU orientation viewer driven by live board telemetry.
  // Accepts explicit Euler (roll/pitch/yaw), quaternion (qw/qx/qy/qz), or derives live tilt
  // directly from accelerometer (accel_x/y/z) and gyro readings. Supports pointer orbit drag.
  import type { BoardDevice } from "./types";

  let { hardware = [] }: { hardware: BoardDevice[] } = $props();

  type Vec3 = [number, number, number];
  const vecSub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
  const vecDot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const vecCross = (a: Vec3, b: Vec3): Vec3 => [
    a[1] * b[2] - a[2] * b[1],
    a[2] * b[0] - a[0] * b[2],
    a[0] * b[1] - a[1] * b[0],
  ];
  const vecNorm = (a: Vec3): Vec3 => {
    const l = Math.hypot(a[0], a[1], a[2]) || 1;
    return [a[0] / l, a[1] / l, a[2] / l];
  };
  const rotXYZ = (p: Vec3, r: number, pt: number, y: number): Vec3 => {
    let [x, yy, z] = p;
    const cr = Math.cos(r), sr = Math.sin(r);
    [yy, z] = [yy * cr - z * sr, yy * sr + z * cr];
    const cp = Math.cos(pt), sp = Math.sin(pt);
    [x, z] = [x * cp + z * sp, -x * sp + z * cp];
    const cy = Math.cos(y), sy = Math.sin(y);
    [x, yy] = [x * cy - yy * sy, x * sy + yy * cy];
    return [x, yy, z];
  };

  // Extract live orientation in radians from hardware readings.
  const imu = $derived.by(() => {
    const vals = new Map<string, number>();
    let source = "";
    for (const dev of hardware) {
      if (dev.state === "off") continue;
      for (const r of dev.readings) {
        if (r.number === null) continue;
        const k = r.name.toLowerCase();
        if (!vals.has(k)) vals.set(k, r.number);
        if (
          !source &&
          (k.includes("accel") || k.includes("gyro") || k === "roll" || k === "pitch" || k === "yaw" || k === "quat_w")
        ) {
          source = dev.shown.replace(/^lemnos\./, "");
        }
      }
    }
    const get = (...keys: string[]) => {
      for (const k of keys) {
        const v = vals.get(k);
        if (v !== undefined) return v;
      }
      return undefined;
    };

    const qw = get("quat_w", "qw"), qx = get("quat_x", "qx"), qy = get("quat_y", "qy"), qz = get("quat_z", "qz");
    if (qw !== undefined && qx !== undefined && qy !== undefined && qz !== undefined) {
      const sinr = 2 * (qw * qx + qy * qz);
      const cosr = 1 - 2 * (qx * qx + qy * qy);
      const sinp = Math.max(-1, Math.min(1, 2 * (qw * qy - qz * qx)));
      const siny = 2 * (qw * qz + qx * qy);
      const cosy = 1 - 2 * (qy * qy + qz * qz);
      return {
        live: true,
        source: source || "imu",
        roll: Math.atan2(sinr, cosr),
        pitch: Math.asin(sinp),
        yaw: Math.atan2(siny, cosy),
        ax: get("accel_x", "ax"),
        ay: get("accel_y", "ay"),
        az: get("accel_z", "az"),
      };
    }

    const r = get("roll", "roll_rad"), p = get("pitch", "pitch_rad"), y = get("yaw", "yaw_rad");
    if (r !== undefined || p !== undefined || y !== undefined) {
      const toRad = (v: number) => (Math.abs(v) > 6.5 ? (v * Math.PI) / 180 : v);
      return {
        live: true,
        source: source || "imu",
        roll: toRad(r ?? 0),
        pitch: toRad(p ?? 0),
        yaw: toRad(y ?? 0),
        ax: get("accel_x", "ax"),
        ay: get("accel_y", "ay"),
        az: get("accel_z", "az"),
      };
    }

    const ax = get("accel_x", "ax", "acc_x");
    const ay = get("accel_y", "ay", "acc_y");
    const az = get("accel_z", "az", "acc_z");
    if (ax !== undefined && ay !== undefined && az !== undefined) {
      const roll = Math.atan2(ay, az || 0.0001);
      const pitch = Math.atan2(-ax, Math.hypot(ay, az) || 0.0001);
      const gz = get("gyro_z", "gz") ?? 0;
      return { live: true, source: source || "accelerometer", roll, pitch, yaw: gz * 0.25, ax, ay, az };
    }
    return { live: false, source: "", roll: 0, pitch: 0, yaw: 0, ax: undefined, ay: undefined, az: undefined };
  });

  let canvas = $state<HTMLCanvasElement | null>(null);
  let camYaw = $state(0.68);
  let camPitch = $state(0.46);
  let dragging = $state(false);
  let lastPt = { x: 0, y: 0 };

  function down(e: PointerEvent) {
    dragging = true;
    lastPt = { x: e.clientX, y: e.clientY };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!dragging) return;
    camYaw -= (e.clientX - lastPt.x) * 0.01;
    camPitch = Math.max(-1.25, Math.min(1.35, camPitch + (e.clientY - lastPt.y) * 0.01));
    lastPt = { x: e.clientX, y: e.clientY };
  }
  function up() {
    dragging = false;
  }

  $effect(() => {
    const el = canvas;
    if (!el) return;
    const { roll, pitch, yaw, live } = imu;
    const cy = camYaw;
    const cp = camPitch;

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const rect = el.getBoundingClientRect();
    const W = Math.max(200, Math.floor(rect.width));
    const H = Math.max(140, Math.floor(rect.height));
    if (el.width !== W * dpr || el.height !== H * dpr) {
      el.width = W * dpr;
      el.height = H * dpr;
    }
    const ctx = el.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, W, H);

    const style = getComputedStyle(document.documentElement);
    const colAccent = style.getPropertyValue("--accent").trim() || "#22d3ee";
    const colOk = style.getPropertyValue("--ok").trim() || "#10b981";
    const colErr = style.getPropertyValue("--err").trim() || "#f43f5e";
    const colInfo = style.getPropertyValue("--info").trim() || "#38bdf8";
    const colMuted = style.getPropertyValue("--fg-faint").trim() || "#64748b";
    const colPanel = style.getPropertyValue("--glass-strong").trim() || "#1f293b";

    const dist = 3.4;
    const camPos: Vec3 = [dist * Math.cos(cp) * Math.cos(cy), dist * Math.cos(cp) * Math.sin(cy), dist * Math.sin(cp)];
    const fwd = vecNorm(vecSub([0, 0, 0], camPos));
    const right = vecNorm(vecCross(fwd, [0, 0, 1]));
    const up = vecNorm(vecCross(right, fwd));
    const fov = (46 * Math.PI) / 180;
    const f = (W * 0.5) / Math.tan(fov * 0.5);

    const proj = (p: Vec3) => {
      const rel = vecSub(p, camPos);
      const z = vecDot(rel, fwd);
      return { x: W * 0.5 + (vecDot(rel, right) / z) * f, y: H * 0.5 - (vecDot(rel, up) / z) * f, z };
    };

    // Ground horizon grid
    ctx.strokeStyle = "rgba(148,163,184,0.16)";
    ctx.lineWidth = 1;
    const gZ = -0.65;
    for (let i = -3; i <= 3; i++) {
      const a = proj([i * 0.45, -1.35, gZ]);
      const b = proj([i * 0.45, 1.35, gZ]);
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
      ctx.stroke();
      const c = proj([-1.35, i * 0.45, gZ]);
      const d = proj([1.35, i * 0.45, gZ]);
      ctx.beginPath();
      ctx.moveTo(c.x, c.y);
      ctx.lineTo(d.x, d.y);
      ctx.stroke();
    }

    const xf = (p: Vec3) => rotXYZ(p, roll, pitch, yaw);

    // 3D Compute Board + Camera Lens Box (painter's algorithm)
    const makeBox = (cx: number, cy0: number, cz: number, hx: number, hy: number, hz: number, topFill: string, sideFill: string) => {
      const raw: Vec3[] = [
        [cx - hx, cy0 - hy, cz - hz], [cx + hx, cy0 - hy, cz - hz], [cx + hx, cy0 + hy, cz - hz], [cx - hx, cy0 + hy, cz - hz],
        [cx - hx, cy0 - hy, cz + hz], [cx + hx, cy0 - hy, cz + hz], [cx + hx, cy0 + hy, cz + hz], [cx - hx, cy0 + hy, cz + hz],
      ];
      const v = raw.map(xf);
      const defs: [number[], string][] = [
        [[4, 5, 6, 7], topFill],
        [[0, 3, 2, 1], sideFill],
        [[0, 1, 5, 4], sideFill],
        [[2, 3, 7, 6], sideFill],
        [[1, 2, 6, 5], sideFill],
        [[3, 0, 4, 7], sideFill],
      ];
      return defs.map(([idx, fill]) => {
        const pts = idx.map((i) => proj(v[i] ?? [0, 0, 0]));
        const depth = pts.reduce((s, p) => s + p.z, 0) / pts.length;
        return { pts, fill, depth };
      });
    };

    const faces = [
      ...makeBox(0, 0, 0, 0.72, 0.52, 0.08, live ? "rgba(34,211,238,0.28)" : colPanel, "rgba(30,41,59,0.88)"),
      ...makeBox(0.54, 0, 0.16, 0.2, 0.2, 0.12, "rgba(16,185,129,0.34)", "rgba(15,23,42,0.92)"),
    ].sort((a, b) => b.depth - a.depth);

    for (const face of faces) {
      ctx.beginPath();
      face.pts.forEach((p, i) => (i === 0 ? ctx.moveTo(p.x, p.y) : ctx.lineTo(p.x, p.y)));
      ctx.closePath();
      ctx.fillStyle = face.fill;
      ctx.fill();
      ctx.strokeStyle = live ? colAccent : colMuted;
      ctx.lineWidth = 1.1;
      ctx.stroke();
    }

    // Oriented XYZ Axes
    const origin = proj(xf([0, 0, 0]));
    const axes: [Vec3, string, string][] = [
      [[1.15, 0, 0], colErr, "X"],
      [[0, 0.95, 0], colOk, "Y"],
      [[0, 0, 0.85], colInfo, "Z"],
    ];
    ctx.font = "600 10px ui-monospace, monospace";
    for (const [tip, color, label] of axes) {
      const end = proj(xf(tip));
      ctx.strokeStyle = color;
      ctx.lineWidth = 1.8;
      ctx.beginPath();
      ctx.moveTo(origin.x, origin.y);
      ctx.lineTo(end.x, end.y);
      ctx.stroke();
      ctx.fillStyle = color;
      ctx.fillText(label, end.x + 4, end.y + 3);
    }
  });

  const deg = (r: number) => `${((r * 180) / Math.PI).toFixed(1)}°`;
</script>

<div class="imu-card" data-imu-viewer>
  <div class="imu-head">
    <span class="up muted">3D Orientation</span>
    <span class="chip {imu.live ? 'ok' : 'neu'}">
      {#if imu.live}<span class="dot ok pulse"></span>{imu.source}{:else}Reference frame{/if}
    </span>
    <span class="sp"></span>
    <button type="button" class="btn sm quiet" onclick={() => { camYaw = 0.68; camPitch = 0.46; }}>Reset view</button>
  </div>
  <div class="imu-stage">
    <canvas bind:this={canvas} onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up}></canvas>
  </div>
  <div class="imu-foot mono">
    <span>Roll <b>{deg(imu.roll)}</b></span>
    <span>Pitch <b>{deg(imu.pitch)}</b></span>
    <span>Yaw <b>{deg(imu.yaw)}</b></span>
    {#if imu.ax !== undefined && imu.ay !== undefined && imu.az !== undefined}
      <span class="faint">a=({imu.ax.toFixed(2)}, {imu.ay.toFixed(2)}, {imu.az.toFixed(2)})</span>
    {:else if !imu.live}
      <span class="faint">No live IMU stream</span>
    {/if}
  </div>
</div>

<style>
  .imu-card {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--hairline);
    border-radius: 6px;
    background: var(--inset);
    min-height: 195px;
    overflow: hidden;
  }
  .imu-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
  }
  .imu-stage {
    flex: 1;
    min-height: 132px;
    position: relative;
  }
  .imu-stage canvas {
    width: 100%;
    height: 100%;
    display: block;
    cursor: grab;
    touch-action: none;
  }
  .imu-stage canvas:active {
    cursor: grabbing;
  }
  .imu-foot {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    padding: 5px 8px;
    border-top: 1px solid var(--hairline);
    font-size: 10.5px;
    color: var(--fg-muted);
    background: var(--glass);
  }
  .imu-foot b {
    color: var(--fg);
  }
</style>
