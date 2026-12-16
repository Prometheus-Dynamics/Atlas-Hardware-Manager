// The one door to the 3D code. Every 3D view loads three.js, its controls, its loader and the studio scene
// through here, when the view first needs them: each is its own chunk, so a page that shows no 3D view fetches
// none of it.
//
// A build made with VITE_ATLAS_3D=off (vite.config.ts) does not carry that code at all: the condition below is a
// constant at build time, the bundler drops the import with its chunk, and each loader rejects. A view then shows
// the state it already has for "3D cannot start here" (no WebGL), so nothing new is drawn for that build.

function none(): Promise<never> {
  return Promise.reject(new Error("this build carries no 3D views"));
}

export const loadThree = () => (import.meta.env.VITE_ATLAS_3D !== "off" ? import("./three") : none());

export const loadOrbitControls = () =>
  import.meta.env.VITE_ATLAS_3D !== "off" ? import("three/examples/jsm/controls/OrbitControls.js") : none();

export const loadTransformControls = () =>
  import.meta.env.VITE_ATLAS_3D !== "off" ? import("three/examples/jsm/controls/TransformControls.js") : none();

export const loadGltfLoader = () =>
  import.meta.env.VITE_ATLAS_3D !== "off" ? import("three/examples/jsm/loaders/GLTFLoader.js") : none();

export const loadStudioScene = () => (import.meta.env.VITE_ATLAS_3D !== "off" ? import("./studioScene") : none());
