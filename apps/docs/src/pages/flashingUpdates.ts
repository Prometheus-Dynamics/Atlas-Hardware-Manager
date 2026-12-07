import type { DocPage } from "../types";

export const FLASHING_UPDATES_PAGES: DocPage[] = [
  {
    id: "flashing-boot-mode",
    group: "Flashing, Boot Mode & Updates",
    title: "First-Time Flashing & USB Boot Mode",
    lead: "Enter USB Boot Mode (with or without the BOOT button), flash signed HeliOS images, preserve /data calibrations, and verify block digests.",
    keywords: ["flash", "usb-boot", "boot mode", "rpiboot", "fresh", "wipe", "backup", "data", "signature", "digest"],
    sections: [
      {
        id: "usb-boot-workflow",
        heading: "USB Boot & Flashing Flow",
        html: `
<p>Atlas handles the entire USB boot-ROM handshake (<code>rpiboot</code>), signature check, eMMC write, and SHA-256 readback verification with zero host drivers or third-party flashing tools required.</p>`,
        visual: {
          id: "bootFlashFlow",
          caption: "Figure 3 — Four-stage USB Boot flashing sequence from boot-ROM entry through verified HeliOS boot.",
        },
      },
      {
        id: "entering-boot-mode",
        heading: "Entering USB Boot Mode (Two Methods)",
        html: `
<div class="pd-grid">
  <div class="pd-card"><h4>Buttonless (Board Already Running) <span class="pd-tag">Recommended</span></h4><p>Connect USB-C and run <code>atlas usb-boot &lt;board-id&gt;</code> (or click <em>Enter USB Boot</em> in Atlas). The board reboots straight into Boot ROM without opening the enclosure.</p></div>
  <div class="pd-card"><h4>Hardware BOOT Button (Blank / Recovery) <span class="pd-tag">Always Works</span></h4><p>Unplug power, hold the recessed <strong>BOOT</strong> button on the Raze PCB, plug USB-C into your laptop, wait 2 seconds, then release BOOT. Atlas immediately lists a <em>Bootloader</em> entry in the sidebar.</p></div>
</div>
<ol class="pd-steps">
  <li><strong>Select the Bootloader device:</strong> Click the amber-dot entry under <em>Bootloaders</em> in Atlas's sidebar.</li>
  <li><strong>Choose your signed <code>.flash</code> image:</strong> Pick the official HeliOS release from the channel list or browse to a local <code>.flash</code> file. Atlas validates the cryptographic signature and SHA-256 manifest before writing a single byte.</li>
  <li><strong>Choose Fresh vs Slot Update:</strong>
    <ul>
      <li><strong>Slot Update (default):</strong> Writes the OS image while preserving your <code>/data</code> partition (camera calibrations, mount extrinsics, pipelines, and hostname).</li>
      <li><strong><code>--fresh</code> / Fresh Install:</strong> Rebuilds the A/B partition table cleanly (recommended on brand-new blank eMMC).</li>
      <li><strong><code>--wipe</code>:</strong> Erases <code>/data</code> back to factory defaults (export a <code>/data</code> backup first if you want to keep calibrations!).</li>
    </ul>
  </li>
  <li><strong>Watch the LED ring confirm:</strong> Blue blink (<code>receiving</code>) → green fill (<code>writing</code>) → yellow chase (<code>verifying</code>) → solid green (<code>done</code>) → automatic reboot into HeliOS.</li>
</ol>`,
        code: {
          title: "CLI flashing, buttonless USB boot, and /data backup",
          tabs: [
            {
              lang: "bash",
              label: "Atlas CLI",
              code: `# 1. Reboot a running board straight into USB Boot Mode (no button needed)
atlas usb-boot raze-front

# 2. Flash a signed image while preserving /data (calibrations & pipelines)
atlas flash raze-front helios-raze-2026.1.0.flash

# 3. Clean factory flash (repartition + wipe /data)
atlas flash --fresh --wipe raze-front helios-raze-2026.1.0.flash

# 4. Back up and restore /data before a major migration
atlas data backup raze-front ./raze-front-data.tar.zst
atlas data restore raze-front ./raze-front-data.tar.zst`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "ota-slots",
    group: "Flashing, Boot Mode & Updates",
    title: "Over-the-Air (OTA) Updates & A/B Slots",
    lead: "Update every Raze board over robot Ethernet without unplugging a single wire — protected by trial boots and automatic hardware watchdog rollback.",
    keywords: ["ota", "slots", "a/b", "trial boot", "rollback", "watchdog", "trusted keys", "signature", "update"],
    sections: [
      {
        id: "ab-slot-architecture",
        heading: "How A/B Trial Boots & Automatic Rollback Work",
        html: `
<p>Every HeliOS board maintains two complete root OS slots (<strong>Slot A</strong> and <strong>Slot B</strong>) alongside a shared persistent <code>/data</code> volume. OTA updates never touch the currently running slot.</p>`,
        visual: {
          id: "otaRollback",
          caption: "Figure 4 — Safe A/B OTA update lifecycle with automatic watchdog rollback on boot failure.",
        },
      },
      {
        id: "ota-steps",
        heading: "Performing an OTA Update in Atlas",
        html: `
<ol class="pd-steps">
  <li>Open the board in Atlas and click the <strong>OS &amp; Slots</strong> tab.</li>
  <li>Select a signed release (or drop a local <code>.flash</code> file) and click <strong>Install to Inactive Slot</strong>.</li>
  <li>Atlas streams the image over Orion (<code>:9200</code>), verifies the signature against your trusted keys (<em>Settings → Security</em>), and writes the inactive slot in the background.</li>
  <li>Click <strong>Reboot into Trial Slot</strong>. The hardware watchdog monitors boot health; once <code>lemnosd</code> and Orion report healthy, the slot commits cleanly.</li>
  <li><strong>Instant Rollback:</strong> Need to revert to last week's image before a playoff match? Click <strong>Switch Slot</strong> in <em>OS &amp; Slots</em> — zero flashing required.</li>
</ol>
<div class="pd-callout info">
  <div class="pd-callout-title">Trusted Signing Keys</div>
  By default Atlas refuses unsigned or untrusted images (triggering the solid-orange <code>image_refused</code> ring state). Manage release channels and custom team signing keys under <em>Settings → Security &amp; Trusted Keys</em>.
</div>`,
      },
    ],
  },
  {
    id: "networking",
    group: "Flashing, Boot Mode & Updates",
    title: "Networking, Hostnames & Orion",
    lead: "Configure FRC competition static IPs, USB-NCM pit tethering, mDNS hostnames, Orion port 9200, On-Board Web UI 5800, and SystemCore SHM.",
    keywords: ["networking", "ip", "static", "dhcp", "mdns", "usb-ncm", "orion", "9200", "5800", "shm", "hostname"],
    sections: [
      {
        id: "ports-and-transports",
        heading: "Transport & Port Reference",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Service / Link</th><th>Address / Port</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><strong>Orion Control &amp; Data</strong></td><td>TCP/UDP <code>:9200</code></td><td>Primary Atlas, PDLib, and multi-board peer transport (auto-discovered via mDNS).</td></tr>
      <tr><td><strong>On-Board Atlas Web UI</strong></td><td>HTTP <code>:5800</code></td><td>Full browser-accessible Atlas cockpit served directly by every HeliOS board.</td></tr>
      <tr><td><strong>MJPEG Camera Streams</strong></td><td>HTTP <code>:5801+</code> / <code>:5800</code></td><td>Hardware-encoded preview streams auto-registered into NT4 <code>/CameraPublisher</code>.</td></tr>
      <tr><td><strong>WPILib NT4 Broker</strong></td><td>TCP <code>:5810</code></td><td>SystemCore NT4 server (<code>10.TE.AM.2:5810</code>) or Atlas Local NT4 Server on your laptop.</td></tr>
      <tr><td><strong>USB-NCM Direct Link</strong></td><td>Link-local USB subnet</td><td>Zero-config direct laptop-to-Raze Ethernet over USB-C (no router needed in the pits).</td></tr>
      <tr><td><strong>SystemCore Local SHM</strong></td><td>POSIX Shared Memory</td><td>Sub-millisecond zero-copy transport when HeliOS services run locally on SystemCore.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "frc-ip-plan",
        heading: "Recommended FRC Competition IP & Hostname Plan",
        html: `
<p>Give every coprocessor a clear, role-based hostname in <strong>Board → Orion &amp; NT4</strong> (for example <code>raze-front</code>, <code>raze-rear</code>, <code>raze-intake</code>). On competition fields, assign static IPs in the FRC vision range (<code>10.TE.AM.11 – 10.TE.AM.19</code>) so boards never wait on DHCP leases after a field power cycle:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Device</th><th>Hostname</th><th>Static IP (Team 1234)</th><th>Subnet / Gateway</th></tr></thead>
    <tbody>
      <tr><td>SystemCore Controller</td><td><code>systemcore.local</code></td><td><code>10.12.34.2</code></td><td><code>255.255.255.0</code> / <code>10.12.34.1</code></td></tr>
      <tr><td>Front Raze (AprilTag)</td><td><code>raze-front.local</code></td><td><code>10.12.34.11</code></td><td><code>255.255.255.0</code> / <code>10.12.34.1</code></td></tr>
      <tr><td>Rear Raze (AprilTag)</td><td><code>raze-rear.local</code></td><td><code>10.12.34.12</code></td><td><code>255.255.255.0</code> / <code>10.12.34.1</code></td></tr>
      <tr><td>Intake / Stereo Raze</td><td><code>raze-stereo.local</code></td><td><code>10.12.34.13</code></td><td><code>255.255.255.0</code> / <code>10.12.34.1</code></td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
];
