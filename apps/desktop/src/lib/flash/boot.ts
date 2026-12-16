import type { FlashRun, FlowStep, StepKey, WriteProgress } from "./types";

// Ordered exactly as atlas_flash_flow::StepKey. Board write and read-back share
// one retry boundary, but use separate byte counters with different totals.
export const steps: { key: StepKey; name: string; action: string }[] = [
  { key: "image", name: "Check file", action: "Checking the OS image" },
  { key: "board", name: "USB device", action: "Checking the USB device" },
  { key: "loader", name: "Startup", action: "Starting the temporary flasher" },
  { key: "flasher", name: "Connect", action: "Waiting for the flasher" },
  { key: "write", name: "Write & verify", action: "Preparing the OS image" },
  { key: "boot", name: "First boot", action: "Confirming the first boot" },
];

export const phaseNames = {
  receiving: "Receiving image",
  writing: "Writing image",
  verifying: "Verifying stored data",
};

export function currentStep(run: FlashRun | null) {
  return run?.flow?.steps.find((s) => s.state !== "done" && s.state !== "pending");
}

export function flashBadge(run?: FlashRun | null): string {
  if (run?.new_identity) return "Check";
  if (!run || !["queued", "running"].includes(run.status)) return "";
  switch (currentStep(run)?.state) {
    case "stopped": return "Paused";
    case "refused": return "Check";
    case "retrying": return "Retrying";
    default: return "Active";
  }
}

export function statusTitle(run: FlashRun, step?: FlowStep): string {
  const name = steps.find((s) => s.key === step?.key);
  switch (run.status) {
    case "booted": return "Flash complete";
    case "cancelled": return run.flow?.written ? "Boot check cancelled" : "Flash cancelled";
    case "failed": return "Flash failed";
    case "interrupted": return "Flash interrupted";
    case "unknown": return "Flash outcome unknown";
    case "refused": return "Flash refused";
    case "queued": return "Waiting to start";
  }
  if (step?.key === "flasher" && step.state !== "refused" && run.bootloader_on_port) return "USB bootloader detected again";
  switch (step?.state) {
    case "retrying": return `${name?.name} · waiting to retry`;
    case "refused": return `${name?.name} · action needed`;
    case "stopped": return `${name?.name} · retries paused`;
    case "running":
      if (step.progress) return phaseNames[step.progress.phase];
      if (step.key === "boot" && step.detail === "restarting the board") return "Restarting the board";
      return name?.action ?? step.detail;
    default: return run.flow?.written ? "Finishing the flash" : "Starting the flash";
  }
}

export function elapsed(ms: number): string {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

export function percent({ done, total }: WriteProgress): number | null {
  if (total <= 0) return null;
  return Math.max(0, Math.min(100, Math.floor((done / total) * 100)));
}

// Engine timestamps are relative, job messages are already on the wall clock.
export function activity(run: FlashRun) {
  const engine = run.flow?.log.map((line) => ({
    at_ms: run.flow_started_ms + line.at_ms,
    label: steps.find((s) => s.key === line.step)?.name,
    text: line.text,
    level: line.text.startsWith("try ") ? "warn" : "info",
  })) ?? [];
  const job = run.log.map((line) => ({ ...line, label: "Atlas" }));
  return [...job, ...engine].reverse().sort((a, b) => b.at_ms - a.at_ms);
}
