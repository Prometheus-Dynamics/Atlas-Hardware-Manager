export type DocSectionGroupId =
  | "start"
  | "hardware"
  | "controllers"
  | "atlas"
  | "nodes"
  | "pdlib";

export type DocSectionGroup = {
  id: DocSectionGroupId;
  label: string;
};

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

export type WidgetId =
  | "led-rings-showcase"
  | "cv-filters-demo"
  | "cv-color-morph-demo"
  | "benchmarks-switcher";

export type MediaCallout = {
  /** Target point X/Y in percentage (0–100) on the image */
  x: number;
  y: number;
  /** Label badge X/Y in percentage (0–100) on the image */
  lx: number;
  ly: number;
  label: string;
  /** Optional semantic color accent: ok (emerald/green), warn (amber/red warning), or default accent */
  tone?: "ok" | "warn" | "accent";
};

export type DocMediaFigure = {
  file: string;
  alt: string;
  caption: string;
  badge?: string;
  callouts?: MediaCallout[];
  /** Optional target docs page ID for "Open guide →" navigation (used on walkthrough gallery cards). */
  guidePage?: string;
};

export type DocSection = {
  id: string;
  heading: string;
  html: string;
  media?: DocMediaFigure[];
  visual?: { id: VisualId; caption: string };
  widget?: WidgetId;
  code?: { title?: string; tabs: CodeTab[] };
};

export type DocPage = {
  id: string;
  section: DocSectionGroupId;
  /** Optional nested subgroup inside a top-level section (e.g. "Raze" under Prometheus Hardware). */
  subgroup?: string;
  title: string;
  lead: string;
  keywords: string[];
  heroMedia?: DocMediaFigure;
  sections: DocSection[];
};
