<script lang="ts">
  // Dedicated Hardware & IMU deep-dive page:
  // - Unified IMU & Motion panel: 3D Raze CAD viewer + grouped multi-axis X/Y/Z charts
  //   (Accelerometer X/Y/Z, Gyroscope X/Y/Z, Magnetometer X/Y/Z — all 3 axes guaranteed!)
  // - System & Environmental telemetry: strictly real time-series sensors (NEVER camera controls
  //   like exposure, frame_length, or analog_gain!)
  // - Scrollable full Hardware & Lemnos Device Inventory (zero bottom clipping / dead space!)
  import type { BoardDevice, BoardReading } from "./types";
  import ImuViewer from "./ImuViewer.svelte";
  import LiveChart from "./LiveChart.svelte";
  import MultiChart, { type AxisSeries } from "./MultiChart.svelte";

  let {
    boardId = "",
    isRaze = true,
    hardware = [],
    stale = false,
  }: {
    boardId?: string;
    isRaze?: boolean;
    hardware?: BoardDevice[];
    stale?: boolean;
  } = $props();

  // Strictly exclude camera/driver configuration registers from time-series sensor charts.
  const CONFIG_PATTERNS = [
    "exposure",
    "frame_length",
    "analog_gain",
    "digital_gain",
    "gain",
    "vblank",
    "hblank",
    "pixel_rate",
    "test_pattern",
    "shutter",
    "white_balance",
    "brightness",
    "contrast",
    "saturation",
    "fps_target",
    "target_fps",
    "pwm_target",
    "interval",
    "period",
    "threshold",
    "timeout",
    "quaternion.",
    "orientation.",
    "confidence",
    "disturbance",
  ];

  function isConfigSetting(r: BoardReading): boolean {
    if (r.item === "control" || r.item === "action" || r.settable === true) return true;
    const lo = r.name.toLowerCase();
    return CONFIG_PATTERNS.some((p) => lo.includes(p));
  }

  type MultiGroup = { id: string; title: string; unit: string; series: AxisSeries[] };

  // Build grouped 3-axis X/Y/Z IMU & Magnetometer charts and track consumed keys so they never duplicate.
  const grouped = $derived.by(() => {
    const consumed = new Set<string>();
    const imuCharts: MultiGroup[] = [];

    const axisColors = ["#ef4444", "#10b981", "#f59e0b"];
    const collectTriad = (
      id: string,
      title: string,
      defaultUnit: string,
      matchAxis: (name: string) => "X" | "Y" | "Z" | null,
    ) => {
      const found = new Map<"X" | "Y" | "Z", { key: string; seed: number[]; unit: string }>();
      for (const dev of hardware) {
        for (const r of dev.readings) {
          if (r.number === null && r.history.length === 0) continue;
          const axis = matchAxis(r.name.toLowerCase());
          if (!axis || found.has(axis)) continue;
          const key = `${dev.name}:${r.name}`;
          found.set(axis, {
            key,
            seed: r.history.length > 0 ? r.history : r.number !== null ? [r.number] : [],
            unit: r.unit ?? defaultUnit,
          });
          consumed.add(key);
        }
      }
      if (found.size > 0) {
        const order: ("X" | "Y" | "Z")[] = ["X", "Y", "Z"];
        const series: AxisSeries[] = [];
        let unit = defaultUnit;
        order.forEach((ax, idx) => {
          const item = found.get(ax);
          if (item) {
            if (item.unit) unit = item.unit;
            series.push({ label: ax, scalarKey: item.key, color: axisColors[idx]!, seed: item.seed });
          }
        });
        imuCharts.push({ id, title, unit, series });
      }
    };

    collectTriad("accel", "Accelerometer (X / Y / Z)", "m/s²", (n) => {
      if (n === "acceleration.x" || n === "accel_x" || n === "accel.x" || n === "ax") return "X";
      if (n === "acceleration.y" || n === "accel_y" || n === "accel.y" || n === "ay") return "Y";
      if (n === "acceleration.z" || n === "accel_z" || n === "accel.z" || n === "az") return "Z";
      return null;
    });

    collectTriad("gyro", "Gyroscope (X / Y / Z)", "rad/s", (n) => {
      if (n === "angular_rate.x" || n === "gyro_x" || n === "gyro.x" || n === "gx") return "X";
      if (n === "angular_rate.y" || n === "gyro_y" || n === "gyro.y" || n === "gy") return "Y";
      if (n === "angular_rate.z" || n === "gyro_z" || n === "gyro.z" || n === "gz") return "Z";
      return null;
    });

    collectTriad("mag", "Magnetometer (X / Y / Z)", "µT", (n) => {
      if (n === "magnetic_field.x" || n === "mag_x" || n === "mag.x" || n === "mx") return "X";
      if (n === "magnetic_field.y" || n === "mag_y" || n === "mag.y" || n === "my") return "Y";
      if (n === "magnetic_field.z" || n === "mag_z" || n === "mag.z" || n === "mz") return "Z";
      return null;
    });

    // Remaining genuine real-time sensor/system metrics (excluding controls, config registers, and raw Euler/quat).
    const PALETTE = ["#ef4444", "#10b981", "#f59e0b", "#c084fc", "#fb923c", "#fb7185"];
    const systemCharts: {
      key: string;
      label: string;
      unit: string;
      seed: number[];
      warnHigh: number | null;
      color: string;
    }[] = [];

    for (const dev of hardware) {
      const devLabel = dev.shown.replace(/^lemnos\./, "");
      for (const r of dev.readings) {
        if (r.number === null && r.history.length === 0) continue;
        const key = `${dev.name}:${r.name}`;
        if (consumed.has(key) || isConfigSetting(r)) continue;
        const lo = r.name.toLowerCase();
        if (lo === "roll" || lo === "pitch" || lo === "yaw" || lo === "qw" || lo === "qx" || lo === "qy" || lo === "qz") continue;
        systemCharts.push({
          key,
          label: `${devLabel} · ${r.name.replaceAll("_", " ").replaceAll(".", " ")}`,
          unit: r.unit ?? "",
          seed: r.history.length > 0 ? r.history : r.number !== null ? [r.number] : [],
          warnHigh: r.warn_high,
          color: PALETTE[systemCharts.length % PALETTE.length]!,
        });
      }
    }

    return { imuCharts, systemCharts };
  });

  const devTone = (dev: BoardDevice) => {
    const h = (dev.health ?? "").toLowerCase();
    if (h === "ok" || h === "healthy") return "ok";
    if (h === "degraded" || h === "warn" || dev.state === "retrying") return "warn";
    if (h) return "err";
    return dev.state === "running" ? "ok" : "neu";
  };
</script>

<div class="hw-scroll" class:stale data-panel-hardware>
  <!-- Section 1: Unified IMU & Motion (3D Raze CAD + Multi-Axis X/Y/Z Charts) -->
  <div class="hw-imu-grid">
    <ImuViewer {boardId} {isRaze} {hardware} />

    <div class="imu-charts-col" data-hw-charts>
      {#if grouped.imuCharts.length > 0}
        {#each grouped.imuCharts as mc (mc.id)}
          <MultiChart {boardId} title={mc.title} unit={mc.unit} series={mc.series} />
        {/each}
      {:else if grouped.systemCharts.length > 0}
        <div class="sys-grid">
          {#each grouped.systemCharts.slice(0, 6) as spec (spec.key)}
            <LiveChart
              {boardId}
              scalarKey={spec.key}
              seed={spec.seed}
              color={spec.color}
              unit={spec.unit}
              label={spec.label}
              warnHigh={spec.warnHigh}
            />
          {/each}
        </div>
      {:else}
        <div class="empty-box" style="margin:0">
          <div>Waiting for live IMU &amp; sensor streams from Orion…</div>
        </div>
      {/if}
    </div>
  </div>

  <!-- Section 2: System & Environmental Sensors (strictly non-config time series) -->
  {#if grouped.imuCharts.length > 0 && grouped.systemCharts.length > 0}
    <div class="hw-section">
      <div class="hw-subhead">
        <b>System &amp; Environmental Telemetry</b>
        <span class="chip neu">{grouped.systemCharts.length} live sensors</span>
      </div>
      <div class="sys-grid" style="padding:10px">
        {#each grouped.systemCharts as spec (spec.key)}
          <LiveChart
            {boardId}
            scalarKey={spec.key}
            seed={spec.seed}
            color={spec.color}
            unit={spec.unit}
            label={spec.label}
            warnHigh={spec.warnHigh}
          />
        {/each}
      </div>
    </div>
  {/if}

  <!-- Section 3: Complete Hardware & Lemnos Device Inventory -->
  <div class="hw-section">
    <div class="hw-subhead">
      <b>Hardware &amp; Lemnos Devices</b>
      <span class="chip neu">{hardware.length} reported</span>
    </div>
    <div class="hw-table">
      {#each hardware as dev (dev.name)}
        <div class="hw-row" data-device={dev.name}>
          <span class="dot {devTone(dev) === 'neu' ? 'off' : devTone(dev)}"></span>
          <b class="ell">{dev.shown}</b>
          <span class="faint mono ell">{dev.bus ?? dev.kind ?? "—"}</span>
          <span class="chip {devTone(dev)}">{dev.health ?? dev.state ?? "reported"}</span>
          <span class="faint ell">{dev.health_reason ?? dev.reason ?? (dev.contracts.join(", ") || "nominal")}</span>
        </div>
      {:else}
        <div class="faint" style="padding:10px;font-size:11px">No hardware devices reported yet.</div>
      {/each}
    </div>
  </div>
</div>

<style>
  .hw-scroll {
    flex: 1;
    min-height: 0;
    height: 100%;
    overflow-y: auto;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .hw-scroll.stale {
    opacity: 0.72;
  }
  .hw-imu-grid {
    display: grid;
    grid-template-columns: minmax(300px, 0.95fr) minmax(0, 1.45fr);
    gap: 12px;
    align-items: start;
    flex: none;
  }
  @media (max-width: 960px) {
    .hw-imu-grid {
      grid-template-columns: 1fr;
    }
  }
  .imu-charts-col {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .sys-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
    gap: 8px;
  }
  .hw-section {
    border: 1px solid var(--glass-border);
    border-radius: 6px;
    background: var(--inset);
    overflow: hidden;
    flex: none;
  }
  .hw-subhead {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 11px;
    border-bottom: 1px solid var(--hairline);
    font-size: 11px;
    background: var(--glass);
  }
  .hw-table {
    display: flex;
    flex-direction: column;
  }
  .hw-row {
    display: grid;
    grid-template-columns: 10px minmax(120px, 0.95fr) minmax(80px, 0.6fr) auto minmax(0, 1.4fr);
    align-items: center;
    gap: 8px;
    padding: 6px 11px;
    font-size: 11px;
    border-bottom: 1px solid var(--hairline);
  }
  .hw-row:last-child {
    border-bottom: 0;
  }
</style>
