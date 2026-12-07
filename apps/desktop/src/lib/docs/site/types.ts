export type DocDomainId = "start" | "hardware" | "atlas" | "nodes" | "pdlib";

export type DocDomain = {
  id: DocDomainId;
  label: string;
  tagline: string;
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

export type WidgetId = "led-rings-showcase" | "cv-filters-demo" | "cv-color-morph-demo";

export type DocMediaFigure = {
  file: string;
  alt: string;
  caption: string;
  badge?: string;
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
  domain: DocDomainId;
  /** Optional collapsible subgroup inside a domain (e.g. "Raze", "SystemCore", "External & Third-Party Cameras"). */
  subgroup?: string;
  title: string;
  lead: string;
  keywords: string[];
  /** Optional hero media rendered prominently right under the page lead. */
  heroMedia?: DocMediaFigure;
  sections: DocSection[];
};
