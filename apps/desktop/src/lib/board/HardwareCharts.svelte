<script lang="ts">
  // Unified Hardware Screen:
  // - 3D Orientation Viewer + Unified Interactive Canvas Charts (X/Y/Z with Combined/Split + hover tooltip)
  // - Grouped Interactive Hardware Controls: USB-A & USB-C Power ON/OFF switches, LED Ring color/mode & Locate,
  //   IMU Calibration, and System Controls (invoking real Orion actions!)
  // - System & Environmental Telemetry (strictly non-config real-time sensors via the same UnifiedChart)
  // - Collapsible compact Lemnos Device Health table (no raw dump cluttering the main view)
  import { call } from "../api/client";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import type { BoardAction, BoardDevice, BoardReading } from "./types";
  import ImuViewer from "./ImuViewer.svelte";
  import UnifiedChart, { type ChartSeries } from "./UnifiedChart.svelte";

  let {
    boardId = "",
    isRaze = true,
    online = true,
    hardware = [],
    actions = [],
    stale = false,
  }: {
    boardId?: string;
    isRaze?: boolean;
    online?: boolean;
    hardware?: BoardDevice[];
    actions?: BoardAction[];
    stale?: boolean;
  } = $props();

  let busy = $state("");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let ringColor = $state("#e5484d");
  let ringMode = $state("solid");

  async function invoke(label: string, action: string, args?: string | string[]) {
    if (!boardId || !online || busy) return;
    busy = action;
    notice = null;
    try {
      const out = await call<string>("board.action", { id: boardId, action, args });
      notice = { tone: "ok", text: out ? `${label}: ${out}` : `${label}: done.` };
    } catch (e) {
      notice = { tone: "err", text: `${label}: ${e instanceof Error ? e.message : String(e)}` };
    } finally {
      busy = "";
    }
  }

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

  // Detect interactive hardware controls from Orion devices & published actions.
  type PowerControl = {
    id: string;
    label: string;
    isOn: boolean | null;
    detail: string;
    onAction?: string;
    offAction?: string;
    setAction?: string;
  };

  const usbControls = $derived.by((): PowerControl[] => {
    const out: PowerControl[] = [];
    for (const dev of hardware) {
      const lo = dev.name.toLowerCase();
      if (!lo.includes("usb") || !lo.includes("power")) continue;
      const label = lo.includes("usb-a") || lo.includes("usb_a")
        ? "USB-A Port Power"
        : lo.includes("usb-c") || lo.includes("usb_c")
          ? "USB-C Port Power"
          : dev.shown.replace(/^lemnos\./, "");
      const sw = dev.readings.find((r) => r.text === "on" || r.text === "off" || r.name.includes("enabled") || r.name.includes("power"));
      const isOn = sw?.text === "on" ? true : sw?.text === "off" ? false : sw?.number !== null && sw?.number !== undefined ? sw.number > 0 : dev.state === "running";
      const matchActs = actions.filter((a) => a.name.toLowerCase().includes(dev.name.toLowerCase().replace(/^lemnos\./, "")));
      const onAction = matchActs.find((a) => /\b(on|enable)\b/i.test(a.name))?.name;
      const offAction = matchActs.find((a) => /\b(off|disable)\b/i.test(a.name))?.name;
      const setAction = matchActs.find((a) => /\b(set|toggle|power)\b/i.test(a.name))?.name ?? matchActs[0]?.name;
      const volts = dev.readings.find((r) => (r.unit ?? "").toLowerCase() === "v")?.number;
      const amps = dev.readings.find((r) => (r.unit ?? "").toLowerCase() === "a")?.number;
      const detail =
        volts !== null && volts !== undefined
          ? `${volts.toFixed(2)} V${amps !== null && amps !== undefined ? ` · ${amps.toFixed(2)} A` : ""}`
          : dev.health ?? dev.state ?? "ready";
      out.push({ id: dev.name, label, isOn, detail, onAction, offAction, setAction });
    }
    return out;
  });

  const locateAction = $derived(actions.find((a) => a.name === "locate" || a.name.endsWith(".locate"))?.name ?? null);
  const ringSetAction = $derived(
    actions.find((a) => a.name.toLowerCase().includes("ring") && !a.name.toLowerCase().includes("locate"))?.name ?? null,
  );
  const imuCalAction = $derived(
    actions.find((a) => {
      const lo = a.name.toLowerCase();
      return (lo.includes("imu") || lo.includes("orientation")) && (lo.includes("cal") || lo.includes("zero") || lo.includes("reset"));
    })?.name ?? null,
  );
  const rebootAction = $derived(actions.find((a) => a.name === "system.reboot.reboot")?.name ?? null);

  async function toggleUsbPower(ctrl: PowerControl) {
    const wantOn = !ctrl.isOn;
    if (wantOn && ctrl.onAction) {
      await invoke(`${ctrl.label} ON`, ctrl.onAction);
    } else if (!wantOn && ctrl.offAction) {
      await invoke(`${ctrl.label} OFF`, ctrl.offAction);
    } else if (ctrl.setAction) {
      await invoke(`${ctrl.label} ${wantOn ? "ON" : "OFF"}`, ctrl.setAction, wantOn ? "on" : "off");
    } else {
      notice = { tone: "info", text: `${ctrl.label} is reported read-only by this board's Orion action catalog.` };
    }
  }

  async function applyRing() {
    if (ringSetAction) {
      await invoke("LED Ring", ringSetAction, [ringMode, ringColor.replace("#", "")]);
    } else if (locateAction) {
      await invoke("Locate LED Ring", locateAction);
    }
  }

  type ChartGroup = { id: string; title: string; unit: string; series: ChartSeries[]; warnHigh?: number | null };

  const grouped = $derived.by(() => {
    const consumed = new Set<string>();
    const imuCharts: ChartGroup[] = [];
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
        const series: ChartSeries[] = [];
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

    collectTriad("accel", "Accelerometer", "m/s²", (n) => {
      if (n === "acceleration.x" || n === "accel_x" || n === "accel.x" || n === "ax") return "X";
      if (n === "acceleration.y" || n === "accel_y" || n === "accel.y" || n === "ay") return "Y";
      if (n === "acceleration.z" || n === "accel_z" || n === "accel.z" || n === "az") return "Z";
      return null;
    });
    collectTriad("gyro", "Gyroscope", "rad/s", (n) => {
      if (n === "angular_rate.x" || n === "gyro_x" || n === "gyro.x" || n === "gx") return "X";
      if (n === "angular_rate.y" || n === "gyro_y" || n === "gyro.y" || n === "gy") return "Y";
      if (n === "angular_rate.z" || n === "gyro_z" || n === "gyro.z" || n === "gz") return "Z";
      return null;
    });
    collectTriad("mag", "Magnetometer", "µT", (n) => {
      if (n === "magnetic_field.x" || n === "mag_x" || n === "mag.x" || n === "mx") return "X";
      if (n === "magnetic_field.y" || n === "mag_y" || n === "mag.y" || n === "my") return "Y";
      if (n === "magnetic_field.z" || n === "mag_z" || n === "mag.z" || n === "mz") return "Z";
      return null;
    });

    const PALETTE = ["#ef4444", "#10b981", "#f59e0b", "#c084fc", "#fb923c", "#fb7185"];
    const systemCharts: ChartGroup[] = [];
    for (const dev of hardware) {
      const devLabel = dev.shown.replace(/^lemnos\./, "");
      for (const r of dev.readings) {
        if (r.number === null && r.history.length === 0) continue;
        const key = `${dev.name}:${r.name}`;
        if (consumed.has(key) || isConfigSetting(r)) continue;
        const lo = r.name.toLowerCase();
        if (lo === "roll" || lo === "pitch" || lo === "yaw" || lo === "qw" || lo === "qx" || lo === "qy" || lo === "qz") continue;
        const color = PALETTE[systemCharts.length % PALETTE.length]!;
        systemCharts.push({
          id: key,
          title: `${devLabel} · ${r.name.replaceAll("_", " ").replaceAll(".", " ")}`,
          unit: r.unit ?? "",
          warnHigh: r.warn_high,
          series: [
            {
              label: r.name.replaceAll("_", " "),
              scalarKey: key,
              color,
              seed: r.history.length > 0 ? r.history : r.number !== null ? [r.number] : [],
            },
          ],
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
  {#if notice}
    <Notice tone={notice.tone} text={notice.text} ondismiss={() => (notice = null)} />
  {/if}

  <!-- Section 1: 3D IMU Orientation + Unified Interactive Multi-Axis Charts -->
  <div class="hw-imu-grid">
    <ImuViewer
      {boardId}
      {isRaze}
      {hardware}
      onCalibrate={imuCalAction ? () => invoke("Calibrate IMU", imuCalAction) : undefined}
      calibrating={Boolean(imuCalAction && busy === imuCalAction)}
    />

    <div class="imu-charts-col" data-hw-charts>
      {#if grouped.imuCharts.length > 0}
        {#each grouped.imuCharts as mc (mc.id)}
          <UnifiedChart {boardId} title={mc.title} unit={mc.unit} series={mc.series} />
        {/each}
      {:else if grouped.systemCharts.length > 0}
        <div class="sys-grid">
          {#each grouped.systemCharts.slice(0, 6) as spec (spec.id)}
            <UnifiedChart {boardId} title={spec.title} unit={spec.unit} series={spec.series} warnHigh={spec.warnHigh} />
          {/each}
        </div>
      {:else}
        <div class="empty-box" style="margin:0">
          <div>Waiting for live IMU &amp; sensor streams from Orion…</div>
        </div>
      {/if}
    </div>
  </div>

  <!-- Section 2: Interactive Hardware Controls (USB Power, LED Ring, Locate, System) -->
  <div class="hw-controls-grid" data-hw-controls>
    <!-- USB Port Power Card -->
    <div class="ctrl-card">
      <div class="hw-subhead">
        <Icon name="plug" /><b>USB Port Power</b>
        <span class="sp"></span>
        <span class="chip neu">{usbControls.length} {usbControls.length === 1 ? "port" : "ports"}</span>
      </div>
      <div class="ctrl-body">
        {#each usbControls as ctrl (ctrl.id)}
          <div class="ctrl-row" data-usb-power={ctrl.id}>
            <div>
              <b>{ctrl.label}</b>
              <div class="faint mono" style="font-size:10.5px">{ctrl.detail}</div>
            </div>
            <button
              type="button"
              class="sw {ctrl.isOn ? 'on' : ''}"
              role="switch"
              aria-checked={Boolean(ctrl.isOn)}
              aria-label={ctrl.label}
              disabled={!online || !!busy}
              onclick={() => toggleUsbPower(ctrl)}
            ></button>
          </div>
        {:else}
          <div class="faint" style="font-size:11px">No switchable USB power rails reported on this board.</div>
        {/each}
      </div>
    </div>

    <!-- LED Ring & Locate Card -->
    <div class="ctrl-card">
      <div class="hw-subhead">
        <Icon name="locate" /><b>LED Ring &amp; Locate</b>
        <span class="sp"></span>
        {#if locateAction}
          <button
            type="button"
            class="btn sm pri"
            disabled={!online || !!busy}
            onclick={() => invoke("Locate Board", locateAction)}
          >
            <Icon name="locate" />{busy === locateAction ? "Flashing…" : "Locate Flash"}
          </button>
        {/if}
      </div>
      <div class="ctrl-body">
        <div class="ring-row">
          <label class="ring-pick">
            <span class="faint">Color</span>
            <input type="color" bind:value={ringColor} />
          </label>
          <select class="sel" bind:value={ringMode}>
            <option value="solid">Solid</option>
            <option value="pulse">Pulse</option>
            <option value="rainbow">Rainbow</option>
            <option value="off">Off</option>
          </select>
          <button
            type="button"
            class="btn sm"
            disabled={!online || !!busy || (!ringSetAction && !locateAction)}
            onclick={applyRing}
          >
            Apply Ring
          </button>
        </div>
        <div class="faint" style="font-size:10.5px">
          {ringSetAction ? `Connected to ${ringSetAction}` : locateAction ? "Board exposes Locate flash; direct color override awaits ring action." : "No LED ring controls advertised."}
        </div>
      </div>
    </div>

    <!-- System & Calibration Controls Card -->
    <div class="ctrl-card">
      <div class="hw-subhead">
        <Icon name="sliders" /><b>Board Controls</b>
        <span class="sp"></span>
        <span class="chip neu">{hardware.length} drivers</span>
      </div>
      <div class="ctrl-body" style="flex-direction:row;flex-wrap:wrap;gap:6px;align-items:center">
        {#if imuCalAction}
          <button type="button" class="btn sm" disabled={!online || !!busy} onclick={() => invoke("Zero / Calibrate IMU", imuCalAction)}>
            <Icon name="activity" />Calibrate IMU
          </button>
        {/if}
        {#if rebootAction}
          <button type="button" class="btn sm danger" disabled={!online || !!busy} onclick={() => invoke("Reboot Board", rebootAction)}>
            <Icon name="power" />Reboot Board
          </button>
        {/if}
        {#if !imuCalAction && !rebootAction}
          <span class="faint" style="font-size:11px">Board offers {actions.length} Orion actions (see Orion &amp; NT4 runner).</span>
        {/if}
      </div>
    </div>
  </div>

  <!-- Section 3: System & Environmental Telemetry (same UnifiedChart style!) -->
  {#if grouped.imuCharts.length > 0 && grouped.systemCharts.length > 0}
    <div class="hw-section">
      <div class="hw-subhead">
        <b>System &amp; Environmental Telemetry</b>
        <span class="chip neu">{grouped.systemCharts.length} live sensors</span>
      </div>
      <div class="sys-grid" style="padding:10px">
        {#each grouped.systemCharts as spec (spec.id)}
          <UnifiedChart {boardId} title={spec.title} unit={spec.unit} series={spec.series} warnHigh={spec.warnHigh} />
        {/each}
      </div>
    </div>
  {/if}

  <!-- Collapsible Compact Driver Health Summary -->
  <details class="hw-section hw-fold">
    <summary class="hw-subhead" style="cursor:pointer;list-style:none">
      <b>Hardware Driver Diagnostics</b>
      <span class="chip neu">{hardware.length} devices</span>
      <span class="sp"></span>
      <span class="faint" style="font-size:10.5px">Click to expand</span>
    </summary>
    <div class="hw-table">
      {#each hardware as dev (dev.name)}
        <div class="hw-row" data-device={dev.name}>
          <span class="dot {devTone(dev) === 'neu' ? 'off' : devTone(dev)}"></span>
          <b class="ell">{dev.shown}</b>
          <span class="faint mono ell">{dev.bus ?? dev.kind ?? "—"}</span>
          <span class="chip {devTone(dev)}">{dev.health ?? dev.state ?? "reported"}</span>
          <span class="faint ell">{dev.health_reason ?? dev.reason ?? (dev.contracts.join(", ") || "nominal")}</span>
        </div>
      {/each}
    </div>
  </details>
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
    grid-template-columns: minmax(300px, 0.92fr) minmax(0, 1.48fr);
    gap: 12px;
    align-items: start;
  }
  @media (max-width: 980px) {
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
  .hw-controls-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(250px, 1fr));
    gap: 10px;
  }
  .ctrl-card {
    border: 1px solid var(--glass-border);
    border-radius: 6px;
    background: var(--inset);
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .ctrl-body {
    padding: 9px 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .ctrl-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 11.5px;
  }
  .ring-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .ring-pick {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
  }
  .ring-pick input[type="color"] {
    width: 26px;
    height: 22px;
    padding: 0;
    border: 1px solid var(--hairline);
    border-radius: 4px;
    background: transparent;
    cursor: pointer;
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
    gap: 7px;
    padding: 7px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11.5px;
  }
  .sys-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(290px, 1fr));
    gap: 8px;
  }
  .hw-table {
    display: flex;
    flex-direction: column;
  }
  .hw-row {
    display: grid;
    grid-template-columns: 12px minmax(110px, 0.9fr) minmax(70px, 0.55fr) 92px minmax(0, 1.4fr);
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--hairline);
    font-size: 11px;
  }
  .hw-row:last-child {
    border-bottom: 0;
  }
</style>
