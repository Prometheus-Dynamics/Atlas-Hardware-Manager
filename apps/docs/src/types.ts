export type DocGroup =
  | "Getting Started"
  | "Flashing, Boot Mode & Updates"
  | "Camera Setup & Calibration"
  | "Pipelines & Vision Studio"
  | "Built-In Node Libraries"
  | "Robot Code & Localization"
  | "Dashboards, LEDs & Diagnostics";

export type CodeTab = {
  lang: string;
  label: string;
  code: string;
};

export type VisualId =
  | "architecture"
  | "razeHardware"
  | "bootFlashFlow"
  | "otaRollback"
  | "calibrationCoverage"
  | "fluCoordinates"
  | "pipelinePresets"
  | "apriltagPipeline"
  | "stereoSlam"
  | "multiSourceFusion"
  | "pdlibLifecycle"
  | "elasticCameraPublisher"
  | "diagnosticsFlow";

export type WidgetId = "led-rings-showcase" | "cv-filters-demo" | "cv-color-morph-demo";

export type DocSection = {
  id: string;
  heading: string;
  html: string;
  visual?: { id: VisualId; caption: string };
  widget?: WidgetId;
  code?: { title?: string; tabs: CodeTab[] };
};

export type DocPage = {
  id: string;
  group: DocGroup;
  title: string;
  lead: string;
  keywords: string[];
  sections: DocSection[];
};
