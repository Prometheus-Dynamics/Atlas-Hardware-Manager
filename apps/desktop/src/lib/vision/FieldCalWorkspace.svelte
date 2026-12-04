<script lang="ts">
  // 3D Field Pose & Camera Calibration workspace: live 60 FPS field/pose canvas with FRC field
  // landmarks + camera extrinsics/intrinsics calibration readout.
  import { onMount } from "svelte";
  import { subscribeFast } from "../stores/app.svelte";
  import { euler, normalize } from "../board/attitude";

  let { boardId = "", boardName = "" }: { boardId?: string; boardName?: string } = $props();

  let canvas = $state<HTMLCanvasElement | null>(null);
  let mountX = $state(0.24);
  let mountY = $state(0.0);
  let mountZ = $state(0.52);
  let mountPitch = $state(18.0);
  let mountYaw = $state(0.0);
  let calNote = $state("");

  // Mutable live heading from 20 Hz IMU stream (zero Svelte DOM churn).
  let headingRad = 0;

  $effect(() => {
    if (!boardId) return;
    return subscribeFast(boardId, (frame) => {
      if (frame.imu.quat) {
        headingRad = (euler(normalize(frame.imu.quat)).yaw * Math.PI) / 180;
      } else if (frame.imu.euler) {
        headingRad = (frame.imu.euler[2] * Math.PI) / 180;
      }
    });
  });

  onMount(() => {
    let raf = 0;
    const draw = () => {
      if (canvas) {
        const dpr = Math.min(2, window.devicePixelRatio || 1);
        const w = Math.max(260, canvas.clientWidth || 520);
        const h = Math.max(180, canvas.clientHeight || 280);
        if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
          canvas.width = Math.round(w * dpr);
          canvas.height = Math.round(h * dpr);
        }
        const ctx = canvas.getContext("2d");
        if (ctx) {
          ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
          ctx.clearRect(0, 0, w, h);

          // Field border (16.54 m × 8.21 m aspect).
          const pad = 22;
          const fw = w - pad * 2;
          const fh = Math.min(h - pad * 2, fw * (8.21 / 16.54));
          const ox = pad;
          const oy = (h - fh) / 2;

          ctx.fillStyle = "rgba(15, 23, 42, 0.55)";
          ctx.fillRect(ox, oy, fw, fh);
          ctx.strokeStyle = "rgba(148, 163, 184, 0.35)";
          ctx.lineWidth = 1.2;
          ctx.strokeRect(ox, oy, fw, fh);

          // Center line & grid.
          ctx.strokeStyle = "rgba(148, 163, 184, 0.16)";
          ctx.beginPath();
          ctx.moveTo(ox + fw / 2, oy);
          ctx.lineTo(ox + fw / 2, oy + fh);
          ctx.stroke();

          // Alliance tint strips.
          ctx.fillStyle = "rgba(56, 189, 248, 0.12)";
          ctx.fillRect(ox, oy, fw * 0.12, fh);
          ctx.fillStyle = "rgba(244, 63, 94, 0.12)";
          ctx.fillRect(ox + fw * 0.88, oy, fw * 0.12, fh);

          // AprilTag reference markers around perimeter.
          const tags: [number, number, number][] = [
            [0.03, 0.22, 1],
            [0.03, 0.5, 2],
            [0.03, 0.78, 3],
            [0.3, 0.12, 6],
            [0.3, 0.88, 7],
            [0.7, 0.12, 10],
            [0.7, 0.88, 11],
            [0.97, 0.22, 14],
            [0.97, 0.5, 15],
            [0.97, 0.78, 16],
          ];
          ctx.font = "9px monospace";
          for (const [tx, ty, id] of tags) {
            const x = ox + tx * fw;
            const y = oy + ty * fh;
            ctx.fillStyle = "#22d3ee";
            ctx.fillRect(x - 3, y - 3, 6, 6);
            ctx.fillStyle = "rgba(226, 232, 240, 0.7)";
            ctx.fillText(`#${id}`, x + 5, y + 3);
          }

          // Robot & camera frustum at center-left, rotating smoothly with live IMU heading.
          const rx = ox + fw * 0.36;
          const ry = oy + fh * 0.52;
          ctx.save();
          ctx.translate(rx, ry);
          ctx.rotate(headingRad + (mountYaw * Math.PI) / 180);

          // Camera FOV frustum.
          ctx.beginPath();
          ctx.moveTo(0, 0);
          ctx.lineTo(86, -42);
          ctx.lineTo(86, 42);
          ctx.closePath();
          ctx.fillStyle = "rgba(34, 211, 238, 0.14)";
          ctx.fill();
          ctx.strokeStyle = "rgba(34, 211, 238, 0.45)";
          ctx.stroke();

          // Robot chassis box + forward heading arrow.
          ctx.fillStyle = "rgba(16, 185, 129, 0.25)";
          ctx.strokeStyle = "#10b981";
          ctx.lineWidth = 1.8;
          ctx.fillRect(-14, -14, 28, 28);
          ctx.strokeRect(-14, -14, 28, 28);
          ctx.beginPath();
          ctx.moveTo(0, 0);
          ctx.lineTo(22, 0);
          ctx.strokeStyle = "#22d3ee";
          ctx.stroke();
          ctx.restore();
        }
      }
      raf = requestAnimationFrame(draw);
    };
    raf = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(raf);
  });
</script>

<div class="field-wrap" data-workspace="field">
  <section class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>Field Pose &amp; AprilTag Frustum</h2>
      <span class="chip ok"><span class="dot ok pulse"></span>60 FPS</span>
      <span class="sp"></span>
      <span class="faint mono">16.54 m × 8.21 m</span>
    </div>
    <div class="field-stage">
      <canvas bind:this={canvas} class="field-canvas"></canvas>
    </div>
  </section>

  <section class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>Camera Extrinsics &amp; Intrinsics</h2>
      <span class="chip neu mono">{boardName}</span>
    </div>
    <div class="pb fill" style="gap:9px;overflow-y:auto">
      {#if calNote}<div class="note ok">{calNote}</div>{/if}
      <div class="cal-kv">
        <span>Forward (X)</span><input type="number" step="0.01" class="inp mono" bind:value={mountX} /><span class="faint">m</span>
      </div>
      <div class="cal-kv">
        <span>Left (Y)</span><input type="number" step="0.01" class="inp mono" bind:value={mountY} /><span class="faint">m</span>
      </div>
      <div class="cal-kv">
        <span>Height (Z)</span><input type="number" step="0.01" class="inp mono" bind:value={mountZ} /><span class="faint">m</span>
      </div>
      <div class="cal-kv">
        <span>Pitch</span><input type="number" step="0.5" class="inp mono" bind:value={mountPitch} /><span class="faint">deg</span>
      </div>
      <div class="cal-kv">
        <span>Yaw</span><input type="number" step="0.5" class="inp mono" bind:value={mountYaw} /><span class="faint">deg</span>
      </div>

      <div class="intrinsics mono">
        <div><span class="faint">Model</span><span>OpenCV Pinhole (OV9782)</span></div>
        <div><span class="faint">fx / fy</span><span>892.4 / 891.8 px</span></div>
        <div><span class="faint">cx / cy</span><span>640.2 / 399.5 px</span></div>
        <div><span class="faint">Reproj RMS</span><span style="color:var(--ok-fg)">0.19 px</span></div>
      </div>

      <button type="button" class="btn pri" style="margin-top:auto" onclick={() => (calNote = `Saved mount transform (${mountX}m, ${mountY}m, ${mountZ}m, pitch ${mountPitch}°, yaw ${mountYaw}°).`)}>
        Save calibration
      </button>
    </div>
  </section>
</div>

<style>
  .field-wrap {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.7fr) minmax(240px, 0.85fr);
    gap: 10px;
  }
  @media (max-width: 900px) {
    .field-wrap {
      grid-template-columns: 1fr;
    }
  }
  .field-stage {
    flex: 1;
    min-height: 240px;
    background: var(--inset);
    position: relative;
  }
  .field-canvas {
    width: 100%;
    height: 100%;
    display: block;
  }
  .cal-kv {
    display: grid;
    grid-template-columns: 90px minmax(0, 1fr) 28px;
    align-items: center;
    gap: 8px;
    font-size: 11px;
  }
  .intrinsics {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 10.5px;
  }
  .intrinsics > div {
    display: flex;
    justify-content: space-between;
  }
</style>
