// Client helpers and persistent background GPU-to-helios-sim frame streamer.
// Keeps streaming Three.js GPU frames (including custom .glb props) to a running
// helios-sim instance even when the user navigates to `#/board/<id>` via "Open as Device".

import { call } from "../api/client";
import { subscribeVirtualCameraStream } from "./virtualCamera.svelte";

export type AvailableSimBundle = {
  path: string;
  filename: string;
  size_bytes: number;
  modified_ms: number;
};

export type SimBundleStatus = {
  installed: boolean;
  builtin?: boolean;
  has_builtin?: boolean;
  version: string | null;
  bundle_dir: string | null;
  manifest: Record<string, unknown> | null;
  available_bundles: AvailableSimBundle[];
  runtime_dir?: string;
};

export type RemoteSimRelease = {
  repo: string;
  tag: string;
  name: string;
  filename: string;
  url: string;
  size_bytes: number;
  published_at: string;
  prerelease: boolean;
};

export type SimCamInstance = {
  name: string;
  serial: string;
  pid: number;
  owned: boolean;
  orion_addr: string;
  http_url: string;
  sim_url: string;
  board_id: string | null;
  config: Record<string, unknown> | null;
  status: Record<string, unknown> | null;
  online: boolean;
};

export type SimSpawnRequest = {
  name: string;
  width: number;
  height: number;
  fps: number;
  hfov: number;
  lens: "fisheye" | "pinhole";
  scene: "frc2026" | "ftc2027" | "charuco" | "macbeth" | "external";
  motion: "static" | "orbit" | "drive" | "charuco-sweep" | "pose-driven" | "waypoints";
  exposure_us: number;
  gain_db: number;
  noise: number;
  k1?: number;
  k2?: number;
  k3?: number;
  k4?: number;
  mount?: [number, number, number, number, number, number];
  waypoints?: { x: number; y: number; z: number; yaw_deg: number; speed_mps: number; dwell_s: number }[];
  waypoints_loop?: boolean;
  nt4?: string;
};

export const simCamStream = $state({
  targetName: null as string | null,
  targetSimUrl: null as string | null,
  pushedFps: 0,
  framesSent: 0,
  lastError: null as string | null,
});

let unsubVirtual: (() => void) | null = null;
let inFlight = false;
let windowCount = 0;
let windowStartMs = 0;

export function stopStreamingToSimCam() {
  unsubVirtual?.();
  unsubVirtual = null;
  inFlight = false;
  simCamStream.targetName = null;
  simCamStream.targetSimUrl = null;
  simCamStream.pushedFps = 0;
  simCamStream.lastError = null;
}

export async function startStreamingToSimCam(inst: Pick<SimCamInstance, "name" | "sim_url">) {
  if (simCamStream.targetSimUrl === inst.sim_url && unsubVirtual) return;
  stopStreamingToSimCam();

  simCamStream.targetName = inst.name;
  simCamStream.targetSimUrl = inst.sim_url;
  simCamStream.framesSent = 0;
  simCamStream.pushedFps = 0;
  simCamStream.lastError = null;
  windowCount = 0;
  windowStartMs = performance.now();

  // Switch the running virtual camera into external-frame ingestion mode (best-effort).
  void call("sim_cam.configure", {
    sim_url: inst.sim_url,
    name: inst.name,
    config: { scene: "external" },
  }).catch(() => {});

  const simUrl = inst.sim_url;
  const name = inst.name;
  unsubVirtual = subscribeVirtualCameraStream((frame) => {
    if (inFlight || simCamStream.targetSimUrl !== simUrl) return;
    if (!frame.src) return;
    inFlight = true;
    void call("sim_cam.push_frame", {
      sim_url: simUrl,
      name,
      data_base64: frame.src,
      content_type: "image/jpeg",
      width: frame.source?.width,
      height: frame.source?.height,
      timestamp_ns: frame.source?.timestampNs,
    })
      .then(() => {
        simCamStream.framesSent += 1;
        simCamStream.lastError = null;
        windowCount += 1;
        const now = performance.now();
        if (now - windowStartMs >= 1000) {
          simCamStream.pushedFps = Math.round((windowCount * 1000) / (now - windowStartMs));
          windowCount = 0;
          windowStartMs = now;
        }
      })
      .catch((e) => {
        simCamStream.lastError = e instanceof Error ? e.message : String(e);
      })
      .finally(() => {
        inFlight = false;
      });
  });
}

export async function fetchSimBundleStatus(): Promise<SimBundleStatus> {
  return await call<SimBundleStatus>("sim_cam.bundle_status", {});
}

export async function installSimBundle(args: { path?: string; pick?: boolean }) {
  return await call<{
    installed: boolean;
    cancelled?: boolean;
    version?: string;
    name?: string;
    bundle_dir?: string;
    signed_by?: string;
    archive_sha256?: string;
  }>("sim_cam.install_bundle", args);
}

export async function fetchRemoteSimReleases(): Promise<{ releases: RemoteSimRelease[]; errors: string[] }> {
  const res = await call<{ releases?: RemoteSimRelease[]; errors?: string[] }>("sim_cam.remote_releases", {});
  return { releases: res?.releases ?? [], errors: res?.errors ?? [] };
}

export async function installRemoteSimBundle(url: string, filename?: string) {
  return await call<{
    installed: boolean;
    version?: string;
    name?: string;
    bundle_dir?: string;
    signed_by?: string;
    archive_sha256?: string;
  }>("sim_cam.install_remote", { url, filename });
}

export async function revertToBuiltinSimBundle() {
  return await call<{
    reverted: boolean;
    installed: boolean;
    builtin: boolean;
    version?: string;
    bundle_dir?: string;
  }>("sim_cam.revert_builtin", {});
}

export async function fetchSimCamInstances(): Promise<SimCamInstance[]> {
  const res = await call<{ instances?: SimCamInstance[] }>("sim_cam.list", {});
  return res?.instances ?? [];
}

export async function spawnSimCam(req: SimSpawnRequest): Promise<SimCamInstance> {
  return await call<SimCamInstance>("sim_cam.spawn", req);
}

export async function configureSimCam(
  inst: Pick<SimCamInstance, "name" | "sim_url">,
  config: Record<string, unknown>,
) {
  return await call("sim_cam.configure", {
    sim_url: inst.sim_url,
    name: inst.name,
    config,
  });
}

export async function setPoseSimCam(
  inst: Pick<SimCamInstance, "name" | "sim_url">,
  poses: { robot_pose?: number[]; camera_pose?: number[] },
) {
  return await call("sim_cam.set_pose", {
    sim_url: inst.sim_url,
    name: inst.name,
    ...poses,
  });
}

export async function stopSimCam(inst: Pick<SimCamInstance, "name" | "sim_url" | "pid">) {
  if (simCamStream.targetSimUrl === inst.sim_url) {
    stopStreamingToSimCam();
  }
  return await call("sim_cam.stop", {
    sim_url: inst.sim_url,
    name: inst.name,
    pid: inst.pid,
  });
}
