import type { DocGroup, DocPage } from "./types";
import { GETTING_STARTED_PAGES } from "./pages/gettingStarted";
import { FLASHING_UPDATES_PAGES } from "./pages/flashingUpdates";
import { CAMERAS_CALIBRATION_PAGES } from "./pages/camerasCalibration";
import { PIPELINES_STUDIO_PAGES } from "./pages/pipelinesStudio";
import { NODE_LIBRARY_PAGES } from "./pages/nodeLibraries";
import { ROBOT_CODE_PAGES } from "./pages/robotCode";
import { DASHBOARDS_DIAGNOSTICS_PAGES } from "./pages/dashboardsDiagnostics";

export const DOC_GROUPS: DocGroup[] = [
  "Getting Started",
  "Flashing, Boot Mode & Updates",
  "Camera Setup & Calibration",
  "Pipelines & Vision Studio",
  "Built-In Node Libraries",
  "Robot Code & Localization",
  "Dashboards, LEDs & Diagnostics",
];

export const DOC_PAGES: DocPage[] = [
  ...GETTING_STARTED_PAGES,
  ...FLASHING_UPDATES_PAGES,
  ...CAMERAS_CALIBRATION_PAGES,
  ...PIPELINES_STUDIO_PAGES,
  ...NODE_LIBRARY_PAGES,
  ...ROBOT_CODE_PAGES,
  ...DASHBOARDS_DIAGNOSTICS_PAGES,
];
