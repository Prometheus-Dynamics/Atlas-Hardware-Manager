import type { DocDomain, DocPage } from "./types";
import { START_PAGES } from "./pages/start";
import { HARDWARE_PAGES } from "./pages/hardware";
import { ATLAS_PAGES } from "./pages/atlas";
import { NODE_PAGES } from "./pages/nodes";
import { PDLIB_PAGES } from "./pages/pdlib";

export const DOC_DOMAINS: DocDomain[] = [
  { id: "start", label: "Start", tagline: "Overview, quickstart & architecture" },
  { id: "hardware", label: "Hardware", tagline: "Raze, SystemCore & external cameras" },
  { id: "atlas", label: "Atlas", tagline: "Desktop & on-board web cockpit" },
  { id: "nodes", label: "Node Library", tagline: "Presets, CV labs & Eidos operators" },
  { id: "pdlib", label: "PDLib SDK", tagline: "Java, C++20, Python, Rust & C11 API" },
];

export const DOC_PAGES: DocPage[] = [
  ...START_PAGES,
  ...HARDWARE_PAGES,
  ...ATLAS_PAGES,
  ...NODE_PAGES,
  ...PDLIB_PAGES,
];
