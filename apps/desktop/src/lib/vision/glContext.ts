// A 3D view's WebGL context can be taken away while the page runs: a driver drops contexts when graphics memory runs
// out or the page holds too many (on the film's rig a runaway loop made the driver drop every context on the page).
// three's renderer keeps a lost context restorable (it calls preventDefault on `webglcontextlost`) and rebuilds its
// state on `webglcontextrestored`, uploading what it draws again on its next render. A view stops drawing while its
// context is lost and draws again once it is back: it is never left blank, and never treated as having no WebGL.

/** Follows `canvas`'s context: `lost` when it goes, `restored` when it is back. Marks `host`'s `data-gl` ("live" or
 *  "lost") for the page's tests. Returns the undo. */
export function watchGlContext(
  canvas: HTMLCanvasElement,
  host: HTMLElement | null,
  on: { lost: () => void; restored: () => void },
): () => void {
  const mark = (state: "live" | "lost") => {
    if (host) host.dataset.gl = state;
  };
  mark("live");
  const lost = (e: Event) => {
    e.preventDefault();
    mark("lost");
    on.lost();
  };
  const restored = () => {
    mark("live");
    on.restored();
  };
  canvas.addEventListener("webglcontextlost", lost);
  canvas.addEventListener("webglcontextrestored", restored);
  return () => {
    canvas.removeEventListener("webglcontextlost", lost);
    canvas.removeEventListener("webglcontextrestored", restored);
  };
}
