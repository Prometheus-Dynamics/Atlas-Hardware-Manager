import type { DocPage } from "../types";

export const PIPELINES_STUDIO_PAGES: DocPage[] = [
  {
    id: "pipelines-guide",
    group: "Pipelines & Vision Studio",
    title: "Building Vision Pipelines in Atlas",
    lead: "Compose zero-allocation Daedalus / Eidos vision graphs, tune live parameters, inspect per-node microsecond heatmaps, and deploy hot to daedalusd.",
    keywords: ["pipelines", "daedalus", "daedalusd", "eidos", "graph", "nodes", "heatmap", "timing", "fps", "deploy"],
    sections: [
      {
        id: "graph-workflow",
        heading: "Visual Graph Editor Workflow",
        html: `
<p>Every HeliOS board runs <code>daedalusd</code>, a zero-allocation steady-state vision runtime that executes typed node graphs deterministically. Open <strong>Board → Pipelines</strong> and switch to <strong>Graph</strong> mode to build or customize any pipeline:</p>
<ol class="pd-steps">
  <li><strong>Open the Nodes Drawer:</strong> Click the <em>Nodes</em> tab on the left drawer to browse color-coded categories (<em>Camera &amp; Input</em>, <em>Filters</em>, <em>Color &amp; Morph</em>, <em>Fiducials</em>, <em>Depth &amp; 3D</em>, <em>Pose &amp; Geometry</em>, <em>Sensors</em>).</li>
  <li><strong>Add &amp; Wire Typed Ports:</strong> Drag or click nodes onto the canvas and connect compatible output → input pins (<code>Frame</code>, <code>Mask</code>, <code>Detections</code>, <code>Pose</code>, <code>Depth</code>, <code>Scalar</code>). Type mismatches are prevented automatically.</li>
  <li><strong>Tune Parameters Live:</strong> Select any node to edit numeric sliders, dropdown enums, or string fields (such as MJPEG URLs, NT4 table names, or Orion peer topics) in the right-hand inspector.</li>
  <li><strong>Deploy to <code>daedalusd</code>:</strong> Click <strong>Apply</strong> to compile and hot-swap the running graph with zero board reboot.</li>
  <li><strong>Profile with the Timing Heatmap:</strong> Each node header glows green (&lt; 2 ms), amber (2–6 ms), or crimson (&gt; 8 ms) with exact microsecond execution times so bottlenecks jump out immediately.</li>
</ol>`,
      },
      {
        id: "zero-alloc-tips",
        heading: "Keeping Steady-State Latency Under 10 ms",
        html: `
<ul>
  <li><strong>Downscale before expensive ops:</strong> Insert <code>eidos:filter.pyramid_down</code> before Canny or contour extraction if you don't need full 1280×800 pixel resolution.</li>
  <li><strong>Keep preview streams independent:</strong> Lowering the Elastic MJPEG stream to <code>640×480 @ 15 FPS</code> saves network bandwidth while <code>eidos:apriltag</code> continues running at full 1280×800 @ 60–120 FPS internally.</li>
  <li><strong>Avoid unnecessary copies:</strong> Daedalus reuses pre-allocated frame buffers in steady state; prefer single-pass fused operators (like <code>eidos:apriltag</code>) over chaining redundant grayscale/copy nodes.</li>
</ul>`,
      },
    ],
  },
  {
    id: "presets",
    group: "Pipelines & Vision Studio",
    title: "Built-In Vision Presets",
    lead: "Complete architectural breakdown of all five production-ready HeliOS presets: apriltag-live, mapping-3d-live, mono-depth-live, stereo-depth-live, and stereo-mapping-3d-live.",
    keywords: ["presets", "apriltag-live", "mapping-3d-live", "mono-depth-live", "stereo-depth-live", "stereo-mapping-3d-live"],
    sections: [
      {
        id: "preset-diagrams",
        heading: "Reference Preset Topologies",
        html: `
<p>Switch between presets in one click from <strong>Pipelines → Simple / Presets</strong>. Each preset can be cloned into Graph mode as a starting point for custom competition extensions.</p>`,
        visual: {
          id: "pipelinePresets",
          caption: "Figure 7 — Node-graph topologies for apriltag-live (top) and stereo-mapping-3d-live (bottom).",
        },
      },
      {
        id: "preset-comparison",
        heading: "All 5 Built-In Presets Compared",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Preset ID</th><th>Inputs Required</th><th>Core Nodes</th><th>Best Use Case</th></tr></thead>
    <tbody>
      <tr><td><code>apriltag-live</code></td><td>1× calibrated CSI/USB camera + onboard IMU</td><td><code>styx.source</code> → <code>eidos:apriltag</code> → <code>eidos:localization.imu_fuse</code></td><td>Primary competition FRC 6-DOF field localization at 60–120 FPS.</td></tr>
      <tr><td><code>mono-depth-live</code></td><td>1× calibrated camera</td><td><code>styx.source</code> → monocular depth estimator → <code>eidos:export.depth_json</code></td><td>Single-camera obstacle range visualization in Robot Space.</td></tr>
      <tr><td><code>stereo-depth-live</code></td><td>Dual sync cameras or SBS stereo USB</td><td><code>styx.stereo_source</code> / <code>split_sbs</code> → <code>eidos:depth.stereo</code> → <code>export.depth_json</code></td><td>Real-time metric disparity &amp; dense colored 3D depth cloud in Robot Space.</td></tr>
      <tr><td><code>mapping-3d-live</code></td><td>Depth cloud + 6-DOF pose</td><td><code>eidos:dense.map</code> + <code>eidos:mapping.live_map</code> → <code>export.map_json</code></td><td>Accumulating a world-aligned 3D field obstacle map from live poses.</td></tr>
      <tr><td><code>stereo-mapping-3d-live</code></td><td>Stereo pair + AprilTag / IMU pose</td><td><code>depth.stereo</code> + <code>apriltag</code> + <code>mapping.live_map</code> → <code>export.depth_json</code> &amp; <code>export.map_json</code></td><td>Simultaneous Robot Space live depth cloud AND Field Space 3D reconstruction.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "custom-outputs",
    group: "Pipelines & Vision Studio",
    title: "Custom Pipeline Output Ports",
    lead: "Expose any custom Daedalus node output over the Host Bridge (<resource>.outputs) so PDLib reads typed doubles, booleans, strings, and JSON directly in robot code.",
    keywords: ["custom outputs", "outputs", "host bridge", "daedalus", "signals", "pdlib", "json", "double", "bool"],
    sections: [
      {
        id: "wiring-host-outputs",
        heading: "Publishing Custom Signals Over <resource>.outputs",
        html: `
<p>Beyond standard AprilTag poses, teams often want custom vision signals — such as <em>"is an orange game piece centered in the intake?"</em>, <em>"distance to closest obstacle in meters"</em>, or <em>"target yaw angle in degrees"</em>.</p>
<ol class="pd-steps">
  <li>In <strong>Pipelines → Graph</strong>, wire any scalar, boolean, string, or structured output pin into the <strong>Host Output</strong> sink node and name the port (e.g. <code>note_detected</code>, <code>note_yaw_deg</code>, <code>obstacle_dist_m</code>).</li>
  <li>Click <strong>Apply</strong>. HeliOS publishes the key-value map automatically on Orion topic <code>&lt;resource&gt;.outputs</code> (and mirrors scalars to NT4 when enabled).</li>
  <li>Read the signal in PDLib with full freshness tracking (<code>ageSeconds()</code>, <code>hasUpdated()</code>, <code>getOrDefault()</code>):</li>
</ol>`,
        code: {
          title: "Reading custom pipeline output ports in PDLib",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `var intakeCam = new RazeCamera("raze-intake");
var hasNote   = intakeCam.boolOutput("note_detected");
var noteYaw   = intakeCam.doubleOutput("note_yaw_deg");

// Inside robotPeriodic():
hasNote.refresh();
noteYaw.refresh();
if (hasNote.ageSeconds() < 0.15 && hasNote.getOrDefault(false)) {
  double steeringErrDeg = noteYaw.getOrDefault(0.0);
  intakeDrive.trackHeading(steeringErrDeg);
}`,
            },
            {
              lang: "cpp",
              label: "C++20",
              code: `pdlib::RazeCamera intake_cam{"raze-intake"};
auto has_note = intake_cam.BoolOutput("note_detected");
auto note_yaw = intake_cam.DoubleOutput("note_yaw_deg");

has_note.Refresh();
note_yaw.Refresh();
if (has_note.AgeSeconds() < 0.15 && has_note.ValueOr(false)) {
  TrackHeading(note_yaw.ValueOr(0.0));
}`,
            },
            {
              lang: "python",
              label: "Python",
              code: `intake_cam = RazeCamera("raze-intake")
has_note = intake_cam.bool_output("note_detected")
note_yaw = intake_cam.double_output("note_yaw_deg")

has_note.refresh()
note_yaw.refresh()
if has_note.age_seconds() < 0.15 and has_note.value_or(False):
    track_heading(note_yaw.value_or(0.0))`,
            },
            {
              lang: "rust",
              label: "Rust",
              code: `let intake_cam = RazeCamera::new("raze-intake");
let mut has_note = intake_cam.bool_output("note_detected");
let mut note_yaw = intake_cam.double_output("note_yaw_deg");

has_note.refresh();
note_yaw.refresh();
if has_note.age_seconds() < 0.15 && has_note.value_or(false) {
    track_heading(note_yaw.value_or(0.0));
}`,
            },
          ],
        },
      },
    ],
  },
];
