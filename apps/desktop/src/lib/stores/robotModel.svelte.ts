// The robot's own model (robot_model.rs): a team's robot CAD, drawn wherever Atlas draws the robot in place of its
// built-in chassis, with the cameras its CAD has. The topic `robot_model` says its name and revision; the bytes are
// asked for once a revision, and shared by every view.
import { call } from "../api/client";
import { type CadCamera, parseCadCameras } from "../vision/cadCameras";
import { logUiError, topic } from "./app.svelte";

export type RobotModelSummary = { name: string; bytes: number; cameras: number; revision: number };
export type RobotModel = { key: string; name: string; glb: ArrayBuffer; cameras: CadCamera[] };

/** The model kept, as the topic says it: `null` for Atlas's own robot. */
export const robotModelSummary = (): RobotModelSummary | null => topic<RobotModelSummary | null>("robot_model") ?? null;

/** A key that changes when the model does (`""` for Atlas's own robot). */
export const robotModelKey = (s: RobotModelSummary | null = robotModelSummary()): string =>
  s ? `${s.name}#${s.revision}` : "";

let loaded: { key: string; model: Promise<RobotModel | null> } | null = null;

function bytesOf(b64: string): ArrayBuffer {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out.buffer;
}

/** The model kept, its bytes and cameras: `null` when there is none (or it could not be read, which is logged). */
export function loadRobotModel(summary: RobotModelSummary | null = robotModelSummary()): Promise<RobotModel | null> {
  const key = robotModelKey(summary);
  if (!key) return Promise.resolve(null);
  if (loaded?.key === key) return loaded.model;
  const model = call<{ name: string; glb_b64: string; cameras: unknown } | null>("robot_model.get")
    .then((answer) =>
      answer ? { key, name: answer.name, glb: bytesOf(answer.glb_b64), cameras: parseCadCameras(answer.cameras) } : null,
    )
    .catch((error) => {
      logUiError("robot_model.get", error);
      if (loaded?.key === key) loaded = null;
      return null;
    });
  loaded = { key, model };
  return model;
}
