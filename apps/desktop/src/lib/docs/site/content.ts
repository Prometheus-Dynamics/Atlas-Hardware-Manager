import type { DocPage, DocSectionGroup } from "./types";
import { START_PAGES } from "./pages/start";
import { HARDWARE_PAGES } from "./pages/hardware";
import { CONTROLLER_PAGES } from "./pages/controllers";
import { ATLAS_PAGES } from "./pages/atlas";
import { NODE_PAGES } from "./pages/nodes";
import { PDLIB_PAGES } from "./pages/pdlib";

export const DOC_SECTIONS: DocSectionGroup[] = [
  { id: "start", label: "Start" },
  { id: "hardware", label: "Prometheus Hardware" },
  { id: "controllers", label: "Controllers & External Cameras" },
  { id: "atlas", label: "Atlas Software & CLI" },
  { id: "nodes", label: "Vision Pipelines & Node Library" },
  { id: "pdlib", label: "PDLib SDK & FRC Code Cookbook" },
];

export const DOC_PAGES: DocPage[] = [
  ...START_PAGES,
  ...HARDWARE_PAGES,
  ...CONTROLLER_PAGES,
  ...ATLAS_PAGES,
  ...NODE_PAGES,
  ...PDLIB_PAGES,
];
