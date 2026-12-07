import type { DocPage } from "../types";

export const DASHBOARDS_DIAGNOSTICS_PAGES: DocPage[] = [
  {
    id: "elastic-nt4",
    group: "Dashboards, LEDs & Diagnostics",
    title: "Elastic, Glass & NT4 /CameraPublisher Streaming",
    lead: "Zero-config video discovery in Elastic and Glass via /CameraPublisher/<hostname>/streams, ?fps= pacing for FMS bandwidth compliance, and Atlas Telemetry Grid.",
    keywords: ["elastic", "glass", "nt4", "camerapublisher", "mjpeg", "fps", "bandwidth", "fms", "telemetry grid"],
    sections: [
      {
        id: "camerapublisher-architecture",
        heading: "Automatic /CameraPublisher Publishing",
        html: `
<p>Every HeliOS camera stream automatically registers standard WPILib <code>/CameraPublisher/&lt;hostname&gt;/streams</code> entries on the configured NT4 server. Elastic, Glass, and Shuffleboard discover them automatically with zero manual URLs.</p>`,
        visual: {
          id: "elasticCameraPublisher",
          caption: "Figure 13 — HeliOS hardware MJPEG streamer publishing /CameraPublisher topics to Elastic and Atlas Telemetry Grid.",
        },
      },
      {
        id: "fms-bandwidth-and-pacing",
        heading: "FMS Bandwidth Pacing (?fps=) & Atlas Telemetry Grid",
        html: `
<ul>
  <li><strong>Client-Side FPS Pacing:</strong> Append <code>?fps=15</code> (e.g. <code>http://raze-front.local:5801/stream?fps=15</code>) to cap MJPEG stream rate for driver laptops while keeping internal AprilTag processing running at 60–120 FPS.</li>
  <li><strong>Stay Under FMS 4 Mbps Limit:</strong> Use <code>640×480 @ 15–20 FPS</code> (JPEG quality 50) for driver view (~0.8 Mbps per camera). Disable unused raw debug streams during elimination matches.</li>
  <li><strong>Configure Team Number in Atlas:</strong> Open <strong>Board → Orion &amp; NT4</strong> and enter your team number, or toggle <strong>Local Atlas NT4 Server</strong> (<code>Ctrl+K → Start Local Atlas NT4 Server</code>) to host port <code>:5810</code> directly on your pit laptop.</li>
  <li><strong>Atlas Telemetry Grid:</strong> Open <strong>Tools → Telemetry Grid</strong> (or pop it out onto a second monitor) for live camera tiles, pose plots, and custom NT4/Orion widgets right inside Atlas.</li>
</ul>`,
      },
    ],
  },
  {
    id: "led-studio",
    group: "Dashboards, LEDs & Diagnostics",
    title: "LED Studio & Custom Animations",
    lead: "Design multi-zone addressable LED shows with 4 layouts, 15 procedural effects, Gamma 2.2 & RGBW support, Pixel Painter, Timeline baking, live streaming, and PDLib code export.",
    keywords: ["led studio", "ring", "strip", "matrix", "segments", "effects", "gamma", "rgbw", "pixel painter", "timeline", "bake", "export"],
    sections: [
      {
        id: "studio-features",
        heading: "Layouts, Multi-Zone Segments & Color Science",
        html: `
<p>Launch <strong>Tools → LED Studio</strong> to author robot and Raze LED ring animations visually and stream them live to connected hardware:</p>
<div class="pd-grid">
  <div class="pd-card"><h4>4 Geometry Layouts</h4><p><strong>Ring</strong> (16-LED Raze auto-sync), <strong>Linear Strip</strong>, <strong>Dual Rail</strong> (left/right chassis strips), and <strong>2D Matrix</strong>.</p></div>
  <div class="pd-card"><h4>Multi-Zone Segments</h4><p>Split one strip into independent address ranges (e.g. Intake, Elevator, Vision Lock) each running its own effect and palette.</p></div>
  <div class="pd-card"><h4>15 Procedural Effects</h4><p>Solid, Breathe, Rainbow, Comet, Chase, Larson Scanner, Twinkle, Fire, Ocean, Alliance Pulse, Strobe, Progress Bar, VU Meter, Confetti, Plasma.</p></div>
  <div class="pd-card"><h4>Gamma 2.2 &amp; RGBW</h4><p>Perceptual Gamma 2.2 correction keeps dim fades smooth; RGBW white-channel extraction produces crisp neutral whites on SK6812 LEDs.</p></div>
</div>`,
      },
      {
        id: "painter-timeline-pdlib",
        heading: "Pixel Painter, Timeline Baking & PDLib Code Export",
        html: `
<ol class="pd-steps">
  <li><strong>Pixel Painter:</strong> Click or drag individual LEDs with FRC alliance color swatches, eyedropper, fill, mirror symmetry, and full Undo/Redo.</li>
  <li><strong>Scrubbable Timeline:</strong> Add keyframes with hold durations and easing curves, or click <strong>Bake Steps (4–24)</strong> to flatten procedural effects into tweakable frame sequences.</li>
  <li><strong>Live Hardware Preview (5–30 Hz):</strong> Enable live output to preview directly on the physical Raze ring with real-time FPS telemetry.</li>
  <li><strong>Save &amp; Export Code:</strong> Save/load portable <code>.json</code> show files, or click <strong>Export Code</strong> to generate ready-to-paste PDLib snippets in Java, C++20, Python, or Rust.</li>
</ol>`,
      },
    ],
  },
  {
    id: "diagnostics-recovery",
    group: "Dashboards, LEDs & Diagnostics",
    title: "Diagnostics Export, Logs & Recovery",
    lead: "Capture complete 1-click support bundles (.zip), filter live systemd journals, run atlas doctor / atlas last-boot, and recover any board cleanly.",
    keywords: ["diagnostics", "zip", "export", "logs", "systemd", "journal", "pstore", "doctor", "last-boot", "recovery", "watchdog"],
    sections: [
      {
        id: "diagnostics-workflow",
        heading: "1-Click Diagnostics (.zip) & Tiered Recovery",
        html: `
<p>When something misbehaves in the pits or after a hard match impact, Atlas collects every diagnostic artifact automatically so you never have to SSH around hunting for logs.</p>`,
        visual: {
          id: "diagnosticsFlow",
          caption: "Figure 14 — Diagnostics .zip contents, CLI triage tools, and four-tier board recovery path.",
        },
      },
      {
        id: "what-is-in-zip",
        heading: "What's Inside Export Diagnostics (.zip)",
        html: `
<p>Click <strong>Export Diagnostics (.zip)</strong> inside <em>Tools → Atlas Logs</em>, <em>Tools → Settings</em>, or via <code>Ctrl+K → Export Diagnostics</code>. You can select which devices and logs to include:</p>
<ul>
  <li><strong>Atlas Desktop &amp; Core Logs:</strong> Full session breadcrumbs, UI error traces, Orion transport states, and discovery timings.</li>
  <li><strong>Board <code>systemd</code> Journals:</strong> Filtered logs from <code>lemnosd</code>, <code>styx</code>, <code>daedalusd</code>, and Orion bridges.</li>
  <li><strong>Kernel <code>pstore</code> Crash Dumps:</strong> Preserved kernel panics and hardware watchdog reset reasons from prior boots.</li>
  <li><strong>Inventory, Power &amp; Trust Reports:</strong> Connected fleet state, INA238 voltage/brownout history, and image signature audit records.</li>
</ul>`,
        code: {
          title: "Essential pit-crew CLI diagnostics & recovery commands",
          tabs: [
            {
              lang: "bash",
              label: "Atlas CLI",
              code: `# Verify host USB permissions, udev rules, ports, and Orion reachability
atlas doctor

# Inspect why a board rebooted or rolled back on its previous boot
atlas last-boot raze-front

# Tail live systemd journal entries for daedalusd on a board
atlas logs raze-front --unit daedalusd --follow

# Emergency slot switch or buttonless USB-boot recovery
atlas slot switch raze-front
atlas usb-boot raze-front`,
            },
          ],
        },
      },
    ],
  },
];
