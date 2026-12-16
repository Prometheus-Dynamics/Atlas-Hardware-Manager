<script lang="ts">
  // Unified Hardware Screen:
  // - Full-height 3D Orientation Viewer + constant-height multi-axis UnifiedCharts (Accel/Gyro/Mag)
  // - Interactive 16-Pixel RGBW LED Ring Studio (`pixels/1`) + real USB-A/USB-C Power Switches (`power-switch/1`)
  // - Cohesive Power IC (INA238) card, structured Memory breakdown card, combined Load (1m/5m/15m) chart
  // - Strictly excludes useless static/monotonic graphs (`pixels`, `uptime_s`, config registers)
  import { untrack } from "svelte";
  import { call } from "../api/client";
  import Icon from "../ui/Icon.svelte";
  import Lazy from "../ui/Lazy.svelte";
  import Notice from "../ui/Notice.svelte";
  import type { BoardAction, BoardDevice, BoardReading, BoardRing } from "./types";
  import type { Iconed } from "./AddonIcon.svelte";
  import ImuViewer from "./ImuViewer.svelte";
  import UnifiedChart, { type ChartSeries } from "./UnifiedChart.svelte";

  const loadLedRingEditor = () => import("./LedRingEditor.svelte");

  let {
    boardId = "",
    isRaze = false,
    online = true,
    hardware = [],
    actions = null,
    ring = null,
    stale = false,
    ringHolder = null,
    showImu = true,
    showRing = true,
    showBoardControls = true,
    emptyText = "Waiting for live IMU & sensor streams from Orion…",
  }: {
    boardId?: string;
    isRaze?: boolean;
    online?: boolean;
    hardware?: BoardDevice[];
    /** The board's Orion actions; null until it has listed them. */
    actions?: BoardAction[] | null;
    ring?: BoardRing | null;
    stale?: boolean;
    /** The add-on that drives the LED ring (its claim), or none. */
    /** The running add-on that drives the LED ring (its `led-ring` claim), as the board lists it. */
    ringHolder?: (Iconed & { title?: string }) | null;
    showImu?: boolean;
    showRing?: boolean;
    showBoardControls?: boolean;
    emptyText?: string;
  } = $props();

  let busy = $state("");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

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

  // Strictly exclude camera/driver configuration registers, static/monotonic plots, AND raw kernel CPU tick counters.
  const EXCLUDED_READINGS = new Set([
    "pixels",
    "pixel_count",
    "uptime_s",
    "uptime",
    "roll",
    "pitch",
    "yaw",
    "qw",
    "qx",
    "qy",
    "qz",
    "cpu_idle_ticks",
    "cpu_system_ticks",
    "cpu_user_ticks",
    "cpu_total_ticks",
    "cpu_iowait_ticks",
    "cpu_nice_ticks",
    "cpu_irq_ticks",
    "cpu_softirq_ticks",
    "available_kib",
    "total_kib",
    "used_permille",
    "used_pct",
    "used_mb",
    "cached_mb",
    "total_mb",
    "bitrate",
    "can_bitrate",
    "rx_frames",
    "tx_frames",
    "rx_packets",
    "tx_packets",
    "rx_errors",
    "tx_errors",
    "can_rx_errors",
    "can_tx_errors",
    "bus_off",
    "can_bus_off",
    "carrier",
    "devices",
  ]);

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
    "mem_",
  ];

  function isExcludedChart(r: BoardReading): boolean {
    if (r.item === "control" || r.item === "action" || r.settable === true) return true;
    const lo = r.name.toLowerCase();
    if (EXCLUDED_READINGS.has(lo) || lo.endsWith("_ticks")) return true;
    return CONFIG_PATTERNS.some((p) => lo.includes(p));
  }

  // Detect addressable LED ring from `board.ring` or hardware contracts (`pixels/1`).
  const detectedRing = $derived.by((): BoardRing | null => {
    if (ring) return ring;
    for (const dev of hardware) {
      const tag = (dev.contracts ?? []).find((c) => c.startsWith("pixels/"));
      if (!tag) continue;
      const px = dev.readings.find((r) => r.name.toLowerCase() === "pixels" || r.name.toLowerCase() === "pixel_count");
      return {
        resource: dev.name,
        contract: tag,
        pixel_count: px?.number && px.number >= 1 ? Math.round(px.number) : null,
      };
    }
    return null;
  });

  // Detect USB-A / USB-C `power-switch/1` controls.
  type PowerControl = {
    id: string;
    label: string;
    isOn: boolean | null;
    detail: string;
    hasPowerSwitchContract: boolean;
  };

  const usbControls = $derived.by((): PowerControl[] => {
    const out: PowerControl[] = [];
    for (const dev of hardware) {
      const lo = dev.name.toLowerCase();
      const hasSwitch = (dev.contracts ?? []).some((c) => c.startsWith("power-switch/"));
      // A USB port's switch only: a camera's or another rail's switch is no port (Raze `lemnos.cam0-power`).
      if (!lo.includes("usb") || !(hasSwitch || lo.includes("power"))) continue;
      const label = portName(dev);
      const sw = dev.readings.find(
        (r) => r.text === "on" || r.text === "off" || r.name === "on" || r.name.includes("enabled") || r.name.includes("power"),
      );
      const isOn: boolean | null =
        sw?.text === "on"
          ? true
          : sw?.text === "off"
            ? false
            : sw?.number !== null && sw?.number !== undefined
              ? sw.number > 0
              : null;
      const volts = dev.readings.find((r) => (r.unit ?? "").toLowerCase() === "v")?.number;
      const amps = dev.readings.find((r) => (r.unit ?? "").toLowerCase() === "a")?.number;
      const detail =
        volts !== null && volts !== undefined
          ? `${volts.toFixed(2)} V${amps !== null && amps !== undefined ? ` · ${amps.toFixed(2)} A` : ""}`
          : dev.health ?? dev.state ?? "—";
      out.push({ id: dev.name, label, isOn, detail, hasPowerSwitchContract: hasSwitch });
    }
    return out;
  });

  async function toggleUsbPower(ctrl: PowerControl) {
    if (!boardId || !online || busy || ctrl.isOn === null) return;
    const wantOn = !ctrl.isOn;
    busy = ctrl.id;
    notice = null;
    try {
      const reply = await call<string>("board.power_switch.set", {
        id: boardId,
        resource: ctrl.id,
        on: wantOn,
      });
      notice = { tone: "ok", text: `${ctrl.label}: ${reply || (wantOn ? "turned on" : "turned off")}.` };
    } catch (e) {
      notice = { tone: "err", text: `${ctrl.label}: ${e instanceof Error ? e.message : String(e)}` };
    } finally {
      busy = "";
    }
  }

  const imuCalAction = $derived(
    (actions ?? []).find((a) => {
      const lo = a.name.toLowerCase();
      return (lo.includes("imu") || lo.includes("orientation")) && (lo.includes("cal") || lo.includes("zero") || lo.includes("reset"));
    })?.name ?? null,
  );
  const rebootAction = $derived((actions ?? []).find((a) => a.name === "system.reboot.reboot")?.name ?? null);

  // Structured Power IC card: match strictly `lemnos.power` / `power-monitor/1` / INA2xx sensor
  // (devices with real voltage/current/power rails — NEVER `cam0-power` or `usb-*-power` switches!).
  const powerIc = $derived.by(() => {
    const hasPowerRails = (d: BoardDevice) =>
      d.readings.some((r) => {
        const lo = r.name.toLowerCase();
        return lo.includes("bus_voltage") || lo === "voltage" || lo === "current" || lo === "power";
      });
    const dev =
      hardware.find((d) => (d.contracts ?? []).some((c) => c.startsWith("power-monitor/"))) ??
      hardware.find((d) => {
        const lo = d.name.toLowerCase();
        return (lo === "lemnos.power" || lo.endsWith(".power") || lo.includes("ina2")) && hasPowerRails(d);
      }) ??
      hardware.find((d) => {
        const lo = d.name.toLowerCase();
        return !lo.includes("usb") && !lo.includes("cam") && hasPowerRails(d);
      });
    if (!dev) return null;
    const find = (names: string[], unit?: string) =>
      dev.readings.find(
        (r) =>
          r.number !== null &&
          (names.some((n) => r.name.toLowerCase().includes(n)) ||
            (unit && (r.unit ?? "").toLowerCase() === unit.toLowerCase())),
      );
    const voltage = find(["bus_voltage", "voltage", "bus_v"], "v");
    const current = find(["current"], "a");
    const power = find(["power"], "w");
    const shunt = find(["shunt_voltage", "shunt"]);
    const temp = find(["die_temp", "temp", "die"]);

    const series: ChartSeries[] = [];
    if (power) {
      series.push({
        label: "Power (W)",
        scalarKey: `${dev.name}:${power.name}`,
        color: "#ef4444",
        seed: power.history.length > 0 ? power.history : power.number !== null ? [power.number] : [],
      });
    }
    if (voltage) {
      series.push({
        label: "Bus Voltage (V)",
        scalarKey: `${dev.name}:${voltage.name}`,
        color: "#38bdf8",
        seed: voltage.history.length > 0 ? voltage.history : voltage.number !== null ? [voltage.number] : [],
      });
    }
    if (current) {
      series.push({
        label: "Current (A)",
        scalarKey: `${dev.name}:${current.name}`,
        color: "#f59e0b",
        seed: current.history.length > 0 ? current.history : current.number !== null ? [current.number] : [],
      });
    }
    return {
      device: dev,
      voltage: voltage?.number ?? null,
      current: current?.number ?? null,
      power: power?.number ?? null,
      shunt: shunt?.number ?? null,
      shuntUnit: shunt?.unit ?? "",
      temp: temp?.number ?? null,
      series,
    };
  });

  // Structured Memory card (supports `mem_total_kib`/`mem_available_kib` and `total_mb`/`used_mb`)
  const memoryInfo = $derived.by(() => {
    const statsDev = hardware.find(
      (d) =>
        (d.contracts ?? []).includes("system.stats/1") ||
        d.readings.some((r) => r.name === "mem_total_kib" || r.name === "total_mb"),
    );
    if (!statsDev) return null;
    const val = (name: string) => statsDev.readings.find((r) => r.name === name)?.number ?? null;
    const fmtMem = (kib: number) =>
      kib >= 1024 * 1024 ? `${(kib / (1024 * 1024)).toFixed(2)} GiB` : `${Math.round(kib / 1024)} MiB`;

    let total = val("mem_total_kib");
    let avail = val("mem_available_kib");
    let cached = val("mem_cached_kib");
    const buffers = val("mem_buffers_kib");

    if ((!total || total <= 0 || avail === null) && val("total_mb") && val("used_mb") !== null) {
      total = (val("total_mb") ?? 0) * 1024;
      const usedMb = val("used_mb") ?? 0;
      avail = Math.max(0, total - usedMb * 1024);
      const cachedMb = val("cached_mb");
      cached = cachedMb === null ? null : cachedMb * 1024;
    }
    if (!total || total <= 0 || avail === null) return null;
    const cachedKib = cached;
    const used = Math.max(0, total - avail);
    const pctUsed = Math.min(100, Math.round((used / total) * 100));
    const pctCached =
      cachedKib === null ? 0 : Math.min(100 - pctUsed, Math.round(((cachedKib + (buffers ?? 0)) / total) * 100));
    return {
      totalStr: fmtMem(total),
      usedStr: fmtMem(used),
      cachedStr: cachedKib === null ? "—" : fmtMem(cachedKib + (buffers ?? 0)),
      availStr: fmtMem(avail),
      pctUsed,
      pctCached,
    };
  });

  const isStorageDevice = (d: BoardDevice) =>
    d.name.toLowerCase().includes("storage") ||
    d.name.toLowerCase().includes("disk") ||
    d.name.toLowerCase().includes("mmc") ||
    d.name.toLowerCase().includes("nvme") ||
    (d.contracts ?? []).some((c) => c.startsWith("storage/")) ||
    d.readings.some((r) => r.name === "used_permille" || r.name === "available_kib");

  type StorageCard = {
    id: string;
    label: string;
    mount: string | null;
    pctUsed: number;
    usedStr: string;
    availStr: string;
    totalStr: string;
    readRate: string | null;
    writeRate: string | null;
  };

  // Collect ALL storage devices / partitions under one unified Storage group.
  const storageCards = $derived.by((): StorageCard[] => {
    const out: StorageCard[] = [];
    const fmtGiB = (kib: number) =>
      kib >= 1024 * 1024 ? `${(kib / (1024 * 1024)).toFixed(1)} GiB` : `${Math.round(kib / 1024)} MiB`;
    for (const dev of hardware.filter(isStorageDevice).sort((a, b) => a.name.localeCompare(b.name))) {
      const val = (name: string) => dev.readings.find((r) => r.name === name)?.number ?? null;
      const txt = (name: string) => dev.readings.find((r) => r.name === name)?.text ?? null;
      const totalKib = val("total_kib");
      const availKib = val("available_kib");
      const usedPermille = val("used_permille");
      const usedPct = val("used_pct");
      let pctUsed: number | null = null;
      if (usedPermille !== null) {
        pctUsed = Math.max(0, Math.min(100, Math.round(usedPermille / 10)));
      } else if (totalKib && totalKib > 0 && availKib !== null) {
        pctUsed = Math.max(0, Math.min(100, Math.round(((totalKib - availKib) / totalKib) * 100)));
      } else if (usedPct !== null) {
        pctUsed = Math.max(0, Math.min(100, Math.round(usedPct)));
      }
      if (pctUsed === null) continue;
      const usedKib = totalKib !== null && availKib !== null ? Math.max(0, totalKib - availKib) : null;
      const rawLabel = dev.shown.replace(/^lemnos\./, "") || dev.name;
      const mount = txt("mount") ?? txt("path") ?? null;
      // A rate says its own unit: KiB/s by its name, else the unit the board gives.
      const rate = (name: string): string | null => {
        const r = dev.readings.find((x) => x.name === name);
        if (!r || r.number === null) return null;
        if (name.endsWith("_kib_s")) return `${r.number.toFixed(1)} KiB/s`;
        return `${r.number.toFixed(1)}${r.unit ? ` ${r.unit}` : ""}`;
      };
      out.push({
        id: dev.name,
        label: rawLabel,
        mount,
        pctUsed,
        usedStr: usedKib !== null ? fmtGiB(usedKib) : `${pctUsed}%`,
        availStr: availKib !== null ? fmtGiB(availKib) : "—",
        totalStr: totalKib !== null ? fmtGiB(totalKib) : "—",
        readRate: rate("read_kib_s") ?? rate("read_kbps"),
        writeRate: rate("write_kib_s") ?? rate("write_kbps"),
      });
    }
    return out;
  });

  // Compact System Uptime readout (instead of an ugly rising uptime_s chart)
  const uptimeDisplay = $derived.by(() => {
    for (const dev of hardware) {
      const up = dev.readings.find((r) => r.name === "uptime_s" || r.name === "uptime");
      if (up?.number !== null && up?.number !== undefined) {
        const s = Math.max(0, Math.floor(up.number));
        const d = Math.floor(s / 86400);
        const h = Math.floor((s % 86400) / 3600);
        const m = Math.floor((s % 3600) / 60);
        return d > 0 ? `${d}d ${h}h ${m}m` : h > 0 ? `${h}h ${m}m` : `${m}m ${s % 60}s`;
      }
    }
    return null;
  });

  type ChartGroup = {
    id: string;
    title: string;
    unit: string;
    series: ChartSeries[];
    warnHigh?: number | null;
    minFloor?: number | null;
    minSpan?: number | null;
  };

  type CanBusBadge = {
    id: string;
    label: string;
    state: string;
    tone: "ok" | "warn" | "err" | "neu";
    bitrate: string;
    /** Errors the board reported (rx, tx, bus-off); null when it reported none. */
    errors: number | null;
  };

  const isCanDevice = (d: BoardDevice) =>
    (d.kind ?? "").toLowerCase() === "can" ||
    (d.contracts ?? []).some((c) => c.startsWith("can/")) ||
    /(?:^|\.)can[-_]?s?\d+$/i.test(d.name);

  const isThermalDevice = (d: BoardDevice) =>
    (d.kind ?? "").toLowerCase() === "thermal" ||
    (d.contracts ?? []).some((c) => c.startsWith("thermal/")) ||
    d.name.toLowerCase().includes("thermal") ||
    d.name.toLowerCase().includes("temp");

  const canBusSummary = $derived.by((): { badges: CanBusBadge[]; combinedChart: ChartGroup | null } => {
    const canDevs = hardware.filter(isCanDevice).sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }));
    if (canDevs.length === 0) return { badges: [], combinedChart: null };
    const CAN_COLORS = ["#38bdf8", "#10b981", "#f59e0b", "#c084fc", "#ef4444", "#fb923c"];
    const badges: CanBusBadge[] = [];
    const series: ChartSeries[] = [];

    canDevs.forEach((dev, idx) => {
      const findR = (names: string[]) => dev.readings.find((r) => names.includes(r.name.toLowerCase()));
      const iface =
        findR(["interface"])?.text ??
        dev.name.replace(/^lemnos\./i, "").replaceAll("-", "_");
      const carrierNum = findR(["carrier"])?.number;
      const operNum = findR(["operstate"])?.number;
      const rawState = findR(["can_state", "bus_state", "state"])?.text ?? (carrierNum === 1 ? "up" : dev.state);
      const stateLo = (rawState ?? "").toLowerCase();
      const rxErr = findR(["can_rx_errors", "rx_errors"])?.number ?? null;
      const txErr = findR(["can_tx_errors", "tx_errors"])?.number ?? null;
      const busOff = findR(["can_bus_off", "bus_off"])?.number ?? null;
      const busLoad = findR(["bus_load"])?.number ?? null;
      const rxFrames = findR(["rx_frames", "rx_packets"])?.number ?? null;
      const txFrames = findR(["tx_frames", "tx_packets"])?.number ?? null;
      const reported = [rxErr, txErr, busOff].filter((n): n is number => n !== null);
      const errors = reported.length > 0 ? Math.round(reported.reduce((a, b) => a + b, 0)) : null;
      const isUnconnected =
        carrierNum === 0 ||
        operNum === 2 ||
        operNum === 6 ||
        stateLo === "down" ||
        stateLo === "stopped" ||
        stateLo.includes("not present") ||
        (stateLo === "degraded" && busOff === 0 && busLoad === 0);
      const isIdle =
        !isUnconnected &&
        busOff === 0 &&
        busLoad !== null &&
        busLoad <= 0.01 &&
        rxFrames === 0 &&
        txFrames === 0 &&
        (stateLo.includes("passive") || stateLo.includes("active") || stateLo === "up" || stateLo === "running" || stateLo === "unknown");

      const displayState =
        stateLo.includes("bus-off") || (busOff ?? 0) > 0
          ? "Bus-off"
          : isUnconnected
            ? "Unconnected"
            : isIdle
              ? "Idle / No traffic"
              : stateLo.includes("warn") || stateLo.includes("passive")
                ? (rawState ?? "—")
                : stateLo.includes("active") || stateLo === "up" || stateLo === "running"
                  ? "Active"
                  : (rawState ?? "—");
      const tone: "ok" | "warn" | "err" | "neu" =
        stateLo.includes("bus-off") || (busOff ?? 0) > 0
          ? "err"
          : isUnconnected || isIdle
            ? "neu"
            : stateLo.includes("warn") || stateLo.includes("passive") || (errors ?? 0) > 0
              ? "warn"
              : stateLo.includes("active") || stateLo === "up" || stateLo === "running"
                ? "ok"
                : "neu";
      const br = findR(["can_bitrate", "bitrate"])?.number;
      const bitrate =
        br && br >= 1_000_000
          ? `${(br / 1_000_000).toFixed(br % 1_000_000 === 0 ? 0 : 1)} Mbps`
          : br && br >= 1_000
            ? `${Math.round(br / 1_000)} kbps`
            : "—";
      badges.push({
        id: dev.name,
        label: iface,
        state: displayState,
        tone,
        bitrate,
        errors,
      });

      const loadR = findR(["bus_load"]);
      if (loadR && (loadR.number !== null || loadR.history.length > 0)) {
        series.push({
          label: iface,
          scalarKey: `${dev.name}:${loadR.name}`,
          color: CAN_COLORS[idx % CAN_COLORS.length]!,
          seed: loadR.history.length > 0 ? loadR.history : loadR.number !== null ? [loadR.number] : [],
        });
      }
    });

    return {
      badges,
      combinedChart:
        series.length > 0
          ? {
              id: "can-buses-combined",
              title: `CAN Bus Load (${series.length} ${series.length === 1 ? "bus" : "buses"})`,
              unit: "%",
              series,
              minFloor: 0,
              minSpan: 10,
            }
          : null,
    };
  });

  // ---- Interfaces and ports: one card each (C4) -------------------------------------------------------------------
  // A network interface is a `system.netdev/1` device (Lemnos linux-netdev: `lemnos.net-<iface>`; a CAN controller is
  // one too, and stays with the CAN buses); a USB port is a `power-switch/1` device named for USB (a Raze's
  // `lemnos.usb-a-power`); the board's USB as a whole is `system.usb/1`; a USB gadget function is `usb.function/1`.
  // Lemnos's netdev and USB contracts only read: the one control a port has is its power switch.
  const hasContract = (d: BoardDevice, prefix: string) => (d.contracts ?? []).some((c) => c.startsWith(prefix));
  const readingOf = (d: BoardDevice, name: string) => d.readings.find((r) => r.name === name);
  const numberOf = (d: BoardDevice, name: string) => readingOf(d, name)?.number ?? null;
  const onOf = (d: BoardDevice, name: string): boolean | null => {
    const r = readingOf(d, name);
    if (r?.text === "on") return true;
    if (r?.text === "off") return false;
    return r?.number !== null && r?.number !== undefined ? r.number > 0 : null;
  };
  const isNetdev = (d: BoardDevice) => hasContract(d, "system.netdev/") && onOf(d, "is_can") !== true && !isCanDevice(d);
  const isUsbPort = (d: BoardDevice) => hasContract(d, "power-switch/") && d.name.toLowerCase().includes("usb");
  const isPortDevice = (d: BoardDevice) =>
    isNetdev(d) || isUsbPort(d) || hasContract(d, "system.usb/") || hasContract(d, "usb.function/");

  /** A port's name for people: `lemnos.usb-a-power` is "USB-A port". */
  function portName(d: BoardDevice): string {
    const id = d.name.replace(/^lemnos\./, "").replace(/[-_]power$/, "");
    const usb = id.match(/^usb[-_]?(.*)$/i);
    if (usb) return usb[1] ? `USB-${usb[1].toUpperCase()} port` : "USB port";
    return d.shown.replace(/^lemnos\./, "");
  }
  /** An interface's name: `lemnos.net-eth0` is eth0. */
  const ifaceName = (d: BoardDevice) => d.name.replace(/^lemnos\./, "").replace(/^net-/, "");

  // Linux `operstate` codes (Lemnos contracts/system-netdev `OPERSTATE_*`).
  const OPERSTATE = ["unknown", "up", "down", "lower layer down", "dormant", "testing", "not present"];

  /** Bytes per second per counter (`<device>:<reading>`), plus KiB/s history for bandwidth charts. */
  let rates = $state<Record<string, number>>({});
  let rateHistory = $state<Record<string, number[]>>({});
  // `t` is when the counter last moved: the same snapshot again adds no count and no zero rate.
  const lastSeen = new Map<string, { t: number; v: number }>();
  const RATE_STALE_MS = 10_000;
  $effect(() => {
    const now = performance.now();
    const next: Record<string, number> = {};
    const prevHist = untrack(() => rateHistory);
    let nextHist: Record<string, number[]> | null = null;
    let moved = false;
    for (const dev of hardware) {
      if (!isNetdev(dev)) continue;
      for (const name of ["rx_bytes", "tx_bytes"]) {
        const v = numberOf(dev, name);
        if (v === null) continue;
        const key = `${dev.name}:${name}`;
        const seen = lastSeen.get(key);
        if (!seen) {
          lastSeen.set(key, { t: now, v });
          continue;
        }
        if (v === seen.v) continue;
        if (v > seen.v) {
          const bps = ((v - seen.v) * 1000) / (now - seen.t);
          next[key] = bps;
          if (!nextHist) nextHist = { ...prevHist };
          const arr = prevHist[key] ? [...prevHist[key]] : [];
          arr.push(Number((bps / 1024).toFixed(2)));
          if (arr.length > 120) arr.shift();
          nextHist[key] = arr;
        }
        lastSeen.set(key, { t: now, v });
        moved = true;
      }
    }
    // A counter that has not moved for a while has no rate now.
    const before = untrack(() => rates);
    const kept: Record<string, number> = {};
    for (const [key, bps] of Object.entries(before)) {
      const seen = lastSeen.get(key);
      if (!(key in next) && seen && now - seen.t <= RATE_STALE_MS) kept[key] = bps;
    }
    const nextRates = { ...kept, ...next };
    if (moved || Object.keys(nextRates).length !== Object.keys(before).length) rates = nextRates;
    if (nextHist) rateHistory = nextHist;
  });

  const netBandwidthChart = $derived.by((): ChartGroup | null => {
    const NET_RX_COLORS = ["#10b981", "#38bdf8", "#a855f7"];
    const NET_TX_COLORS = ["#f59e0b", "#fb7185", "#c084fc"];
    const series: ChartSeries[] = [];
    netCards.forEach((n, idx) => {
      const rxHist = rateHistory[`${n.id}:rx_bytes`] ?? [];
      const txHist = rateHistory[`${n.id}:tx_bytes`] ?? [];
      if (rxHist.length > 0 || n.rx.rate !== undefined) {
        series.push({
          label: `${n.name} RX`,
          scalarKey: `__net_rx_${n.name}`,
          color: NET_RX_COLORS[idx % NET_RX_COLORS.length]!,
          seed: rxHist.length > 0 ? rxHist : [Number(((n.rx.rate ?? 0) / 1024).toFixed(2))],
        });
      }
      if (txHist.length > 0 || n.tx.rate !== undefined) {
        series.push({
          label: `${n.name} TX`,
          scalarKey: `__net_tx_${n.name}`,
          color: NET_TX_COLORS[idx % NET_TX_COLORS.length]!,
          seed: txHist.length > 0 ? txHist : [Number(((n.tx.rate ?? 0) / 1024).toFixed(2))],
        });
      }
    });
    if (series.length === 0) return null;
    return {
      id: "network-bandwidth",
      title: "Network Bandwidth (RX / TX)",
      unit: "KiB/s",
      series,
      minFloor: 0,
      minSpan: 10,
    };
  });

  const fmtBytes = (n: number) =>
    n >= 1024 ** 3 ? `${(n / 1024 ** 3).toFixed(2)} GiB` : n >= 1024 ** 2 ? `${(n / 1024 ** 2).toFixed(1)} MiB` : n >= 1024 ? `${(n / 1024).toFixed(1)} KiB` : `${Math.round(n)} B`;
  const fmtRate = (n: number | undefined) => (n === undefined ? "–" : `${fmtBytes(n)}/s`);
  const fmtCount = (n: number | null) =>
    n === null ? "–" : n >= 1e6 ? `${(n / 1e6).toFixed(2)} M` : n >= 1e4 ? `${(n / 1e3).toFixed(1)} k` : String(Math.round(n));

  type NetCard = {
    id: string;
    name: string;
    state: string;
    up: boolean;
    carrier: boolean | null;
    speed: number | null;
    mtu: number | null;
    rx: { rate?: number; bytes: number | null; packets: number | null; errors: number | null; dropped: number | null };
    tx: { rate?: number; bytes: number | null; packets: number | null; errors: number | null; dropped: number | null };
  };
  const netCards = $derived.by((): NetCard[] =>
    hardware
      .filter(isNetdev)
      .sort((a, b) => ifaceName(a).localeCompare(ifaceName(b), undefined, { numeric: true }))
      .map((d) => {
        const op = numberOf(d, "operstate");
        const side = (dir: "rx" | "tx") => ({
          rate: rates[`${d.name}:${dir}_bytes`],
          bytes: numberOf(d, `${dir}_bytes`),
          packets: numberOf(d, `${dir}_packets`),
          errors: numberOf(d, `${dir}_errors`),
          dropped: numberOf(d, `${dir}_dropped`),
        });
        return {
          id: d.name,
          name: ifaceName(d),
          state: op !== null ? (OPERSTATE[op] ?? `state ${op}`) : (d.state ?? "unknown"),
          up: op === 1,
          carrier: onOf(d, "carrier"),
          speed: numberOf(d, "speed_mbps"),
          mtu: numberOf(d, "mtu"),
          rx: side("rx"),
          tx: side("tx"),
        };
      }),
  );

  const usbSummary = $derived.by(() => {
    const d = hardware.find((x) => hasContract(x, "system.usb/"));
    if (!d) return null;
    return {
      id: d.name,
      devices: numberOf(d, "device_count"),
      configured: numberOf(d, "configured_count"),
      superSpeed: numberOf(d, "super_speed_count"),
      highSpeed: numberOf(d, "high_speed_count"),
      fullLow: numberOf(d, "full_or_low_speed_count"),
      maxPowerMa: numberOf(d, "max_power_ma"),
      hubs: numberOf(d, "root_hub_count"),
    };
  });
  const gadgets = $derived(
    hardware
      .filter((d) => hasContract(d, "usb.function/"))
      .map((d) => ({ id: d.name, ifname: readingOf(d, "ifname")?.text ?? null, state: d.state ?? "unknown", health: d.health })),
  );
  const portCount = $derived(netCards.length + usbControls.length + gadgets.length + (usbSummary ? 1 : 0));

  const grouped = $derived.by(() => {
    const consumed = new Set<string>();
    const imuCharts: ChartGroup[] = [];
    const axisColors = ["#ef4444", "#10b981", "#38bdf8"];

    // Mark Power IC and CAN bus readings as consumed so they stay in their unified cards.
    if (powerIc) {
      for (const r of powerIc.device.readings) {
        consumed.add(`${powerIc.device.name}:${r.name}`);
      }
    }
    for (const dev of hardware) {
      if (isCanDevice(dev) || isPortDevice(dev)) {
        for (const r of dev.readings) consumed.add(`${dev.name}:${r.name}`);
      }
    }

    const collectTriad = (
      id: string,
      title: string,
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
            unit: r.unit ?? "",
          });
          consumed.add(key);
        }
      }
      if (found.size > 0) {
        const order: ("X" | "Y" | "Z")[] = ["X", "Y", "Z"];
        const series: ChartSeries[] = [];
        let unit = "";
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

    collectTriad("accel", "Accelerometer", (n) => {
      if (n === "acceleration.x" || n === "accel_x" || n === "accel.x" || n === "ax") return "X";
      if (n === "acceleration.y" || n === "accel_y" || n === "accel.y" || n === "ay") return "Y";
      if (n === "acceleration.z" || n === "accel_z" || n === "accel.z" || n === "az") return "Z";
      return null;
    });
    collectTriad("gyro", "Gyroscope", (n) => {
      if (n === "angular_rate.x" || n === "gyro_x" || n === "gyro.x" || n === "gx") return "X";
      if (n === "angular_rate.y" || n === "gyro_y" || n === "gyro.y" || n === "gy") return "Y";
      if (n === "angular_rate.z" || n === "gyro_z" || n === "gyro.z" || n === "gz") return "Z";
      return null;
    });
    collectTriad("mag", "Magnetometer", (n) => {
      if (n === "magnetic_field.x" || n === "mag_x" || n === "mag.x" || n === "mx") return "X";
      if (n === "magnetic_field.y" || n === "mag_y" || n === "mag.y" || n === "my") return "Y";
      if (n === "magnetic_field.z" || n === "mag_z" || n === "mag.z" || n === "mz") return "Z";
      return null;
    });

    const computeCharts: ChartGroup[] = [];
    const thermalCharts: ChartGroup[] = [];
    const storageCharts: ChartGroup[] = [];

    // Combine System Load (1m / 5m / 15m) into ONE unified multi-series chart.
    const loadSeries: ChartSeries[] = [];
    const loadDefs: [string, string, string][] = [
      ["load_1m", "1m", "#ef4444"],
      ["load_5m", "5m", "#f59e0b"],
      ["load_15m", "15m", "#38bdf8"],
    ];
    for (const dev of hardware) {
      for (const [name, label, color] of loadDefs) {
        const r = dev.readings.find((x) => x.name === name);
        if (r && (r.number !== null || r.history.length > 0)) {
          const key = `${dev.name}:${r.name}`;
          consumed.add(key);
          loadSeries.push({
            label,
            scalarKey: key,
            color,
            seed: r.history.length > 0 ? r.history : r.number !== null ? [r.number] : [],
          });
        }
      }
    }
    if (loadSeries.length > 0) {
      computeCharts.push({
        id: "system-load",
        title: "System Load Average",
        unit: "",
        series: loadSeries,
        minFloor: 0,
        minSpan: 0.5,
      });
    }

    const PALETTE = ["#ef4444", "#10b981", "#f59e0b", "#38bdf8", "#c084fc", "#fb923c"];
    let colorIdx = 0;
    for (const dev of hardware) {
      const devLabel = dev.shown.replace(/^lemnos\./, "");
      const devIsThermal = isThermalDevice(dev);
      const devIsStorage = isStorageDevice(dev);
      for (const r of dev.readings) {
        if (r.number === null && r.history.length === 0) continue;
        const key = `${dev.name}:${r.name}`;
        if (consumed.has(key) || isExcludedChart(r)) continue;
        const color = PALETTE[colorIdx++ % PALETTE.length]!;
        const rawSeed = r.history.length > 0 ? r.history : r.number !== null ? [r.number] : [];
        const chart: ChartGroup = {
          id: key,
          title: `${devLabel} · ${r.name.replaceAll("_", " ").replaceAll(".", " ")}`,
          unit: r.unit ?? "",
          warnHigh: r.warn_high,
          series: [
            {
              label: r.name.replaceAll("_", " "),
              scalarKey: key,
              color,
              seed: rawSeed,
            },
          ],
        };
        if (devIsStorage || r.name.toLowerCase().includes("storage") || r.name.toLowerCase().includes("disk_")) {
          storageCharts.push(chart);
        } else if (devIsThermal || r.name.toLowerCase().includes("temp") || (r.unit ?? "").includes("°C")) {
          thermalCharts.push(chart);
        } else {
          computeCharts.push(chart);
        }
      }
    }

    const systemCharts = [...computeCharts, ...thermalCharts];
    return { imuCharts, computeCharts, thermalCharts, storageCharts, systemCharts };
  });

  const devHealthLabel = (dev: BoardDevice) => dev.health ?? dev.state ?? "—";

  // A device's tone is its reported health; no health reported is neutral, not green.
  const devTone = (dev: BoardDevice): "ok" | "warn" | "err" | "neu" => {
    const h = (dev.health ?? "").toLowerCase();
    if (h === "ok" || h === "healthy") return "ok";
    if (h === "degraded" || h === "warn" || dev.state === "retrying") return "warn";
    if (h) return "err";
    return "neu";
  };
</script>

<div class="hw-scroll" class:stale data-panel-hardware>
  {#if notice}
    <Notice tone={notice.tone} text={notice.text} ondismiss={() => (notice = null)} />
  {/if}

  <!-- Section 1: Stretched 3D IMU Orientation + Constant-Height Multi-Axis Charts -->
  {#if showImu}
    <div class="hw-imu-grid">
      <ImuViewer
        {boardId}
        {isRaze}
        {hardware}
        {stale}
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
              <UnifiedChart
                {boardId}
                title={spec.title}
                unit={spec.unit}
                series={spec.series}
                warnHigh={spec.warnHigh}
                minFloor={spec.minFloor ?? null}
                minSpan={spec.minSpan ?? null}
              />
            {/each}
          </div>
        {:else}
          <div class="empty-box" style="margin:0">
            <div>{emptyText}</div>
          </div>
        {/if}
      </div>
    </div>
  {/if}

  <!-- Section 2: Interactive LED Ring Studio + USB Power & System Controls -->
  {#if showRing && detectedRing}
    <Lazy
      load={loadLedRingEditor}
      {boardId}
      resource={detectedRing?.resource ?? "lemnos.ring"}
      pixelCount={detectedRing?.pixel_count ?? null}
      livePixels={detectedRing?.pixels ?? null}
      liveBrightness={detectedRing?.brightness ?? null}
      liveLayer={detectedRing?.layer ?? null}
      livePattern={detectedRing?.pattern ?? detectedRing?.look ?? null}
      liveLocating={detectedRing?.locating ?? false}
      stateSource={detectedRing?.state_source ?? "not_reported"}
      {online}
      {ringHolder}
      compact={true}
      onNotice={(tone: "ok" | "err" | "info", text: string) => (notice = { tone, text })}
    />
  {/if}

  <!-- Accordion 1: CPU, Power & Thermal (Memory, Controls, Power IC, CPU & Thermal Charts unified) -->
  {#if memoryInfo || powerIc || showBoardControls || ((!showImu || grouped.imuCharts.length > 0) && (grouped.computeCharts.length > 0 || grouped.thermalCharts.length > 0))}
    <details class="hw-section hw-fold" open data-hw-group="system">
      <summary class="hw-subhead hw-acc-sum">
        <Icon name="chip" /><b>CPU, Power &amp; Thermal</b>
        {#if uptimeDisplay}<span class="chip neu mono">Up {uptimeDisplay}</span>{/if}
        {#if powerIc?.power !== null && powerIc?.power !== undefined}
          <span class="chip neu mono">{powerIc.power.toFixed(2)} W</span>
        {/if}
        {#if grouped.computeCharts.length + grouped.thermalCharts.length > 0}
          <span class="chip neu">{grouped.computeCharts.length + grouped.thermalCharts.length} {grouped.computeCharts.length + grouped.thermalCharts.length === 1 ? "chart" : "charts"}</span>
        {/if}
        <span class="sp"></span>
        <span class="faint hw-chevron">▾</span>
      </summary>
      <div class="hw-acc-body" data-hw-charts={!showImu ? "" : undefined}>
        {#if memoryInfo || showBoardControls}
          <div class="hw-cards-grid" data-hw-controls>
            <!-- Structured Memory Card -->
            {#if memoryInfo}
              <div class="ctrl-card" data-memory-card>
                <div class="hw-subhead">
                  <Icon name="chip" /><b>System Memory</b>
                  <span class="sp"></span>
                  <span class="chip {memoryInfo.pctUsed >= 85 ? 'warn' : 'ok'} mono">{memoryInfo.pctUsed}% used</span>
                </div>
                <div class="ctrl-body">
                  <div class="mem-bar" aria-label="Memory utilization bar">
                    <span class="mem-used" style="width:{memoryInfo.pctUsed}%"></span>
                    <span class="mem-cached" style="width:{memoryInfo.pctCached}%"></span>
                  </div>
                  <div class="mem-grid mono">
                    <div><span class="faint">Used</span><b>{memoryInfo.usedStr}</b></div>
                    <div><span class="faint">Cached</span><span>{memoryInfo.cachedStr}</span></div>
                    <div><span class="faint">Available</span><span>{memoryInfo.availStr}</span></div>
                    <div><span class="faint">Total</span><span>{memoryInfo.totalStr}</span></div>
                  </div>
                </div>
              </div>
            {/if}

            <!-- System Summary & Quick Actions Card -->
            {#if showBoardControls}
              <div class="ctrl-card">
                <div class="hw-subhead">
                  <Icon name="sliders" /><b>Board Controls</b>
                  <span class="sp"></span>
                  <span class="chip neu mono">{hardware.length > 0 ? `${hardware.length} drivers` : "—"}</span>
                </div>
                <div class="ctrl-body" style="gap:8px">
                  <div class="faint mono" style="font-size:10.5px">
                    {actions ? `${actions.length} Orion ${actions.length === 1 ? "action" : "actions"}` : "— Orion actions"} · {hardware.length > 0 ? usbControls.length : "—"} USB {usbControls.length === 1 ? "rail" : "rails"}{detectedRing ? ` · ${detectedRing.pixel_count ?? "—"} LED ring` : ""}
                  </div>
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center">
                    {#if detectedRing}
                      <button
                        type="button"
                        class="btn sm"
                        disabled={!online || !!busy}
                        onclick={async () => {
                          busy = "locate";
                          try {
                            const msg = await call<string>("board.locate", { id: boardId });
                            notice = { tone: "ok", text: msg || "Locate flash sent." };
                          } catch (e) {
                            notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
                          } finally {
                            busy = "";
                          }
                        }}
                      >
                        <Icon name="locate" />Locate
                      </button>
                    {/if}
                    {#if imuCalAction}
                      <button type="button" class="btn sm" disabled={!online || !!busy} onclick={() => invoke("Zero / Calibrate IMU", imuCalAction)}>
                        <Icon name="activity" />Calibrate IMU
                      </button>
                    {/if}
                    <button
                      type="button"
                      class="btn sm"
                      disabled={!!busy}
                      onclick={async () => {
                        busy = "diag";
                        try {
                          const res = await call<{ path: string; bytes: number }>("support.export_diagnostics", { id: boardId });
                          notice = { tone: "ok", text: `Diagnostics bundle saved to ${res.path}` };
                        } catch (e) {
                          notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
                        } finally {
                          busy = "";
                        }
                      }}
                    >
                      <Icon name="bundle" />Export Diagnostics
                    </button>
                    {#if rebootAction}
                      <button type="button" class="btn sm danger" disabled={!online || !!busy} onclick={() => invoke("Reboot Board", rebootAction)}>
                        <Icon name="power" />Reboot Board
                      </button>
                    {/if}
                  </div>
                </div>
              </div>
            {/if}
          </div>
        {/if}

        {#if powerIc}
          <div class="ctrl-card" data-power-ic>
            <div class="hw-subhead">
              <Icon name="bolt" /><b>Power IC Telemetry</b>
              <span class="chip neu mono">{powerIc.device.shown.replace(/^lemnos\./, "")}</span>
              <span class="sp"></span>
              <div class="pwr-kpis mono">
                {#if powerIc.voltage !== null}<span><small class="faint">Bus</small> <b>{powerIc.voltage.toFixed(2)} V</b></span>{/if}
                {#if powerIc.current !== null}<span><small class="faint">Current</small> <b>{powerIc.current.toFixed(2)} A</b></span>{/if}
                {#if powerIc.power !== null}<span><small class="faint">Power</small> <b>{powerIc.power.toFixed(2)} W</b></span>{/if}
                {#if powerIc.shunt !== null}<span><small class="faint">Shunt</small> <b>{powerIc.shunt.toFixed(2)}{powerIc.shuntUnit ? ` ${powerIc.shuntUnit}` : ""}</b></span>{/if}
                {#if powerIc.temp !== null}<span><small class="faint">Die</small> <b>{powerIc.temp.toFixed(1)} °C</b></span>{/if}
              </div>
            </div>
            {#if powerIc.series.length > 0}
              <div style="padding:10px">
                <UnifiedChart {boardId} title="Power Rail (W / V / A)" series={powerIc.series} height={114} />
              </div>
            {/if}
          </div>
        {/if}

        {#if (!showImu || grouped.imuCharts.length > 0) && (grouped.computeCharts.length > 0 || grouped.thermalCharts.length > 0)}
          <div class="sys-grid">
            {#each [...grouped.computeCharts, ...grouped.thermalCharts] as spec (spec.id)}
              <UnifiedChart
                {boardId}
                title={spec.title}
                unit={spec.unit}
                series={spec.series}
                warnHigh={spec.warnHigh}
                minFloor={spec.minFloor ?? null}
                minSpan={spec.minSpan ?? null}
              />
            {/each}
          </div>
        {/if}
      </div>
    </details>
  {/if}

  <!-- Accordion 2: Storage (All partitions, mounts & disk I/O grouped cleanly together) -->
  {#if storageCards.length > 0 || grouped.storageCharts.length > 0}
    <details class="hw-section hw-fold" open data-hw-group="storage">
      <summary class="hw-subhead hw-acc-sum">
        <Icon name="drive" /><b>Storage</b>
        <span class="chip neu mono">{storageCards.length} {storageCards.length === 1 ? "volume" : "volumes"}</span>
        <span class="sp"></span>
        <span class="faint hw-chevron">▾</span>
      </summary>
      <div class="hw-acc-body">
        {#if storageCards.length > 0}
          <div class="hw-cards-grid">
            {#each storageCards as st (st.id)}
              <div class="ctrl-card" data-storage-card={st.id}>
                <div class="hw-subhead">
                  <Icon name="drive" /><b>{st.label}</b>
                  <span class="chip neu mono">{st.mount ?? "—"}</span>
                  <span class="sp"></span>
                  <span class="chip {st.pctUsed >= 88 ? 'warn' : 'ok'} mono">{st.pctUsed}% used</span>
                </div>
                <div class="ctrl-body">
                  <div class="mem-bar" aria-label="Storage utilization bar">
                    <span class="mem-used" style="width:{st.pctUsed}%"></span>
                  </div>
                  <div class="mem-grid mono">
                    <div><span class="faint">Used</span><b>{st.usedStr}</b></div>
                    <div><span class="faint">Available</span><span>{st.availStr}</span></div>
                    <div><span class="faint">Total</span><span>{st.totalStr}</span></div>
                    <div><span class="faint">Mount</span><span>{st.mount ?? "—"}</span></div>
                    {#if st.readRate || st.writeRate}
                      <div><span class="faint">Read</span><span>{st.readRate ?? "—"}</span></div>
                      <div><span class="faint">Write</span><span>{st.writeRate ?? "—"}</span></div>
                    {/if}
                  </div>
                </div>
              </div>
            {/each}
          </div>
        {/if}
        {#if grouped.storageCharts.length > 0}
          <div class="sys-grid">
            {#each grouped.storageCharts as spec (spec.id)}
              <UnifiedChart
                {boardId}
                title={spec.title}
                unit={spec.unit}
                series={spec.series}
                warnHigh={spec.warnHigh}
                minFloor={spec.minFloor ?? null}
                minSpan={spec.minSpan ?? null}
              />
            {/each}
          </div>
        {/if}
      </div>
    </details>
  {/if}

  <!-- Accordion 3: Combined CAN Buses (All detected CAN buses unified in ONE multi-series card) -->
  {#if canBusSummary.badges.length > 0}
    <details class="hw-section hw-fold" open data-hw-group="can-buses">
      <summary class="hw-subhead hw-acc-sum">
        <Icon name="activity" /><b>CAN Buses</b>
        <span class="chip neu mono">{canBusSummary.badges.length} {canBusSummary.badges.length === 1 ? "bus" : "buses"}</span>
        <span class="sp"></span>
        <span class="faint hw-chevron">▾</span>
      </summary>
      <div class="hw-acc-body">
        <div class="can-badge-strip">
          {#each canBusSummary.badges as bus (bus.id)}
            <div class="can-mini-pill">
              <span class="dot {bus.tone === 'neu' ? 'off' : bus.tone}"></span>
              <b class="mono">{bus.label}</b>
              <span class="faint mono">{bus.bitrate}</span>
              <span class="chip {bus.tone}">{bus.state}</span>
              {#if bus.errors !== null && bus.errors > 0}
                <span class="chip warn mono">{bus.errors} err</span>
              {/if}
            </div>
          {/each}
        </div>
        {#if canBusSummary.combinedChart}
          <UnifiedChart
            {boardId}
            title={canBusSummary.combinedChart.title}
            unit={canBusSummary.combinedChart.unit}
            series={canBusSummary.combinedChart.series}
            minFloor={canBusSummary.combinedChart.minFloor ?? null}
            minSpan={canBusSummary.combinedChart.minSpan ?? null}
            height={128}
          />
        {/if}
      </div>
    </details>
  {/if}

  <!-- Accordion 4: one card per network interface and USB port (C4), as the CAN buses and the IMU group theirs -->
  {#if portCount > 0}
    <details class="hw-section hw-fold" open data-hw-group="net-usb">
      <summary class="hw-subhead hw-acc-sum">
        <Icon name="plug" /><b>Interfaces &amp; Ports</b>
        <span class="chip neu">{portCount} {portCount === 1 ? "card" : "cards"}</span>
        <span class="sp"></span>
        <span class="faint hw-chevron">▾</span>
      </summary>
      <div class="hw-acc-body">
        <div class="port-grid">
          {#each netCards as n (n.id)}
            <div class="ctrl-card port-card" data-port={n.name} data-port-kind="netdev">
              <div class="hw-subhead">
                <Icon name="plug" /><b class="mono">{n.name}</b>
                <span class="sp"></span>
                <span class="chip {n.up ? 'ok' : 'neu'}" data-port-link>{n.state}{n.carrier === false && n.up ? " · no carrier" : ""}</span>
              </div>
              <div class="ctrl-body port-body mono">
                <div class="port-rates">
                  <div><span class="faint">RX</span><b data-port-rx>{fmtRate(n.rx.rate)}</b></div>
                  <div><span class="faint">TX</span><b data-port-tx>{fmtRate(n.tx.rate)}</b></div>
                </div>
                <div class="port-facts">
                  <span class="faint">Received</span><span>{n.rx.bytes !== null ? fmtBytes(n.rx.bytes) : "–"} · {fmtCount(n.rx.packets)} pkts</span>
                  <span class="faint">Sent</span><span>{n.tx.bytes !== null ? fmtBytes(n.tx.bytes) : "–"} · {fmtCount(n.tx.packets)} pkts</span>
                  <span class="faint">Errors</span><span class:warn-text={(n.rx.errors ?? 0) + (n.tx.errors ?? 0) > 0} data-port-errors>{n.rx.errors ?? "—"} in · {n.tx.errors ?? "—"} out</span>
                  <span class="faint">Dropped</span><span class:warn-text={(n.rx.dropped ?? 0) + (n.tx.dropped ?? 0) > 0}>{n.rx.dropped ?? "—"} in · {n.tx.dropped ?? "—"} out</span>
                  <span class="faint">Link</span><span>{n.speed ? `${n.speed} Mb/s` : "speed not given"}{n.mtu ? ` · MTU ${n.mtu}` : ""}</span>
                </div>
              </div>
            </div>
          {/each}

          {#each usbControls as ctrl (ctrl.id)}
            <div class="ctrl-card port-card" data-port={ctrl.label} data-port-kind="usb" data-usb-power={ctrl.id}>
              <div class="hw-subhead">
                <Icon name="plug" /><b>{ctrl.label}</b>
                <span class="sp"></span>
                <span class="chip {ctrl.isOn ? 'ok' : 'neu'}" data-port-power>{ctrl.isOn ? "power on" : ctrl.isOn === false ? "power off" : "power not read"}</span>
              </div>
              <div class="ctrl-body port-body">
                <div class="ctrl-row">
                  <div>
                    <b>Power</b>
                    <div class="faint mono" style="font-size:10.5px">{ctrl.detail}</div>
                  </div>
                  <button
                    type="button"
                    class="sw {ctrl.isOn ? 'on' : ''}"
                    role="switch"
                    aria-checked={Boolean(ctrl.isOn)}
                    aria-label="{ctrl.label} power"
                    disabled={!online || !!busy || ctrl.isOn === null}
                    onclick={() => toggleUsbPower(ctrl)}
                  ></button>
                </div>
                <div class="faint port-note">No data counters: Lemnos reports none for a USB port.</div>
              </div>
            </div>
          {/each}

          {#each gadgets as g (g.id)}
            <div class="ctrl-card port-card" data-port-kind="gadget">
              <div class="hw-subhead">
                <Icon name="plug" /><b>USB gadget</b>
                {#if g.ifname}<span class="chip neu mono">{g.ifname}</span>{/if}
                <span class="sp"></span>
                <span class="chip {g.state === 'running' ? 'ok' : 'neu'}">{g.state}</span>
              </div>
              <div class="ctrl-body port-body">
                <div class="faint port-note">The board's link to this computer. No data counters: Lemnos gives none for the gadget, and lists no network interface for {g.ifname ?? "it"}.</div>
              </div>
            </div>
          {/each}

          {#if usbSummary}
            <div class="ctrl-card port-card" data-port-kind="usb-summary">
              <div class="hw-subhead">
                <Icon name="plug" /><b>USB</b>
                <span class="sp"></span>
                <span class="chip neu mono">{usbSummary.devices ?? "–"} devices</span>
              </div>
              <div class="ctrl-body port-body mono">
                <div class="port-facts">
                  <span class="faint">Configured</span><span>{usbSummary.configured ?? "–"}</span>
                  <span class="faint">Speeds</span><span>{usbSummary.superSpeed ?? "—"} super · {usbSummary.highSpeed ?? "—"} high · {usbSummary.fullLow ?? "—"} full/low</span>
                  <span class="faint">Power asked</span><span>{usbSummary.maxPowerMa ?? "–"} mA</span>
                  <span class="faint">Root hubs</span><span>{usbSummary.hubs ?? "–"}</span>
                </div>
                <div class="faint port-note">Counted over every port: Lemnos gives no figures per port here.</div>
              </div>
            </div>
          {/if}
        </div>
        {#if netBandwidthChart}
          <UnifiedChart
            {boardId}
            title={netBandwidthChart.title}
            unit={netBandwidthChart.unit}
            series={netBandwidthChart.series}
            minFloor={netBandwidthChart.minFloor ?? null}
            minSpan={netBandwidthChart.minSpan ?? null}
            height={128}
          />
        {/if}
        {#if netCards.length}
          <div class="faint port-note">Network interfaces have no controls here: Lemnos's network driver only reads them.</div>
        {/if}
      </div>
    </details>
  {/if}

  {#if !showImu && grouped.systemCharts.length === 0 && !memoryInfo && storageCards.length === 0 && grouped.storageCharts.length === 0 && canBusSummary.badges.length === 0 && !powerIc}
    <div class="empty-box" style="margin:0">
      <div>{emptyText}</div>
    </div>
  {/if}

  <!-- Collapsible Compact Driver Health Summary -->
  <details class="hw-section hw-fold">
    <summary class="hw-subhead" style="cursor:pointer;list-style:none">
      <b>Hardware Driver Diagnostics</b>
      <span class="chip neu">{hardware.length || "—"} devices</span>
      <span class="sp"></span>
      <span class="faint" style="font-size:10.5px">Click to expand</span>
    </summary>
    <div class="hw-table">
      {#each hardware as dev (dev.name)}
        <div class="hw-row" data-device={dev.name}>
          <span class="dot {devTone(dev) === 'neu' ? 'off' : devTone(dev)}"></span>
          <b class="ell">{dev.shown}</b>
          <span class="faint mono ell">{dev.bus ?? dev.kind ?? "—"}</span>
          <span class="chip {devTone(dev)}">{devHealthLabel(dev)}</span>
          <span class="faint ell">{dev.health_reason ?? dev.reason ?? (dev.contracts.join(", ") || "—")}</span>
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
    gap: 8px;
  }
  .hw-scroll.stale {
    opacity: 0.72;
  }
  .hw-imu-grid {
    display: grid;
    grid-template-columns: minmax(320px, 0.96fr) minmax(0, 1.44fr);
    gap: 8px;
    align-items: stretch;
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
  .hw-cards-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: 6px;
  }
  .ctrl-card {
    border: 1px solid var(--glass-border);
    border-radius: var(--r);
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
    gap: 6px;
    font-size: 11.5px;
  }
  .mem-bar {
    height: 8px;
    border-radius: 4px;
    background: var(--glass-strong);
    overflow: hidden;
    display: flex;
  }
  .mem-used {
    background: var(--accent);
    height: 100%;
  }
  .mem-cached {
    background: var(--info);
    opacity: 0.65;
    height: 100%;
  }
  .mem-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px 12px;
    font-size: 11px;
  }
  .mem-grid > div {
    display: flex;
    justify-content: space-between;
    gap: 6px;
  }
  .pwr-kpis {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11px;
    flex-wrap: wrap;
  }
  .hw-section {
    border: 1px solid var(--glass-border);
    border-radius: var(--r);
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
    flex-wrap: wrap;
  }
  .sys-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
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
  .hw-acc-sum {
    cursor: pointer;
    list-style: none;
    user-select: none;
  }
  .hw-acc-sum::-webkit-details-marker {
    display: none;
  }
  .hw-chevron {
    font-size: 11px;
    transition: transform 160ms ease;
  }
  .hw-fold:not([open]) > summary .hw-chevron {
    transform: rotate(-90deg);
  }
  .hw-acc-body {
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .can-badge-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .can-mini-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 8px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11px;
  }
  .port-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 8px;
  }
  .port-body {
    gap: 6px;
    font-size: 11.5px;
  }
  .port-rates {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }
  .port-rates > div {
    display: grid;
    gap: 1px;
  }
  .port-rates b {
    font-size: 15px;
  }
  .port-facts {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px 10px;
  }
  .port-note {
    font-size: 10.5px;
  }
  .warn-text {
    color: var(--warn, #c98a1b);
  }
</style>
