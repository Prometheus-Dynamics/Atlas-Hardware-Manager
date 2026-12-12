#!/usr/bin/env python3
"""The board check: run after every install on a board, through Orion. Every item is GREEN or RED with
its evidence, and every error line found is listed with its owner, even when it is known and harmless.

  board-check.py --board <orion address> --serial <hex> --family <board id> [--state <dir>]
                 [--app http://<board>:5800] [--nt-python <python with pyntcore>] [--persist]

Items:
  mac         the USB network gadget's two MACs (device side, as the board has it; host side, as this PC sees
              it) are the Lemnos derivation from <family>:<serial> (drivers/usb-gadget derive.rs: SHA-256 of
              "lemnos-usb-ncm\\0<family>:<serial>", first 6 bytes, locally administered); every other interface
              with a MAC has a burned-in (addr_assign_type 0) unique address; each MAC equals the one this check
              recorded for this serial last time (--state), so a change across boots or installs is RED.
  units       no failed unit; no service restarted (NRestarts > 0 is listed with its owner).
  journal     every warning-or-worse line since boot, triaged by the KNOWN table below (owner, harmless or not);
              an unknown line is RED until it has an owner here. Plus the plain (info) lines of programs that print
              no priority (Styx, Daedalus, helios-api), listed when PLAIN_KNOWN names them; a fault there is RED.
  kernel      under-voltage, throttling, mmc/USB errors, I/O errors, OOM kills, ext4/erofs/verity errors.
  data        the application's data store is writable by its user; no sqlite/SQLException/read-only/
              permission denied/EACCES/EROFS line in the journal; Orion's stores under /data/orion owned right.
  mdns        this PC resolves the board's runtime name (<kernel hostname>.local) to the board's address over mDNS
              (avahi), the board's mDNS answerer is named (the owner of UDP 5353 there), every service it advertises
              is listed, and what photonvision.local resolves to (or that it does not) is stated: FRC users type
              photonvision.local:5800. On a PV slot whose Orion (orion/version's rev, since I167) carries the declared
              names (I163), the image must declare `alias photonvision` in /etc/orion/mdns.d and the board
              must hold it; held by another board that Orion names, it is a warning naming that board (IP, MAC). An
              Orion before I163, or before I167 (no rev line): evidence only. "rev unknown" (built without ORION_REV)
              or a rev the check cannot place: RED.
  supply      the board's input supply as its power monitor reads it (the board file's ina2xx device, through the
              image's lemnos-ctl), with the watts: the median of 5 idle readings, and (unless --no-load) the lowest of 6
              with SUPPLY_LOAD_CORES busy cores (stopped by PID) while the camera streams (Styx's delivered-frame
              count through Orion, read before and after the load; on an image without styx-orion-bridge, a PV slot's
              own frame counter over --app), must each be at least SUPPLY_MIN_V (5.0 V, user ruling 2026-12-01). The firmware's
              under-voltage bit missed a Raze #1 supply that sagged to 3.83 V at 0.70 A and reset the board.
              On the bench (the serial is listed in <state>/bench, one per line; user ruling 2026-12-05: the bench
              power stays as it is) the voltages, current and sag are printed the same, and the verdict is what the
              floor stands for: no under-voltage alarm (rpi_volt, sampled each second of the load, and the kernel's
              "Undervoltage detected" lines) and no reset or brown-out (the boot id) during the load.
  leds        the LED ring is dark for the whole check (`atlas leds <board> dark`, again after the settings item's
              restart) and is put back at the end, also when the check fails (user ruling 2026-12-05: on the bench the
              ring pulls the board's supply down). Where the ring's Lemnos has indicator/1 hold_ceiling (Lemnos
              12207369), Atlas holds ceiling 0 over every layer and the item shows the ring's ceiling and holder
              (0, `caller <n>`); on an older Lemnos it holds the application layer with a dark frame (indicator/1 +
              pixels/1). RED when it could not be darkened: on an older Lemnos, another caller owns the ring.
  camera      frames advancing, never processes or units alive (coordinator 2026-12-10, after Raze #2's cam0 stood dead
              for hours behind running services): the cameras as Styx, their consumer, reports them through Orion
              (action styx.list on the node, served by styx-orion-bridge beside styx-service; Styx b6296888
              crates/out/orion/src/control), asked twice CAMERA_GAP_S apart. Every listed camera must be `streaming`
              with its frame id (last_id) and its delivered-frame count gone up; the fps is measured from the frame ids.
              RED reads e.g. "lemnos:cam0-sensor: frame id 32772 → 32772 over 3.0 s (0.0 fps); state retrying, health
              failed". As evidence beside it, never the verdict (Lemnos run sheet run-d.md): each Lemnos receiver's
              counters (`lemnos-ctl call <receiver> counters`, the kernel module's count since the receiver last
              started, which survives a lemnosd restart) and the CSI interrupt line in /proc/interrupts, each read
              before and after. --camera <id> (or *) requires that camera (or any) to be listed. On an image where no
              styx-orion-bridge runs the item is not checked, with the board's reason. Read-only.
  capture     (with the restarts) the board's diagnostics capture (board.diagnostics.capture, HeliOS
              docs/diagnostics.md) before anything is restarted: fetched, checked against its hash and saved under
              <state>/captures (else beside this check's JSON report, else the working folder), each part's outcome
              listed. The board's state before the restarts, for a stall found by them.
  results     the running pipeline's results come: the newest value on the board's `detections` topic (helios-api) goes on
              changing, at least RESULTS_NEW (5) new ones with their timestamp moving. A camera's frames do not say it:
              vision can be dead behind a camera that streams (dev.1277, 2026-12-10). Not checked when the board runs no
              pipeline. Read-only.
  restart-lemnosd / restart-styx / kill-lemnosd / kill-styx  (unless --no-restarts; they change the board's state, so they run
              after every read-only item and before settings) `systemctl restart lemnosd`, then styx-service, then
              `systemctl kill -s KILL lemnosd`, then styx-service the same. After each, every camera the check's first styx.list named must give
              frames (its frame id going up between two reads made after the unit is active) within RESTART_FRAMES_S
              (15 s) of the unit being active again, and go on giving them for RESTART_STEADY_S (2 s); the time is
              printed per camera. When a pipeline was running before the first of them, its results must come again too,
              as the results item says, within the same 15 s. Else RED, naming the camera and its state. A RED that KNOWN_RESTART_RED names is
              still RED, with its known owner and fix beside it, so it is not read as a new fault. A kill-lemnosd that
              is RED restarts styx-service after it, so the board is left with its cameras.
  robot       the running tag pipeline places the robot from the tags it sees (`robot_pose`, what Atlas's field page
              draws), and every tag seen has its own pose. Not checked when no tag is in view, or when the tags in view
              do not stand as the board's field layout has them, so there is no one place to find. Read-only.
  coral       (on a board whose Orion resources include lemnos.npu:*) the Coral classifies (coordinator 2026-12-11, after
              every image from 2026-12-10 had a broken Coral: Eidos's lemnos-client predated Lemnos's core-hash change, so
              each inference failed "the NPU link to lemnosd failed" while lemnos.npu:usb:4-1 read Ready). The running
              pipeline is noted; the classifier and its labels are put in /data/models when the board lacks them
              (PUT :5800/api/models/<name>, from --ml-models, checked by SHA-256); ml-classify-live runs on the NPU on a
              streaming camera's isp0 socket. GREEN only when within CORAL_DEADLINE_S (30 s; the first result can take
              about 20 s while the model loads onto the chip) the detections carry `ml` with classes and the heatmap's
              "AI Image Classifier" node's calls rise with runs_per_sec > 0; its rate and p50 are the figure. RED with
              no `ml`, or when the run's faults keep growing: the fault's reason (`daedalus-ctl --json watch <run>
              --kinds fault --count 1`) is the evidence. The noted pipeline is put back after, also on a RED.
  addons      every add-on that is on does its job: addon.list says running with nothing refused, its own page answers
              (HTTP 200 on the board's address), each camera it holds streams and is held by it, PhotonVision's page
              lists a camera, and the NetworkTables topics it was giving values on go on giving them. Read-only.
  kill-addons (with the restarts) after the restarts above every one of those add-ons still does its job; then each
              one's units are ended with SIGKILL, one add-on at a time, and it must do its job again within ADDON_BACK_S
              (30 s) with nothing touched. So must every other add-on.
  addons-boot (with settings' restart) every add-on that did its job before it does it again within ADDON_BOOT_S (90 s)
              of the board answering, with nothing touched.
  ssh         SSH into the board as root (Orion's SSH; Orion docs/comm.md, "The SSH way in"), on every address of the
              board's this PC reaches, as the security switch stands. Off: a login with no key, and one with a key
              nobody enrolled, each run a command as root. On: both are refused, and --ssh-key (an operator's key the
              board has enrolled) runs it. The switch as Lemnos keeps it and as Orion reads it must be the same. The
              other state is listed as not checked: this check never turns the switch. Read-only.
  app         the application answers on --app (HTTP 200).
  nt          (--nt-python) an NT4 server on this PC: the app connects to it and publishes /photonvision/version.
              The app's ntServerAddress is pointed at this PC for the check and put back after.
  app-version (with nt) the version the app publishes is a real one, not dev-unknown.
  app-info    the app's General page as its UI websocket sends it (scripts/board-check/pv_ws.py): Version and Image
              Version are real, Platform, GPU and CPU Throttling are named; with --camera the camera is listed and
              its frames flow (FPS > 0).
  settings    (--persist) persistence, proved by the item itself: a marker is written (the board's host name as Orion
              keeps it on /data/orion, on every image; on a PhotonVision slot also the app's hostname setting, a row in
              its photon.sqlite), the board restarts, the marker must be read back, the node's key fingerprint and the
              identity files' times must be unchanged, then the marker is removed. Without --persist it is printed as
              not checked: a first flash's fresh defaults can never make it GREEN.
  data-clean  (with settings' restart) the boot that restart made needed no journal recovery on the partition /data is
              mounted from: its kernel log has the mount, and no "recovery complete" for it. No other boot is judged:
              after a power cut the recovery is right.
The items about the PhotonVision app (the app's own store in data, app-info, nt, app-version, the app's half of settings, the
photonvision.local alias in mdns) apply to a PhotonVision slot (os.slot=photonvision-...).
On any other image they are printed as not checked, never as GREEN; `app` (HTTP 200 on --app) applies to every image.
Exit 0 when every item is GREEN, 1 otherwise, 2 when the board cannot be reached.
"""

import argparse
import hashlib
import http.client
import io
import json
import os
import re
import shlex
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
# The bench tool beside this script (orion-run/, on the pinned Orion). Build it from the Atlas tree:
#   cargo build --release --locked --manifest-path scripts/board-check/orion-run/Cargo.toml
# It lands in the build folder ($CARGO_TARGET_DIR, else the one-tree folder on the NVMe drive).
ORION_RUN = os.environ.get("ORION_RUN") or os.path.join(
    os.environ.get("CARGO_TARGET_DIR", "/mnt/nvme-wd/agy/target/atlas"), "release", "orion-run")
# Atlas's own command line (crates/tools/cli), for the LED ring: `atlas leds <board> dark` holds it dark until its
# stdin closes. Built with `cargo build --release -p atlas-cli` into the same folder.
ATLAS = os.environ.get("ATLAS") or os.path.join(
    os.environ.get("CARGO_TARGET_DIR", "/mnt/nvme-wd/agy/target/atlas"), "release", "atlas")

# Known warning-or-worse lines: (pattern, owner, verdict). verdict "harmless" keeps the item GREEN; "fault" makes it
# RED with the owner named. Every entry says why. A line matching nothing is RED: give it an owner here.
KNOWN = [
    (r"arch_timer: \[Firmware Bug\]: VHE-capable CPU without EL2 virtual timer", "kernel (bcm2712 firmware)", "harmless",
     "the Pi firmware's EL2 setup; the timer falls back, nothing uses VHE"),
    (r"dwc2 .*supply vusb_[ad] not found, using dummy regulator", "kernel dt (bcm2712 family)", "harmless",
     "the CM5's dwc2 has no regulator node; dummy is right"),
    (r"dwc2 .*dwc2_check_params: Invalid parameter g_np_tx_fifo_size", "kernel dt (bcm2712 family)", "harmless",
     "dwc2 clamps the FIFO size itself; watch with the gadget stall (raze-usb-gadget-stall)"),
    (r"brcm-pcie .*: link down", "kernel (CM5 IO board)", "harmless", "no PCIe device fitted"),
    (r"slot-init: |watchdog armed: \d+ s .*slot-init feeds it|"
     r"lemnos-slot-init \S+ \([0-9a-f]{40}\)|"
     r"the boot disk \S+ (is listed|showed up) after \d+ ms|waiting up to \d+ s for the boot disk|"
     r"the boot disk is \S+|"
     r"first boot after a flash, or the baseline is unknown: the firmware's count \d+ is the baseline; the restarts are counted from here|"
     r"the firmware's count \d+ is below the baseline \d+: a power loss reset it; the baseline is 0|"
     r"the slot's root can start lemnosd \(systemd unit enabled\)|"
     r"the data partition's grow: (not-needed|grown|grew\b.*)|"
     r"/\S+ is given to lemnos \(\d+:\d+\)|"
     r"starting slot \S+ \(.*\)|"
     r"machine id bound read-only over /etc/machine-id",
     "Lemnos slot-init", "harmless",
     "slot-init logs its boot steps and the watchdog it arms at notice/warning"),
    (r"lemnos: loading out-of-tree module taints kernel", "Lemnos module", "harmless", "the lemnos module is out of tree by design"),
    (r"50-udev-default\.rules:\d+ Unknown group 'clock'", "Atlas raze-base (Buildroot users)", "harmless",
     "systemd's default rules name group clock, which the image does not create"),
    (r"lemnos0: Found matching \.network file, based on potentially unpredictable interface name", "Atlas lemnos0-addressing",
     "harmless", "lemnos0 is named by the gadget (ifname=lemnos%d), so the name is predictable on this board"),
    (r"platform axi:gpu: deferred probe pending", "Atlas raze kernel trim (26e1597c)", "fault",
     "vc4 never completes: raze-trim.config drops CONFIG_I2C_BRCMSTB, the HDMI DDC controller, so HDMI waits forever"),
    (r"photonstyx: cannot list cameras: control socket /run/styx/control\.sock", "Styx/Gaia (styx camera service)", "fault",
     "no styx camera service in the image: no camera in the app"),
    (r"Cannot check hostname and camera names, MAC address is not set|Error getting MAC address|NetworkUtils\.getMacAddress",
     "Styx (PhotonVision NetworkUtils)", "fault",
     "getMacAddress passes the NT server's IP to NetworkInterface.getByInetAddress (null for a remote address): duplicate"
     " hostname/camera checks never run"),
    (r"sun\.misc\.Unsafe::|consider reporting this to the maintainers of class us\.hebi|terminally deprecated method in sun\.misc"
     r"|restricted method in java\.lang\.System|--enable-native-access|Restricted methods will be blocked",
     "Styx (PhotonVision on JDK 25)", "harmless", "JDK deprecation warnings from bundled libraries"),
    (r"serial-getty@ttyGS0\.service: (Deactivated successfully|Scheduled restart job)", "Atlas raze-base-files (console)",
     "harmless", "the getty exits when the ACM port hangs up and is started again (never-give-up rule)"),
    # Lemnos confirmed (via HeliOS, 2026-12-09): the designed path, engine/host/tests/end_across_restart.rs
    # (a_hold_taken_up_as_it_was_goes_on_and_ends_when_its_holder_goes). Its "dropped" sibling is the one that means trouble.
    (r"the hold the daemon before lent is taken up: the holder's link goes on", "Lemnos (lemnosd gadget hold)", "harmless",
     "lemnosd restarted and took back its lent gadget hold"),
    (r"the hold the daemon before lent is dropped", "Lemnos (lemnosd gadget hold)", "fault",
     "lemnosd restarted and could not take back the gadget hold it lent: the holder's link was cut"),
    # HeliOS, 2026-12-10: an add-on over the memory its package allows is killed by its own limit, as designed. These
    # lines do not say whose limit it was; the kernel item reads that, and stays RED for any but an add-on's.
    (r"invoked oom-killer: |Memory cgroup out of memory: Killed process ", "the kernel item", "harmless",
     "the kernel item says whose memory limit it was"),
    (r"^helios-addon@\S+: (A process of this unit has been killed by the OOM killer|Failed with result 'oom-kill')",
     "the add-on", "harmless", "the add-on went over its own memory limit"),
]

# Plain lines of programs that print no journal priority (they land at info): Styx, Daedalus and helios-api on a
# HeliOS image. The journal item reads them besides the warning-or-worse lines; only the lines below are listed,
# first match wins (the harmless lines come first). From HeliOS's reading of the three programs' code, relayed by
# the coordinator 2026-12-05 for helios-raze at HeliOS 7733942c.
PLAIN_KNOWN = [
    (r"styx-orion-bridge.*connect failed \(.*\); retrying in \d+ ?ms", "Styx (styx-orion-bridge)", "harmless",
     "the bridge retries until Orion answers, during boot"),
    (r"helios-api.*connection error: ", "HeliOS (helios-api)", "harmless", "a client dropped its connection"),
    (r"daedalusd.*\d+ connections did not close in time|daedalusd.*plugin \S+ was not released", "HeliOS (daedalusd)",
     "harmless", "daedalusd stopping"),
    (r"daedalusd.*\b(warn|error): ", "HeliOS (daedalusd)", "fault", "a daedalusd warning or error"),
    (r"camera \S+: isp down|mode .* did not start", "Styx (styx-service)", "fault", "a camera's ISP or mode failed"),
    (r"styx-orion-bridge.*(bridge disconnected|start failed)", "Styx (styx-orion-bridge)", "fault",
     "the bridge lost Orion or a camera start failed"),
    (r"helios-api.*(failed to bind|server error)", "HeliOS (helios-api)", "fault", "the API server could not serve"),
]
# What the board's grep keeps of the plain lines before PLAIN_KNOWN reads them (busybox grep -E).
PLAIN_PICK = "styx|daedalusd|helios-api|isp down|did not start"

# Matched in Python (not grep -i): the error codes are whole words in capitals, so "UnsafeAccess" is not EACCES,
# a mount line naming erofs is not EROFS, and ramoops is not an Oops.
KERNEL_BAD = re.compile(
    r"(?i:under-?voltage|throttl(ed|ing)|mmc\d+: .*(error|timeout|crc)|usb .*(error|fail|reset high-speed)|"
    r"out of memory|oom-kill|killed process|i/o error|EXT4-fs (error|warning)|erofs.*(error|corrupt)|"
    r"device-mapper: verity.*(corrupt|error)|hung_task)|\bBUG:|\bOops\b")
DATA_BAD = re.compile(
    r"(?i:sqlite.*(error|exception)|read-only file system|permission denied)|SQLException|\bEACCES\b|\bEROFS\b")

# Services known to restart, with owner and why that is harmless. Any other restart is RED.
KNOWN_RESTARTS = {
    "serial-getty@ttyGS0.service": ("Atlas raze-base-files (console)",
                                     "the getty exits when the PC closes the ACM port and is started again"),
}


def run(board, cmd):
    """(exit code, output) of cmd on the board through Orion's shell, as root."""
    p = subprocess.run([ORION_RUN, board, "root", cmd], capture_output=True, text=True, timeout=180)
    if p.returncode == 2:
        raise SystemExit(f"board-check: the board cannot be reached through Orion: {p.stderr.strip()}")
    out = p.stdout
    m = re.search(r"\[exit (\d+)\]\s*$", out)
    return (int(m[1]) if m else 255), out[: m.start()] if m else out


# The PhotonVision product's slots, by the slot id on the kernel command line (os.slot=). The items about the
# PhotonVision app (its data store, its websocket, NT, its settings, the photonvision.local alias) apply to those slots.
# On any other image they are listed as not checked.
PV_SLOT_PREFIX = "photonvision-"


def board_slot(board):
    """The running slot's id, from the kernel command line; None when it names none."""
    _rc, out = run(board, "cat /proc/cmdline")
    m = re.search(r"\bos\.slot=(\S+)", out)
    return m[1] if m else None


def is_pv_slot(slot):
    return slot is not None and slot.startswith(PV_SLOT_PREFIX)


# Styx's cameras through Orion: the action `styx.list` on the node (no arguments; the reply is JSON,
# {"cameras":[{id, resource, state, owner, health, frames, last_id, requested_milli, achieved_milli, measured_milli,
# last_error}], "copies":[...]}), served by the styx-orion-bridge binary beside styx-service (Styx b6296888
# crates/out/orion/src/control, sent by the coordinator 2026-12-04). `frames` counts frames delivered since the service
# started; `measured_milli` is fps x 1000. The action's own failure codes:
STYX_CODES = {1: "not found", 4: "invalid", 6: "stopped", 7: "styx-service unreachable", 110: "timeout"}
STYX_BRIDGE = "styx-orion-bridge"
# The two reads of the camera item are this far apart: 12 status refreshes of the bridge (every 250 ms).
CAMERA_GAP_S = 3.0


# Each board's cameras as the check's first styx.list named them: what every later item expects back.
FIRST_CAMERAS = {}

# A camera nobody reads closes after 5 s and opens again on its first reader; styx.list says `idle` for it (Styx
# f5c02a74, close_unread_after_ms = 5000, HeliOS 2026-12-11). Idle is healthy, and has no frames to count: so the check
# reads each camera while it counts, by watching its preview topic (a preview viewer is a reader, as Styx counts one).
# A camera is given this long to stream after its reader starts.
READ_OPEN_S = 10.0
# A watch runs at most this long; the check ends it when it is done counting.
READ_HOLD_S = 900


class Readers:
    """Watches each camera's preview topic while the check counts its frames (`with Readers(board, cameras):`). `keep()`
    starts the watch again of a camera whose watch ended (its publisher went away, as in a restart of Styx). Only the
    processes it started are ended."""

    def __init__(self, board, cameras, popen=subprocess.Popen):
        self.board, self.popen = board, popen
        self.topics = {c["id"]: c.get("preview_topic") for c in cameras}
        self.procs = {}

    def keep(self):
        for cid, topic in self.topics.items():
            proc = self.procs.get(cid)
            if topic and (proc is None or proc.poll() is not None):
                self.procs[cid] = self.popen([ORION_RUN, self.board, "--watch", topic, str(READ_HOLD_S)],
                                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return self

    def unread(self):
        """The cameras it cannot read: those Styx gives no preview topic."""
        return sorted(cid for cid, topic in self.topics.items() if not topic)

    def __enter__(self):
        return self.keep()

    def __exit__(self, *_exc):
        for proc in self.procs.values():
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
        return False


def read_open(list_cameras, readers, bound_s=READ_OPEN_S, sleep=time.sleep, clock=time.monotonic):
    """Waits until no camera it reads is idle, or `bound_s`: (cameras as last read, seconds it took, why if the list
    could not be read)."""
    t0 = clock()
    while True:
        cameras, why = list_cameras()
        read = set(readers.topics) - set(readers.unread())
        if cameras is not None and not any(c.get("state") == "idle" for c in cameras if c["id"] in read):
            return cameras, clock() - t0, None
        if clock() - t0 >= bound_s:
            return cameras, clock() - t0, why
        readers.keep()
        sleep(0.5)


def styx_list(board):
    """(cameras, None) as styx.list answers, or (None, why) when it did not succeed."""
    p = subprocess.run([ORION_RUN, board, "--call", "styx.list"], capture_output=True, text=True, timeout=120)
    if p.returncode == 2:
        raise SystemExit(f"board-check: the board cannot be reached through Orion: {p.stderr.strip()}")
    m = re.search(r"\n?\[outcome (\w+) code (\d+)\]\s*$", p.stdout)
    if p.returncode != 0 or not m:
        code = int(m[2]) if m else 0
        meaning = f" (code {code}: {STYX_CODES.get(code, 'not one of Styx codes')})" if code else ""
        return None, (p.stderr.strip() or p.stdout.strip() or f"exit {p.returncode}") + meaning
    try:
        doc = json.loads(p.stdout[: m.start()])
        cameras = doc["cameras"]
        assert isinstance(cameras, list) and all(isinstance(c, dict) and "id" in c for c in cameras)
    except (ValueError, KeyError, TypeError, AssertionError):
        return None, f"styx.list's reply is not the documented JSON: {p.stdout[:160]!r}"
    FIRST_CAMERAS.setdefault(board, cameras)
    return cameras, None


def camera_progress(before, after, seconds, unread=()):
    """Per camera id of `after`: (ok, text, gained). ok: streaming, with its frame id (last_id) and its delivered-frame
    count both gone up since `seconds` earlier: frames advancing, as the consumer sees them. A camera in `unread` (the
    check could not read it) that is idle is ok: nobody reads it."""
    was = {c["id"]: c for c in before}
    result = {}
    for cam in after:
        state, frames, last = cam.get("state"), cam.get("frames"), cam.get("last_id")
        prior = was.get(cam["id"], {})
        earlier, earlier_id = prior.get("frames"), prior.get("last_id")
        gained = frames - earlier if isinstance(frames, int) and isinstance(earlier, int) else None
        moved = last - earlier_id if isinstance(last, int) and isinstance(earlier_id, int) else None
        ok = state == "streaming" and gained is not None and gained > 0 and moved is not None and moved > 0
        if state == "idle" and cam["id"] in unread:
            # Nobody reads it, and the check cannot (Styx gives it no preview topic): idle is its healthy state.
            ok = True
        if moved is not None:
            text = (f"{cam['id']}: frame id {earlier_id} → {last} over {seconds:.1f} s ({max(moved, 0) / seconds:.1f} fps)"
                    f"; state {state}")
        else:
            text = f"{cam['id']}: state {state}"
            text += ", not listed in the first read" if cam["id"] not in was else ", no frame id"
        if cam.get("health"):
            text += f", health {cam.get('health')}"
        if gained is not None:
            text += f"; {gained} frames delivered"
        if isinstance(cam.get("measured_milli"), (int, float)):
            text += f"; Styx measures {cam['measured_milli'] / 1000:.1f} fps"
        if cam.get("last_error"):
            text += f", last error {str(cam['last_error'])[:120]!r}"
        if state == "idle":
            text += (", nobody reads it and the check cannot (no preview topic): idle, healthy" if ok
                     else ", idle while the check read it")
        if not ok:
            text += " (owner Styx)"
        result[cam["id"]] = (ok, text, gained)
    return result


def styx_bridge_runs(board):
    rc, _out = run(board, f"pidof {STYX_BRIDGE}")
    return rc == 0


# Lemnos's own reads, beside the consumer's (run sheet run-d.md): each receiver's counters and the CSI interrupt line.
# Evidence only: a receiver's count is the kernel module's since its last start and survives a lemnosd restart, so it
# can move while no consumer gets a frame.
CSI_IRQ = "lemnos-rp1-csi2"


def lemnos_frame_evidence(board):
    """{name: text} of each Lemnos receiver's counters and the CSI interrupt count, read now."""
    _rc, out = run(board, "for d in $(lemnos-ctl list | awk '$1 ~ /-receiver$/ {print $1}'); do "
                          "echo \"@@ $d\"; lemnos-ctl call $d counters 2>&1 | head -n 2; done; "
                          f"echo \"@@ irq\"; grep {CSI_IRQ} /proc/interrupts")
    got, name = {}, None
    for line in out.splitlines():
        if line.startswith("@@ "):
            name = line[3:].strip()
            got[name] = ""
        elif name is not None:
            got[name] = (got[name] + " " + line.strip()).strip()
    irq = got.pop("irq", "")
    counts = [int(f) for f in irq.split()[1:] if f.isdigit()]
    if irq:
        got[f"{CSI_IRQ} interrupts"] = str(sum(counts))
    return got


def frame_evidence_lines(before, after):
    lines = []
    for name in sorted(set(before) | set(after)):
        lines.append(f"evidence (Lemnos, not the verdict) {name}: {before.get(name, '-')} → {after.get(name, '-')}")
    return lines


def check_camera(rep, board, want):
    """The general camera item. Returns whether Styx answers through Orion on this image."""
    evidence_before = lemnos_frame_evidence(board)
    first, why = styx_list(board)
    if first is None:
        if styx_bridge_runs(board):
            rep.add("camera", False, [f"{STYX_BRIDGE} runs, but styx.list did not succeed: {why} (owner Styx)"])
            return True
        rep.skip("camera", f"no {STYX_BRIDGE} runs on this image (styx.list: {why})")
        return False
    with Readers(board, first) as readers:
        first, opened, why = read_open(lambda: styx_list(board), readers)
        if first is None:
            rep.add("camera", False, [f"styx.list did not succeed while the check read the cameras: {why} (owner Styx)"])
            return True
        t0 = time.monotonic()
        time.sleep(CAMERA_GAP_S)
        second, why = styx_list(board)
        seconds = time.monotonic() - t0
    if second is None:
        rep.add("camera", False, [f"the second styx.list did not succeed: {why} (owner Styx)"])
        return True
    progress = camera_progress(first, second, seconds, readers.unread())
    if not progress and not want:
        rep.skip("camera", "styx.list names no camera, and no --camera asks for one")
        return True
    lines = [f"read by watching each camera's preview; counted {opened:.1f} s after the reads began"]
    lines += [text for _ok, text, _gained in progress.values()]
    lines += frame_evidence_lines(evidence_before, lemnos_frame_evidence(board))
    ok = all(good for good, _text, _gained in progress.values())
    if want:
        listed = bool(progress) if want == "*" else want in progress
        ok &= listed
        if not listed:
            lines.append(f"--camera {want}: not listed (listed: {sorted(progress) or 'none'})")
    rep.add("camera", ok, lines)
    return True


RESTART_ITEMS = ("capture", "restart-lemnosd", "restart-styx", "kill-lemnosd", "kill-styx", "kill-addons")
# A restart's frames must come back within this of the unit being active again (coordinator 2026-12-10).
RESTART_FRAMES_S = 15.0
# How often styx.list is read while frames are waited for after a restart.
RESTART_POLL_S = 0.5
# Frames that came back must go on coming this long. A camera can give its last frames from before the stop after its
# unit is active again (Raze #2, 2026-12-10: cam0's stream ended after a check that had already passed it).
RESTART_STEADY_S = 2.0
# A restart item's RED that is a known fault, with its owner and fix: still RED, named so it is not read as new.
# Each entry says when it goes: drop it when the fix is in the image. Empty of the clean restarts since dev.1271.
KNOWN_RESTART_RED = {
    "restart-lemnosd": ("Lemnos", "about 1 clean restart in 21 leaves a camera retrying until styx-service restarts "
                        "(HeliOS 2026-12-10, dev.1271), so one GREEN does not prove it gone; Lemnos a19ada09"),
    "kill-lemnosd": ("Lemnos", "a lemnosd ended by SIGKILL leaves its cameras retrying until styx-service restarts "
                     "(HeliOS 2026-12-10, dev.1271); Lemnos a19ada09"),
}


def unit_pid(board, unit):
    """The unit's main process when the unit is active, else 0."""
    rc, out = run(board, f"systemctl is-active {unit} && systemctl show -p MainPID --value {unit}")
    last = out.strip().splitlines()[-1:]
    return int(last[0]) if rc == 0 and last and last[0].isdigit() else 0


def restart_frames(expected, poll, deadline_s):
    """Waits until every camera in `expected` (ids) gives frames and goes on giving them for RESTART_STEADY_S.
    `poll()` gives (cameras, seconds since the unit was active) or (None, seconds); every read is after that. A camera
    gives frames between two reads that both say streaming, the frame id gone up: an id that went down is a new stream,
    not a frame. Returns {id: (seconds to the read its lasting frames began at, or None, the last state read)}."""
    begun, seen, state = {cid: None for cid in expected}, {}, {cid: "not listed" for cid in expected}
    steady = {cid: False for cid in expected}
    while True:
        cameras, since = poll()
        if cameras is not None:
            listed = {c["id"]: c for c in cameras}
            for cid in expected:
                cam = listed.get(cid)
                state[cid] = cam.get("state") or "no state" if cam else "not listed"
                last = cam.get("last_id") if cam and state[cid] == "streaming" else None
                was, seen[cid] = seen.get(cid), last
                if not (isinstance(last, int) and isinstance(was, int) and last > was):
                    begun[cid], steady[cid] = None, False
                elif begun[cid] is None:
                    begun[cid] = since
                steady[cid] = begun[cid] is not None and since - begun[cid] >= RESTART_STEADY_S
        if all(steady.values()):
            break
        # Frames that began in time get their RESTART_STEADY_S; nothing else does.
        if since > deadline_s and not any(t is not None and t <= deadline_s and not steady[cid]
                                          for cid, t in begun.items()):
            break
        if since > deadline_s + 2 * RESTART_STEADY_S:
            break
    return {cid: (begun[cid] if steady[cid] and begun[cid] <= deadline_s else None, state[cid]) for cid in expected}


def restart_lines(item, unit, came, deadline_s):
    """(ok, lines) of a restart item from restart_frames' answer."""
    if not came:
        return True, [f"{unit} restarted; the check's first styx.list named no camera, so no frames were waited for"]
    lines, ok = [], True
    for cid in sorted(came):
        t, state = came[cid]
        if t is None:
            ok = False
            lines.append(f"{cid}: no lasting frames within {deadline_s:.0f} s of {unit} active; state {state} (owner Styx)")
        else:
            lines.append(f"{cid}: frames {t:.1f} s after {unit} was active again, and steady")
    if not ok and item in KNOWN_RESTART_RED:
        owner, why = KNOWN_RESTART_RED[item]
        lines.append(f"known fault, still RED: {why} (owner {owner})")
    return ok, lines


# A pipeline's results are coming when this many new ones came, none more than RESULTS_GAP_S after the last, over at
# least RESTART_STEADY_S.
RESULTS_NEW = 5
RESULTS_GAP_S = 2.0


def detections_line(line):
    """(sequence, timestamp_ns, graph) of one `orion-run --watch-whole` line of a detections topic, or None."""
    m = re.match(r"t=\S+ field=\d+ bytes=\d+ (\{.*)$", line)
    try:
        doc = json.loads(m[1]) if m else None
    except ValueError:
        return None
    if not isinstance(doc, dict) or not isinstance(doc.get("sequence"), int) or not isinstance(doc.get("timestamp_ns"), int):
        return None
    return doc["sequence"], doc["timestamp_ns"], doc.get("graph")


def results_coming(samples, deadline_s):
    """When a pipeline's results are coming, from `samples` [(seconds, sequence, timestamp_ns, graph)], oldest first:
    (seconds to the RESULTS_NEWth new one, the graph), or None. The first sample is the newest from before, which the
    topic keeps; a result is new when its sequence changed and its timestamp moved on."""
    run, last = [], None
    for at, sequence, timestamp, graph in samples:
        if last is not None and sequence != last[0] and timestamp > last[1]:
            run = run + [at] if run and at - run[-1] <= RESULTS_GAP_S else [at]
            if len(run) >= RESULTS_NEW and run[RESULTS_NEW - 1] <= deadline_s and at - run[0] >= RESTART_STEADY_S:
                return run[RESULTS_NEW - 1], graph
        last = (sequence, timestamp)
    return None


class ResultWatch:
    """The results on a board's detections topic from now on, read beside whatever else the check does."""
    def __init__(self, board, resource, since, seconds):
        import threading
        self.samples, self.refused = [], ""
        self.since, self.end = since, time.monotonic() + seconds
        self.proc = subprocess.Popen([ORION_RUN, board, "--watch-whole", f"{resource}.detections", f"{seconds:.0f}"],
                                     stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for line in self.proc.stdout:
            got = detections_line(line.rstrip("\n"))
            if got:
                self.samples.append((time.monotonic() - self.since, *got))
        self.refused = self.proc.stderr.read().strip()

    def lines(self, deadline_s):
        """(ok, line): waits until the results are coming, or until the watch has run its time."""
        while True:
            came = results_coming(list(self.samples), deadline_s)
            if came or self.proc.poll() is not None or time.monotonic() > self.end:
                break
            time.sleep(0.2)
        if self.proc.poll() is None:
            self.proc.kill()
        self.proc.wait()
        came = came or results_coming(list(self.samples), deadline_s)
        if came:
            return True, f"results: {RESULTS_NEW} new in {came[0]:.1f} s, and steady (graph {came[1]})"
        new = len({s[1:3] for s in self.samples})
        seen = f"{new} different, the last {self.samples[-1][0]:.1f} s in" if self.samples else f"none{f': {self.refused}' if self.refused else ''}"
        return False, f"results: a pipeline runs, and its results do not come within {deadline_s:.0f} s ({seen}) (owner HeliOS)"


def check_results(rep, board, family, serial):
    """The results item. Returns the resource whose results every restart must bring back, or None when no pipeline
    runs."""
    resource = helios_resource(family, serial)
    listed, why = orion_call_on(board, resource, "board.pipeline.list", {})
    if listed is None:
        rep.skip("results", f"board.pipeline.list on {resource}: {why}")
        return None
    runs = listed.get("active_runs") or ([listed["active"]] if listed.get("active") else [])
    if not runs:
        rep.skip("results", "the board runs no pipeline")
        return None
    ok, line = ResultWatch(board, resource, time.monotonic(), 10.0).lines(10.0)
    rep.add("results", ok, [f"running: {', '.join(str(r.get('graph')) for r in runs)}", line])
    return resource


# An add-on ended by SIGKILL, or a board just restarted, has this long until its add-ons do their jobs again.
ADDON_BACK_S = 30.0
ADDON_BOOT_S = 90.0
# How long an add-on's topics are listened to, and how far apart its state is read while it is waited for.
ADDON_LISTEN_S = 3
ADDON_POLL_S = 1.0


def topics_of(resources):
    """The topics `orion-run --resources` lists."""
    return re.findall(r"^\s+topic (\S+)", resources, re.M)


def new_values(watched):
    """How many values came on an `orion-run --watch` topic after the kept ones it starts with."""
    return sum(1 for t in re.findall(r"^t=([0-9.]+) ", watched, re.M) if float(t) > 0.25)


def gives_values(board, topic):
    try:
        p = subprocess.run([ORION_RUN, board, "--watch", topic, str(ADDON_LISTEN_S)], capture_output=True, text=True,
                           timeout=ADDON_LISTEN_S + 20)
    except subprocess.TimeoutExpired:
        return False
    return new_values(p.stdout) > 0


def addon_giving(board, name):
    """The topics the add-on is giving values on."""
    p = subprocess.run([ORION_RUN, board, "--resources", f"addon-{name}"], capture_output=True, text=True, timeout=30)
    return [t for t in topics_of(p.stdout) if t.startswith(f"addon-{name}.") and gives_values(board, t)]


def addon_verdict(entry, page, cameras, listed, giving, want_giving):
    """(ok, what it does or does not) for one add-on that is on: its addon.list `entry`; `page` (None: it has none of its
    own, else what its page answered, "200" when well); Styx's `cameras`; PhotonVision's `listed` cameras (None: not
    PhotonVision); the topics it is `giving` values on, and those it must be."""
    good, bad = [], []
    (good if entry.get("state") == "running" and not entry.get("why") else bad).append(
        entry.get("state", "no state") + (f": {entry['why']}" if entry.get("why") else ""))
    nt4 = entry.get("nt4") or {}
    if nt4.get("state") == "refused":
        bad.append(f"its NetworkTables rules are refused: {nt4.get('reason')}")
    if page is not None:
        (good if page == "200" else bad).append("its page answers" if page == "200" else f"its page: {page}")
    by_id = {c["id"]: c for c in cameras or []}
    for cid in entry.get("cameras", []):
        cam = by_id.get(cid, {})
        held = cam.get("claimed_by") == entry["name"] and cam.get("state") == "streaming"
        (good if held else bad).append(f"{cid} streams and is held by it" if held else
                                       f"{cid}: state {cam.get('state', 'not listed')}, held by {cam.get('claimed_by') or 'nobody'}")
    if listed is not None:
        (good if listed else bad).append(f"PhotonVision lists {', '.join(listed)}" if listed else "PhotonVision lists no camera")
    for topic in want_giving:
        (good if topic in giving else bad).append(f"{topic} gives values" if topic in giving else f"{topic} gives no new value")
    return not bad, "; ".join(bad or good)


def addons_now(board, resource, host, want):
    """{name: (ok, text)} of every add-on in `want` ({name: the topics it must be giving values on})."""
    entries, why = orion_call_on(board, resource, "addon.list", {})
    if entries is None:
        return {name: (False, f"addon.list on {resource}: {why}") for name in want}
    cameras, _why = styx_list(board)
    out = {}
    for name, giving in want.items():
        entry = next((e for e in entries if e.get("name") == name), None)
        if entry is None:
            out[name] = (False, "not installed any more")
            continue
        page = listed = None
        if entry.get("url"):
            url = re.sub(r"//[^/:]+", f"//{host}", entry["url"], count=1)
            try:
                page = str(urllib.request.urlopen(url, timeout=5).status)
            except (OSError, http.client.HTTPException) as e:
                page = f"{url}: {e}"
            if name == "photonvision" and page == "200":
                ws = pv_ws()
                port = int(re.search(r":(\d+)/?$", entry["url"])[1])
                try:
                    listed = list(ws.summary(ws.read(host, port, seconds=2))[1])
                except (OSError, ValueError):
                    listed = []
        out[name] = addon_verdict(entry, page, cameras, listed, [t for t in giving if gives_values(board, t)], giving)
    return out


def addons_back(board, resource, host, want, deadline_s, t0=None):
    """(ok, lines): waits until every add-on in `want` does its job, at most deadline_s after `t0` (now). The seconds said
    are to the end of the read that found it so, which itself listens to its topics."""
    t0 = time.monotonic() if t0 is None else t0
    waiting, lines, ok = dict(want), [], True
    while True:
        now = addons_now(board, resource, host, waiting)
        at = time.monotonic() - t0
        for name, (good, text) in now.items():
            if good:
                lines.append(f"{name}: does its job, seen {at:.0f} s after ({text})")
                del waiting[name]
        if not waiting or time.monotonic() - t0 > deadline_s:
            break
        time.sleep(ADDON_POLL_S)
    for name in waiting:
        ok = False
        lines.append(f"{name}: NOT doing its job {deadline_s:.0f} s after: {now[name][1]} (owner HeliOS)")
    return ok, lines


def check_addons(rep, board, family, serial, host):
    """The addons item. Returns {name: the topics it gives values on} of the add-ons that do their job."""
    resource = helios_resource(family, serial)
    entries, why = orion_call_on(board, resource, "addon.list", {})
    if entries is None:
        rep.skip("addons", f"addon.list on {resource}: {why}")
        return {}
    off = {e["name"]: e["state"] for e in entries if e.get("state") in ("stopped", "needs_update")}
    on = [e["name"] for e in entries if e["name"] not in off]
    if not on:
        rep.skip("addons", f"no add-on is on (installed and off: {', '.join(off) or 'none'})")
        return {}
    want = {name: addon_giving(board, name) for name in on}
    now = addons_now(board, resource, host, want)
    lines = [f"{name}: {text}" for name, (_ok, text) in now.items()] + [f"{name}: {state}, not judged" for name, state in off.items()]
    rep.add("addons", all(ok for ok, _text in now.values()), lines)
    return {name: want[name] for name, (ok, _text) in now.items() if ok}


def check_addons_killed(rep, board, family, serial, host, want):
    """kill-addons: the add-ons after the restarts, then each one's units ended by SIGKILL."""
    if not want:
        rep.skip("kill-addons", "no add-on did its job before the restarts")
        return
    resource = helios_resource(family, serial)
    ok, lines = addons_back(board, resource, host, want, ADDON_BACK_S)
    lines = [f"the restarts above: {line}" for line in lines]
    for name in want:
        _rc, out = run(board, f"systemctl list-units 'helios-addon@{name}_*' --no-legend --plain")
        units = re.findall(r"^(helios-addon@\S+\.service)", out, re.M)
        before, t0 = {u: unit_pid(board, u) for u in units}, time.monotonic()
        rc, out = run(board, f"systemctl kill -s KILL {' '.join(units)}") if units else (1, "no unit of it runs")
        if rc != 0:
            ok = False
            lines.append(f"{name}: could not be ended: {out.strip()[-200:]}")
            continue
        while any(unit_pid(board, u) in (0, before[u]) for u in units) and time.monotonic() - t0 < ADDON_BACK_S:
            time.sleep(ADDON_POLL_S)
        back, said = addons_back(board, resource, host, want, ADDON_BACK_S, t0)
        ok &= back
        lines += [f"{name} ended: {line}" for line in said]
    rep.add("kill-addons", ok, lines)


def check_addons_boot(rep, board, family, serial, host, want):
    if not want:
        rep.skip("addons-boot", "no add-on did its job before the restart")
        return
    rep.add("addons-boot", *addons_back(board, helios_resource(family, serial), host, want, ADDON_BOOT_S))


def robot_verdict(results):
    """(ok or None: not checked, what was seen) of a tag pipeline's `results`, newest last."""
    seen = [r for r in results if r.get("detections")]
    if not seen:
        return None, "no tag in view"
    ids = lambda r, of: {t.get("id") for t in r.get(of) or []}
    for r in seen:
        missing = ids(r, "detections") - ids(r, "poses")
        if missing:
            return False, f"tags {sorted(missing)} are seen and have no pose (owner Eidos)"
    last = next((r for r in reversed(seen) if (r.get("robot_pose") or {}).get("valid")), seen[-1])
    tags, pose = sorted(ids(last, "detections")), last.get("robot_pose")
    if not isinstance(pose, dict):
        return False, f"tags {tags} are seen, and the result has no robot_pose at all (owner HeliOS)"
    if pose.get("valid"):
        return True, f"the robot is placed from tags {pose.get('inlier_ids') or tags} ({pose.get('source') or 'vision'})"
    if len(tags) == 1:
        return False, f"tag {tags[0]} is seen, and the robot is not placed: {pose.get('source') or pose.get('status')} (owner Eidos)"
    return None, (f"tags {tags} are seen, each with its pose, and no one place fits them all ({pose.get('source') or pose.get('status')}): "
                  "they do not stand as the board's field layout has them")


def check_robot(rep, board, resource):
    """The robot item, on the resource whose pipeline runs (None: none does)."""
    if resource is None:
        rep.skip("robot", "the board runs no pipeline")
        return
    results = []
    for _ in range(8):
        got, why = orion_call_on(board, resource, "board.pipeline.detections", {})
        if got is None:
            rep.add("robot", False, [f"board.pipeline.detections on {resource}: {why} (owner HeliOS)"])
            return
        results.append(got)
        time.sleep(0.2)
    ok, text = robot_verdict(results)
    if ok is None:
        rep.skip("robot", text)
    else:
        rep.add("robot", ok, [text])


# The coral item: the classifier HeliOS's bench runs on the Coral (Coral's MobileNet v1 0.5 160, compiled for the Edge
# TPU) and its labels, by name, size and SHA-256 (HeliOS 2026-12-11); the preset that runs it; the heatmap row it
# times; how long a first result may take (the model loads onto the chip in about 20 s).
CORAL_MODEL = ("mobilenet_v1_0.5_160_quant_edgetpu.tflite", 1_743_534,
               "e8fc376452b2134637da71016e3d22a6013550bf40d032854c2cb5699da7c16e")
CORAL_LABELS = ("imagenet_labels.txt", 21_686, "b8aaeb5630c62626a7d124a05c0e14230a7ffdd2136a31d0190a4fb71c1d82f1")
CORAL_PRESET = "ml-classify-live"
CORAL_NODE = "AI Image Classifier"
CORAL_DEADLINE_S = 30.0
CORAL_POLL_S = 1.0
# The settings of a running pipeline that activate takes back (board.pipeline.list's active entry).
RESTORE_KEYS = ("cameras", "family", "tracked", "pyramid_level", "tag_size_m", "model_path", "labels_path", "confidence",
                "top_k", "accelerator")


def npu_resources(listing):
    """The lemnos.npu:* resources `orion-run --resources lemnos.npu` lists."""
    return re.findall(r"^(lemnos\.npu:\S+)\s", listing, re.M)


def restore_args(runs):
    """board.pipeline.activate's arguments that put back `runs` (board.pipeline.list's active_runs), the first alone and
    the rest beside it."""
    out = []
    for i, r in enumerate(runs):
        args = {"name": r["graph"]}
        args.update({k: r[k] for k in RESTORE_KEYS if r.get(k) is not None})
        if i:
            args["additive"] = True
        out.append(args)
    return out


def classifier_row(heatmap):
    """The heatmap row of the classifier node, or None."""
    return next((r for r in heatmap or [] if r.get("node_id") == CORAL_NODE or CORAL_NODE in (r.get("nodes") or [])),
                None)


def coral_verdict(samples):
    """(ok, line) over `samples`, each (seconds since activate, the detections' `ml`, the classifier's heatmap row or
    None, the run's fault count or None), oldest first."""
    classed = [s for s in samples if isinstance(s[1], dict) and s[1].get("classes")]
    rows = [(t, row) for t, _ml, row, _f in samples if row]
    faults = [(t, f) for t, _ml, _row, f in samples if isinstance(f, int)]
    growing = len(faults) >= 3 and faults[-1][1] > faults[-2][1] > faults[0][1]
    rising = any(b["calls"] > a["calls"] for (_t, a), (_u, b) in zip(rows, rows[1:]))
    last = rows[-1][1] if rows else None
    if classed and rising and last and last.get("runs_per_sec", 0) > 0 and not growing:
        top = classed[-1][1]["classes"][0]
        label = top.get("label", top.get("name", "?")) if isinstance(top, dict) else top
        return True, (f"classes from {classed[0][0]:.1f} s ({label} first); {CORAL_NODE}: {last['runs_per_sec']:.1f} runs/s, "
                      f"p50 {last.get('p50_us', 0) / 1000:.1f} ms, {last['calls']} calls")
    why = []
    if not classed:
        why.append(f"no `ml` with classes in {samples[-1][0]:.0f} s" if samples else "no detections read")
    if not rising:
        why.append(f"{CORAL_NODE}'s calls do not rise" if rows else f"no {CORAL_NODE} row in the heatmap")
    elif last and not last.get("runs_per_sec", 0) > 0:
        why.append(f"{CORAL_NODE} runs 0/s")
    if growing:
        why.append(f"the run's faults keep growing ({faults[0][1]} → {faults[-1][1]})")
    return False, "; ".join(why)


def board_models(host):
    """The names the board's /api/models lists, or None with why."""
    try:
        _status, body = http(f"http://{host}:5800/api/models")
        return {m["name"] for m in json.loads(body).get("models", [])}, None
    except (OSError, ValueError, KeyError) as e:
        return None, f"GET /api/models: {e}"


def put_model(host, folder, spec):
    """Puts the file `spec` names from `folder` on the board; None, or why it could not."""
    name, size, want = spec
    path = os.path.join(folder, name) if folder else None
    if not path or not os.path.isfile(path):
        return f"{name} is not on the board, and not in --ml-models ({folder or 'not given'})"
    data = open(path, "rb").read()
    got = hashlib.sha256(data).hexdigest()
    if len(data) != size or got != want:
        return f"{path} is not the classifier HeliOS names ({len(data)} B, SHA-256 {got[:8]}…; want {size} B, {want[:8]}…)"
    req = urllib.request.Request(f"http://{host}:5800/api/models/{name}", data=data, method="PUT",
                                 headers={"Content-Type": "application/octet-stream"})
    try:
        with urllib.request.urlopen(req, timeout=60) as r:
            return None if r.status in (200, 201, 204) else f"PUT /api/models/{name}: HTTP {r.status}"
    except OSError as e:
        return f"PUT /api/models/{name}: {e}"


def check_coral(rep, board, family, serial, host, folder):
    """The coral item: the classifier runs on the board's NPU, then the pipeline that ran before is put back."""
    p = subprocess.run([ORION_RUN, board, "--resources", "lemnos.npu"], capture_output=True, text=True, timeout=60)
    npus = npu_resources(p.stdout)
    if not npus:
        rep.skip("coral", "the board's Orion lists no lemnos.npu resource")
        return
    resource = helios_resource(family, serial)
    lines = [f"NPU: {', '.join(npus)}"]
    listed, why = orion_call_on(board, resource, "board.pipeline.list", {})
    if listed is None:
        rep.add("coral", False, lines + [f"board.pipeline.list on {resource}: {why} (owner HeliOS)"])
        return
    before = listed.get("active_runs") or ([listed["active"]] if listed.get("active") else [])
    lines.append(f"running before: {', '.join(str(r.get('graph')) for r in before) or 'none'}")
    have, why = board_models(host)
    if have is None:
        rep.add("coral", False, lines + [f"{why} (owner HeliOS)"])
        return
    for spec in (CORAL_MODEL, CORAL_LABELS):
        if spec[0] not in have:
            fault = put_model(host, folder, spec)
            if fault:
                rep.add("coral", False, lines + [fault])
                return
            lines.append(f"put {spec[0]} in /data/models")
    cameras, why = styx_list(board)
    socket = next((c.get("isp0_socket") for c in cameras or [] if c.get("state") == "streaming" and c.get("isp0_socket")),
                  None)
    if not socket:
        rep.add("coral", False, lines + [f"no streaming camera with an isp0 socket ({why or 'styx.list lists none'}) (owner Styx)"])
        return
    ok, run_id, started = False, None, None
    try:
        started, why = orion_call_on(board, resource, "board.pipeline.activate", {
            "name": CORAL_PRESET, "cameras": [socket], "accelerator": "npu", "model_path": CORAL_MODEL[0],
            "labels_path": CORAL_LABELS[0], "top_k": 3})
        if started is None:
            lines.append(f"activate {CORAL_PRESET}: {why} (owner HeliOS)")
            return
        run_id = started.get("run_id")
        lines.append(f"{CORAL_PRESET} run {run_id} on {socket}")
        samples, t0 = [], time.monotonic()
        while True:
            t = time.monotonic() - t0
            got, _ = orion_call_on(board, resource, "board.pipeline.detections", {"parts": "ml"})
            heat, _ = orion_call_on(board, resource, "board.pipeline.heatmap", {"name": CORAL_PRESET})
            run = (heat or {}).get("run") or {}
            samples.append((t, (got or {}).get("ml"), classifier_row((heat or {}).get("heatmap")),
                            run.get("faults") if isinstance(run.get("faults"), int) else None))
            ok, line = coral_verdict(samples)
            if ok or t >= CORAL_DEADLINE_S:
                break
            time.sleep(CORAL_POLL_S)
        lines.append(line)
        if not ok and run_id is not None:
            _rc, out = run(board, f"timeout 10 daedalus-ctl --json watch {int(run_id)} --kinds fault --count 1")
            lines.append(f"the run's fault: {out.strip()[:400] or 'none within 10 s'} (owner Eidos/Lemnos)")
        else:
            row = next(s[2] for s in reversed(samples) if s[2])
            rep.telemetry["coral"] = {"runs_per_sec": row["runs_per_sec"], "p50_us": row["p50_us"]}
    finally:
        if started is None:
            lines.append("nothing was started, so nothing is put back")
        elif before:
            for args in restore_args(before):
                back, why = orion_call_on(board, resource, "board.pipeline.activate", args)
                lines.append(f"put back {args['name']}" if back is not None else f"putting back {args['name']}: {why}")
                ok = ok and back is not None
        else:
            stopped, why = orion_call_on(board, resource, "board.pipeline.stop", {"name": CORAL_PRESET})
            lines.append("stopped it: none ran before" if stopped is not None else f"stopping {CORAL_PRESET}: {why}")
        rep.add("coral", ok, lines)


def check_restart(rep, board, item, unit, how="systemctl restart", results=None):
    """restart-<unit>: end it (`how`), then every camera of the check's first styx.list must give frames again within
    RESTART_FRAMES_S of the unit being active, and go on giving them; so must the pipeline's results on the resource
    `results` (None: no pipeline ran before the restarts). False when they did not."""
    if board not in FIRST_CAMERAS:
        rep.add(item, False, ["styx.list has not succeeded yet, so which cameras must come back is not known (owner Styx)"])
        return True
    # Each camera is read from before the restart to its verdict: an unread camera is idle and gives no frames.
    with Readers(board, FIRST_CAMERAS[board]) as readers:
        return restart_read(rep, board, item, unit, how, results, readers)


def restart_read(rep, board, item, unit, how, results, readers):
    """check_restart's body, while `readers` read each camera."""
    pid = unit_pid(board, unit)
    rc, out = run(board, f"{how} {unit}")
    if rc != 0:
        rep.add(item, False, [f"{how} {unit} failed (exit {rc}): {out.strip()[-300:]}"])
        return False
    t0 = time.monotonic()
    while unit_pid(board, unit) in (0, pid):
        if time.monotonic() - t0 > RESTART_FRAMES_S:
            rep.add(item, False, [f"{unit} was not active again within {RESTART_FRAMES_S:.0f} s of {how}"])
            return False
        time.sleep(RESTART_POLL_S)
    active = time.monotonic()
    watch = ResultWatch(board, results, active, RESTART_FRAMES_S + 2 * RESTART_STEADY_S) if results else None

    failed = []

    def poll():
        time.sleep(RESTART_POLL_S)
        # A watch ends when its publisher goes (Styx's bridge restarted): watch again, so the camera is read.
        readers.keep()
        cameras, why = styx_list(board)
        if cameras is None:
            failed.append(why)
        return cameras, time.monotonic() - active

    came = restart_frames([c["id"] for c in FIRST_CAMERAS.get(board, [])], poll, RESTART_FRAMES_S)
    ok, lines = restart_lines(item, unit, came, RESTART_FRAMES_S)
    lines.insert(0, f"{unit} active again {active - t0:.1f} s after {how}")
    if failed:
        # Not the frames' verdict: Styx could not be asked (e.g. Orion refusing its actions), named apart from no frames.
        lines.append(f"styx.list did not succeed {len(failed)} times after the restart, last: {failed[-1]} (owner Styx)")
    if watch:
        coming, line = watch.lines(RESTART_FRAMES_S)
        ok &= coming
        lines.append(line)
    else:
        lines.append("results: not checked, no pipeline ran before the restarts")
    rep.add(item, ok, lines)
    return ok


def helios_resource(family, serial):
    """helios-api's resource on the board, as it names it (Atlas apps/desktop helios.rs resource_name)."""
    name = "helios-" + "".join(c if (c.isascii() and c.isalnum()) or c in "._-" else "-" for c in f"{family}:{serial}")
    return name[:48]


def orion_call_on(board, resource, action, args):
    """(answer JSON, None) of `action` on `resource`, or (None, why)."""
    p = subprocess.run([ORION_RUN, board, "--call-on", resource, action, json.dumps(args)],
                       capture_output=True, text=True, timeout=120)
    if p.returncode == 2:
        raise SystemExit(f"board-check: the board cannot be reached through Orion: {p.stderr.strip()}")
    m = re.search(r"\n?\[outcome (\w+) code (\d+)\]\s*$", p.stdout)
    if p.returncode != 0 or not m:
        return None, p.stderr.strip() or p.stdout.strip() or f"exit {p.returncode}"
    try:
        return json.loads(p.stdout[: m.start()]), None
    except ValueError:
        return None, f"{action}'s answer is not JSON: {p.stdout[:160]!r}"


def check_capture(rep, board, family, serial, folder):
    """The board's diagnostics capture, taken before the restarts: fetched whole, its hash checked, saved."""
    import base64
    resource = helios_resource(family, serial)
    made, why = orion_call_on(board, resource, "board.diagnostics.capture", {})
    if made is None:
        rep.add("capture", False, [f"board.diagnostics.capture on {resource}: {why} (owner HeliOS)"])
        return
    name, size, want = made.get("name"), made.get("bytes"), made.get("sha256")
    whole = bytearray()
    while len(whole) < size:
        piece, why = orion_call_on(board, resource, "board.diagnostics.fetch", {"name": name, "offset": len(whole)})
        if piece is None:
            rep.add("capture", False, [f"fetching {name} at {len(whole)}: {why} (owner HeliOS)"])
            return
        data = base64.b64decode(piece.get("data_base64", ""))
        if not data:
            rep.add("capture", False, [f"the board gave no bytes of {name} at {len(whole)}"])
            return
        whole += data
    got = hashlib.sha256(whole).hexdigest()
    lines = []
    ok = got == want
    if not ok:
        lines.append(f"{name} arrived changed: SHA-256 {got}, the board said {want}; not saved")
    else:
        os.makedirs(folder, exist_ok=True)
        path = os.path.join(folder, f"{serial}-{name}")
        with open(path, "wb") as f:
            f.write(whole)
        lines.append(f"saved {path} ({size} bytes, SHA-256 {got[:16]}…)")
    for part in made.get("parts", []):
        state = "kept" if part.get("ok") else ("timed out" if "within" in str(part.get("error", "")) else "failed")
        text = f"part {part.get('name')}: {state}"
        if part.get("error"):
            text += f": {part['error']}"
        lines.append(text)
    rep.add("capture", ok, lines)


def derive(family, serial):
    d = bytearray(hashlib.sha256(b"lemnos-usb-ncm\0" + f"{family}:{serial}".encode()).digest()[:6])
    d[0] = (d[0] & 0xFC) | 0x02
    fmt = lambda b: ":".join(f"{x:02x}" for x in b)
    return fmt(d[:5] + bytes([d[5] & 0xFE])), fmt(d[:5] + bytes([d[5] | 1]))


def host_side_mac(serial):
    """The MAC of this PC's network interface on the board's gadget, found by the USB device's serial."""
    for net in sorted(os.listdir("/sys/class/net")):
        dev = os.path.realpath(f"/sys/class/net/{net}/device")
        usb = os.path.dirname(dev)
        try:
            with open(os.path.join(usb, "serial")) as h:
                if h.read().strip() != serial:
                    continue
            with open(f"/sys/class/net/{net}/address") as h:
                return net, h.read().strip()
        except OSError:
            continue
    return None, None


class Report:
    def __init__(self):
        self.items = []
        self.skipped = []
        self.telemetry = {}

    def add(self, name, ok, lines):
        self.items.append((name, ok, lines))

    def skip(self, name, why):
        """An item that does not apply to this image: listed as not checked, never as GREEN."""
        self.skipped.append((name, why))

    def to_dict(self, meta=None):
        doc = {
            "format": "atlas.board-check",
            "version": 1,
            "ok": all(ok for _n, ok, _l in self.items),
            "supply_floor_v": SUPPLY_MIN_V,
            "items": [
                {"name": name, "ok": bool(ok), "lines": list(lines)}
                for name, ok, lines in self.items
            ],
            "not_checked": [{"name": name, "why": why} for name, why in self.skipped],
            "telemetry": self.telemetry,
        }
        if meta:
            doc["meta"] = meta
        assert_no_forbidden_min_keys(doc)
        return doc

    def write_json(self, path, meta=None):
        doc = self.to_dict(meta=meta)
        with open(path, "w", encoding="utf-8") as handle:
            json.dump(doc, handle, indent=2, sort_keys=True)
            handle.write("\n")

    def print(self):
        for name, ok, lines in self.items:
            print(f"{'GREEN' if ok else 'RED  '}  {name}")
            for line in lines:
                print(f"         {line}")
        for name, why in self.skipped:
            print(f"-----  {name}: not checked, {why}")
        return all(ok for _n, ok, _l in self.items)


def assert_no_forbidden_min_keys(value, path="$"):
    """Fail closed if any serialized telemetry key is `min`, `min_*`, `*_min`, or `*_min_*`."""
    if isinstance(value, dict):
        for key, inner in value.items():
            low = str(key).lower()
            if low == "min" or low.startswith("min_") or low.endswith("_min") or "_min_" in low:
                raise ValueError(f"forbidden min key at {path}.{key}")
            assert_no_forbidden_min_keys(inner, f"{path}.{key}")
    elif isinstance(value, list):
        for idx, inner in enumerate(value):
            assert_no_forbidden_min_keys(inner, f"{path}[{idx}]")


def telemetry_percentiles(samples):
    """Nearest-rank AVG / P50 / P90 / P99 / MAX summary (strictly zero `min` keys)."""
    vals = sorted(float(x) for x in samples)
    if not vals:
        return None
    n = len(vals)

    def pct(p):
        idx = max(0, min(n - 1, (n * p + 99) // 100 - 1))
        return round(vals[idx], 3)

    return {
        "count": n,
        "avg": round(sum(vals) / n, 3),
        "p50": pct(50),
        "p90": pct(90),
        "p99": pct(99),
        "max": round(vals[-1], 3),
    }


def format_percentiles(stats, unit=""):
    if not stats:
        return "none"
    suffix = f" {unit}" if unit else ""
    return (
        f"avg {stats['avg']:.2f} / p50 {stats['p50']:.2f} / p90 {stats['p90']:.2f} / "
        f"p99 {stats['p99']:.2f} / max {stats['max']:.2f}{suffix}"
    )


def triage(lines, table=None):
    """[(line, owner, verdict, why)] for each line; unknown lines get owner None."""
    out = []
    for line in lines:
        for pat, owner, verdict, why in table or KNOWN:
            if re.search(pat, line):
                out.append((line, owner, verdict, why))
                break
        else:
            out.append((line, None, "unknown", "no owner in board-check.py's KNOWN table yet"))
    return out


def check_mac(rep, board, serial, family, state):
    host_want, dev_want = derive(family, serial)
    _rc, out = run(board, 'for i in /sys/class/net/*; do echo "${i##*/} $(cat $i/address) $(cat $i/addr_assign_type)"; done')
    ifaces = {}
    for line in out.splitlines():
        parts = line.split()
        if len(parts) == 3:
            ifaces[parts[0]] = (parts[1], parts[2])
    lines, ok = [], True
    gadget = [n for n, (mac, _t) in ifaces.items() if mac == dev_want]
    if gadget:
        lines.append(f"device side {gadget[0]} {dev_want} = derive({family}:{serial}), locally administered")
    else:
        ok = False
        lines.append(f"no interface has the derived device MAC {dev_want}; the board has {ifaces}")
    net, host_mac = host_side_mac(serial)
    if host_mac == host_want:
        lines.append(f"host side (this PC's {net}) {host_mac} = derived host MAC")
    else:
        ok = False
        lines.append(f"host side: this PC's {net} has {host_mac}, the derivation says {host_want}")
    for name, (mac, kind) in sorted(ifaces.items()):
        if name == "lo" or name in gadget:
            continue
        first = int(mac.split(":")[0], 16)
        if mac == "00:00:00:00:00:00" or kind not in ("0", "3"):
            ok = False
            lines.append(f"{name} {mac} addr_assign_type {kind}: not a burned-in or set address (random per boot?)")
        else:
            lines.append(f"{name} {mac} ({'locally administered' if first & 2 else 'burned-in, vendor OUI'})")
    if state:
        os.makedirs(state, exist_ok=True)
        path = os.path.join(state, f"macs-{serial}.json")
        now = {n: m for n, (m, _k) in ifaces.items() if n != "lo"} | {"host-side": host_mac}
        if os.path.exists(path):
            with open(path) as h:
                before = json.load(h)
            changed = {k: (before[k], v) for k, v in now.items() if k in before and before[k] != v}
            if changed:
                ok = False
                lines.append(f"changed since the last check: {changed}")
            else:
                lines.append(f"same as the last check ({path})")
        with open(path, "w") as h:
            json.dump(now, h, indent=1)
    rep.add("mac", ok, lines)


def check_units(rep, board):
    _rc, failed = run(board, "systemctl --failed --no-legend --plain")
    _rc, restarts = run(
        board,
        'for u in $(systemctl list-units --type=service --all --no-legend --plain | cut -d" " -f1); do '
        'n=$(systemctl show -p NRestarts --value $u); [ "${n:-0}" != 0 ] && echo "$u $n"; done',
    )
    lines, ok = [], True
    for line in failed.strip().splitlines():
        ok = False
        lines.append(f"failed: {line}")
    for line in restarts.strip().splitlines():
        unit = line.split()[0]
        owner, why = KNOWN_RESTARTS.get(unit, (None, "no owner in board-check.py's KNOWN_RESTARTS yet"))
        ok &= owner is not None
        lines.append(f"restarted: {line} ({'HARMLESS' if owner else 'UNKNOWN'}, owner {owner}: {why})")
    if not lines:
        lines.append("no failed unit, no restarted service")
    rep.add("units", ok, lines)


def check_journal(rep, board):
    _rc, out = run(board, "journalctl -b -p warning --no-pager -o cat")
    seen, lines, ok = {}, [], True
    for line, owner, verdict, why in triage([l for l in out.splitlines() if l.strip()]):
        key = (owner, verdict, why)
        seen.setdefault(key, []).append(line)
    for (owner, verdict, why), group in sorted(seen.items(), key=lambda kv: (kv[0][1] != "fault", str(kv[0][0]))):
        if verdict != "harmless":
            ok = False
        lines.append(f"{verdict.upper():8} x{len(group):<4} owner {owner}: {group[0][:160]}  -- {why}")
    # The plain lines (PLAIN_KNOWN): "<program>: <message>" from the short-iso form, so a pattern can name the program
    # whether it is the line's identifier or the start of its message. A plain line no entry names is not listed.
    _rc, out = run(board, f"journalctl -b -p notice..info --no-pager -o short-iso | grep -E '{PLAIN_PICK}'")
    plain = {}
    for raw in out.splitlines():
        m = re.match(r"^\S+ \S+ ([^\s\[:]+)(?:\[\d+\])?: (.*)$", raw)
        line = f"{m.group(1)}: {m.group(2)}" if m else raw
        for line, owner, verdict, why in triage([line], PLAIN_KNOWN):
            if owner is not None:
                plain.setdefault((owner, verdict, why), []).append(line)
    for (owner, verdict, why), group in sorted(plain.items(), key=lambda kv: (kv[0][1] != "fault", kv[0][0])):
        if verdict != "harmless":
            ok = False
        lines.append(f"{verdict.upper():8} x{len(group):<4} owner {owner} (plain line): {group[0][:160]}  -- {why}")
    rep.add("journal", ok, lines or ["no warning-or-worse line since boot, no plain line of PLAIN_KNOWN"])


# A USB device that loads its own firmware resets once on purpose: the loader writes the firmware into the device's
# boot-ROM RAM, the device resets, and the kernel says "device firmware changed" on the same port (on a Raze, lemnosd's
# coral-loader and the Coral USB Accelerator, on every boot with one plugged in). That reset is harmless; every other
# USB reset stays RED.
USB_RESET = re.compile(r"usb (\S+): reset high-speed USB device")
# The kernel's line of an out-of-memory kill that names the limit (oom_memcg), here an add-on's own service.
ADDON_OOM = re.compile(r"oom-kill:.*oom_memcg=/system\.slice/system-helios\\x2daddon\.slice/helios-addon@([^,/]+)\.service.*[, ]pid=(\d+)")
USB_FW_CHANGED = re.compile(r"usb (\S+): device firmware changed")
FIRMWARE_RESET_WINDOW_S = 5.0
KERNEL_STAMP = re.compile(r"^\[\s*(\d+\.\d+)\]\s+\S+\s+kernel:\s?(.*)$")


def kernel_findings(out):
    """(bad lines, [(harmless line, why)]) of `journalctl -k -o short-monotonic` output."""
    entries = []
    for raw in out.splitlines():
        m = KERNEL_STAMP.match(raw)
        entries.append((float(m[1]), m[2]) if m else (None, raw))
    bad, harmless = [], []
    # An add-on killed by its own memory limit: the kernel's three lines of it (who asked, whose limit, who was killed).
    addon_oom = {}
    asked = None
    for i, (_t, line) in enumerate(entries):
        if "invoked oom-killer: " in line:
            asked = i
        elif over := ADDON_OOM.search(line):
            for j in (asked, i):
                if j is not None:
                    addon_oom[j] = over[1]
            killed = f"Memory cgroup out of memory: Killed process {over[2]} "
            j = next((j for j in range(i + 1, len(entries)) if killed in entries[j][1]), None)
            if j is not None:
                addon_oom[j] = over[1]
            asked = None
    for i, (t, line) in enumerate(entries):
        if not KERNEL_BAD.search(line):
            continue
        if i in addon_oom:
            harmless.append((line, f"the add-on {addon_oom[i]} went over its own memory limit"))
            continue
        reset = USB_RESET.search(line)
        if reset and t is not None and any(
            u is not None and 0 <= u - t <= FIRMWARE_RESET_WINDOW_S and (fw := USB_FW_CHANGED.search(later)) and fw[1] == reset[1]
            for u, later in entries[i + 1 :]
        ):
            harmless.append((line, "the device reset to load its own firmware (device firmware changed)"))
        else:
            bad.append(line)
    return bad, harmless


def check_kernel(rep, board):
    _rc, out = run(board, "journalctl -b -k --no-pager -o short-monotonic")
    bad, harmless = kernel_findings(out)
    lines = [f"kernel: {l[:200]}" for l in bad] or ["no power, thermal, storage, USB, OOM or verity error"]
    lines += [f"HARMLESS kernel: {l[:200]}  -- {why}" for l, why in harmless]
    # The firmware's under-voltage alarm (raspberrypi-hwmon, hwmon name rpi_volt): without it the search above cannot
    # see an under-voltage at all, so its absence is RED on a board whose firmware has it.
    _rc, hw = run(board, 'for h in /sys/class/hwmon/hwmon*; do [ "$(cat $h/name)" = rpi_volt ] && echo "alarm $(cat $h/in0_lcrit_alarm)"; done; '
                         'grep -qs raspberrypi,bcm2835-firmware /sys/firmware/devicetree/base/soc*/firmware/compatible && echo rpi-firmware')
    if "alarm " in hw:
        alarm = re.search(r"alarm (\d)", hw)[1]
        lines.append(f"under-voltage alarm (rpi_volt in0_lcrit_alarm, sticky): {alarm}")
        bad.append("x") if alarm != "0" else None
    elif "rpi-firmware" in hw:
        bad.append("x")
        lines.append("no under-voltage readout: the kernel has no raspberrypi-hwmon (owner Atlas kernel config)")
    rep.add("kernel", not bad, lines)


def check_data(rep, board, app_user="photonvision", app_dir="/data/app/photonvision"):
    """app_dir None: an image without that app; the shared data directories and the journal are still checked."""
    lines, ok = [], True
    cmd = "ls -ld /data/app /data/calibrations /data/orion /data/orion/node"
    if app_dir:
        cmd += f" {app_dir} 2>&1; find {app_dir} -name '*.sqlite' -exec ls -l {{}} \\;"
    else:
        cmd += " 2>&1"
        lines.append("the application's own store: not checked, this slot is not a PV product")
    _rc, out = run(board, cmd)
    want = {"/data/app": ("drwxrws---", "root", "appdata"), "/data/calibrations": ("drwxrws---", "root", "appdata"),
            "/data/orion": ("drwxr-x---", "orion-comm", "orion"), "/data/orion/node": ("drwxr-x---", "orion", "orion")}
    for line in out.splitlines():
        parts = line.split()
        if len(parts) >= 9 and parts[-1] in want:
            got = (parts[0], parts[2], parts[3])
            good = got == want[parts[-1]]
            ok &= good
            lines.append(f"{parts[-1]} {' '.join(got)}{'' if good else f' (want {want[parts[-1]]})'}")
        elif parts and parts[-1].endswith(".sqlite"):
            good = len(parts) >= 9 and parts[2] == app_user and parts[0][2] == "w"
            ok &= good
            lines.append(f"{parts[-1]} {parts[0]} {parts[2]}:{parts[3]}{'' if good else ' (not writable by ' + app_user + ')'}")
        elif "No such file" in line:
            ok = False
            lines.append(line)
    _rc, journal = run(board, "journalctl -b --no-pager -o cat")
    hits = [l for l in journal.splitlines() if DATA_BAD.search(l) and "machine id bound read-only" not in l]
    for line, owner, verdict, why in triage(hits):
        if verdict != "harmless":
            ok = False
        lines.append(f"journal: {line[:180]} (owner {owner})")
    rep.add("data", ok, lines)


# The name FRC users type. Ruled 2026-12-01: PV images answer it and advertise _http._tcp 5800, declared by the PV
# product and served by orion comm (an Orion row); on a conflict between PV boards the alias is not claimed. Until
# that lands it is evidence here; then it is GREEN/RED: it must resolve to the board when it is the only PV board.
MDNS_APP_NAME = "photonvision.local"
# The first Orion that announces the names an image declares (/etc/orion/mdns.d): I163, coordinator 2026-12-01. Before it
# the PV alias is evidence only; from it, a PV image must declare it and the board must hold it (or another PV board on
# the segment does: a warning that names it, as two PV boards on one field network is a real setup).
MDNS_DECLARED_ORION = "4b61ed28661719bb5ce7ba628352a8758e42f5af"
MDNS_DECLARED_DIR = "/etc/orion/mdns.d"
# Orion's own checkout, to tell whether the board's Orion rev (orion/version's "rev", Orion I167) contains I163.
ORION_GIT = os.environ.get("ORION_GIT", "/mnt/nvme-wd/agy/wt/orion")


def avahi(args, timeout=12):
    """(exit code, stdout) of an avahi tool on this PC; (None, why) when the tool is not installed."""
    try:
        p = subprocess.run(args, capture_output=True, text=True, timeout=timeout)
    except FileNotFoundError:
        return None, f"{args[0]} is not installed on this PC"
    except subprocess.TimeoutExpired:
        return 1, ""
    return p.returncode, p.stdout


def check_mdns(rep, board, board_host):
    lines, ok = [], True
    _rc, out = run(board, "cat /proc/sys/kernel/hostname")
    name = out.strip()
    if not name:
        rep.add("mdns", False, ["the board's kernel hostname is empty: no runtime name to advertise"])
        return
    fqdn = f"{name}.local"
    rc, out = avahi(["avahi-resolve", "-4", "-n", fqdn])
    got = out.split()[1] if rc == 0 and len(out.split()) >= 2 else None
    if rc is None:
        ok = False
        lines.append(out)
    elif got == board_host:
        lines.append(f"{fqdn} resolves to {got}, the board")
    else:
        ok = False
        lines.append(f"{fqdn} (the board's kernel hostname) does not resolve to {board_host} over mDNS: got {got or 'nothing'}")
    # The answerer: the process (by uid) holding UDP 5353 on the board; busybox has no ss or awk.
    _rc, out = run(board, "grep -h ':14E9 ' /proc/net/udp /proc/net/udp6 2>/dev/null")
    uids = sorted({f.split()[7] for f in out.splitlines() if len(f.split()) > 7})
    owners = []
    for uid in uids:
        _rc, who = run(board, f"grep -m1 '^[^:]*:[^:]*:{uid}:' /etc/passwd | cut -d: -f1; "
                              f"for p in /proc/[0-9]*; do grep -qs '^Uid:[[:space:]]*{uid}[[:space:]]' $p/status && "
                              f"tr '\\0' ' ' < $p/cmdline && echo; done")
        parts = [w for w in who.splitlines() if w.strip()]
        owners.append(f"uid {uid} ({parts[0] if parts else '?'}: {', '.join(parts[1:]) or 'no process'})")
    if owners:
        lines.append(f"the board's mDNS answerer (UDP 5353): {'; '.join(owners)}")
    else:
        ok = False
        lines.append("nothing on the board holds UDP 5353: no mDNS answerer")
    rc, out = avahi(["avahi-browse", "-a", "-r", "-t", "-p"], timeout=15)
    services = sorted({(f[4], f[8]) for f in (l.split(";") for l in (out or "").splitlines())
                       if len(f) > 8 and f[0] == "=" and f[6] == fqdn})
    if rc is not None:
        lines.append(f"services {fqdn} advertises: {', '.join(f'{t} port {p}' for t, p in services) or 'none'}")
    ok &= check_app_alias(board, board_host, lines)
    rep.add("mdns", ok, lines)


def board_orion_rev(board):
    """(the rev the board's Orion says in orion/version, why when it says none): "rev <sha>" since Orion I167. A file
    with no rev line is an Orion from before I167; "rev unknown" is an I167 Orion built without ORION_REV."""
    p = subprocess.run([ORION_RUN, board, "--fetch", "orion/version"], capture_output=True, text=True, timeout=120)
    if p.returncode != 0:
        return None, f"orion/version could not be fetched: {(p.stderr or p.stdout).strip()}"
    m = re.search(r"^rev (\S+)$", p.stdout, re.M)
    if m is None:
        return None, "orion/version has no rev line: an Orion from before I167"
    if not re.fullmatch(r"[0-9a-f]{40}", m[1]):
        return None, f"orion/version says rev {m[1]}: the image built Orion without ORION_REV (owner Gaia/Atlas image build)"
    return m[1], None


def check_app_alias(board, board_host, lines):
    """The PV alias (MDNS_APP_NAME) by the rule of 2026-12-01; returns whether it passes."""
    slot = board_slot(board)
    if not is_pv_slot(slot):
        lines.append(f"{MDNS_APP_NAME}: not checked, the slot ({slot}) is not a PV product")
        return True
    rc, out = avahi(["avahi-resolve", "-4", "-n", MDNS_APP_NAME])
    app_at = out.split()[1] if rc == 0 and len(out.split()) >= 2 else None
    said = (out if rc is None else f"resolves to {app_at}" + (" (this board)" if app_at == board_host else "")
            if app_at else "does not resolve on this network")
    rev, why = board_orion_rev(board)
    if rev is None and why.endswith("before I167"):
        lines.append(f"{MDNS_APP_NAME}: evidence only ({why}); it {said}")
        return True
    if rev is None:
        lines.append(f"{MDNS_APP_NAME}: {why}; it {said}")
        return False
    p = subprocess.run(["git", "-C", ORION_GIT, "merge-base", "--is-ancestor", MDNS_DECLARED_ORION, rev], capture_output=True)
    if p.returncode not in (0, 1):
        lines.append(f"{MDNS_APP_NAME}: the board's Orion rev {rev[:8]} is not in {ORION_GIT}; it {said}")
        return False
    if p.returncode == 1:
        lines.append(f"{MDNS_APP_NAME}: evidence only, the board's Orion {rev[:8]} predates the declared names "
                     f"({MDNS_DECLARED_ORION[:8]}); it {said}")
        return True
    short = MDNS_APP_NAME.split(".")[0]
    _rc, out = run(board, f"grep -lx 'alias {short}' {MDNS_DECLARED_DIR}/*.conf 2>/dev/null; "
                          f"ls -ld {MDNS_DECLARED_DIR} 2>&1")
    declared = [l for l in out.splitlines() if l.startswith(MDNS_DECLARED_DIR + "/")]
    if not declared:
        lines.append(f"{MDNS_APP_NAME}: the image (Orion {rev[:8]}) declares no `alias {short}` in "
                     f"{MDNS_DECLARED_DIR} (owner Gaia, the PV recipe's photonvision-mdns): "
                     + (out.strip().splitlines()[-1] if out.strip() else "nothing there"))
        return False
    _rc, log = run(board, f"journalctl -b -u orion-comm --no-pager -o cat | grep -F '{MDNS_APP_NAME}' | tail -n 3")
    if app_at == board_host:
        lines.append(f"{MDNS_APP_NAME} declared ({', '.join(declared)}) and held: it resolves to this board ({app_at})")
        return True
    if app_at and "answered by another board" in log:
        mac = subprocess.run(["ip", "neigh", "show", app_at], capture_output=True, text=True).stdout.split()
        mac = mac[mac.index("lladdr") + 1] if "lladdr" in mac else "MAC unknown"
        lines.append(f"WARNING {MDNS_APP_NAME} declared but held by another board, {app_at} ({mac}); this board "
                     f"answers at its own name (above). Orion: {log.strip().splitlines()[-1]}")
        return True
    lines.append(f"{MDNS_APP_NAME} declared ({', '.join(declared)}) but NOT held by this board: it {said}"
                 + (f"; Orion: {log.strip().splitlines()[-1]}" if log.strip() else "; Orion's log says nothing of it"))
    return False


# The supply floor (user ruling 2026-12-01): 5.0 V at the board's input monitor, idle and under load. A Raze runs
# from 5 V and up (USB included) and cuts out once its input falls below about 4.x V: Raze #1 on a weak USB feed read
# 4.35 V idle and ~4.3 V under load, its 5 V buck dropped out and the CM5 browned out under 2+ cores (the old 4.6 V idle
# floor let that pass).
SUPPLY_MIN_V = 5.0
# The load the floor must hold under: busy cores while the camera streams.
SUPPLY_LOAD_CORES = 2


def power_monitor(board):
    """The id of the board's ina2xx power monitor in lemnosd's list, or None."""
    _rc, out = run(board, "lemnos-ctl list")
    for line in out.splitlines():
        f = line.split()
        if len(f) > 1 and f[1] == "ina2xx":
            return f[0]
    return None


def supply_samples(board, dev, n, gap="1"):
    """n readings [(volts, amps)] of the power monitor, `gap` seconds apart; the current as a magnitude."""
    _rc, out = run(board, f"i=0; while [ $i -lt {n} ]; do lemnos-ctl read {dev}; echo --; i=$((i+1)); sleep {gap}; done")
    got, cur = [], {}
    for line in out.splitlines():
        m = re.match(r"(bus_voltage|current) = (-?[0-9.]+)", line.strip())
        if m:
            cur[m[1]] = float(m[2])
        elif line.strip() == "--" and "bus_voltage" in cur:
            got.append((cur["bus_voltage"], abs(cur.get("current", 0.0))))
            cur = {}
    return got


def median(xs):
    xs = sorted(xs)
    return xs[len(xs) // 2] if xs else None


def bench_serials(state):
    """The serials listed in <state>/bench (one per line, # starts a comment): the boards on the bench, whose supply is
    judged by what the floor stands for, not by the floor (user ruling 2026-12-05)."""
    if not state:
        return set()
    try:
        with open(os.path.join(state, "bench"), encoding="utf-8") as handle:
            return {line.split("#")[0].strip().lower() for line in handle if line.split("#")[0].strip()}
    except FileNotFoundError:
        return set()


def on_bench(serial, listed):
    """Whether `serial` names a listed board: the boot ROM's 8 hex digits and the SoC's 16 name the same board."""
    serial = serial.lower()
    return any(serial.endswith(s) or s.endswith(serial) for s in listed)


# The firmware's under-voltage alarm as the kernel shows it (raspberrypi-hwmon): the hwmon named rpi_volt, and the line
# the driver logs when the firmware's under-voltage bit sets.
RPI_VOLT = 'for h in /sys/class/hwmon/hwmon*; do [ "$(cat $h/name)" = rpi_volt ] && echo $h; done'
UNDERVOLTAGE_LINE = "Undervoltage detected"


def undervoltage_count(board):
    """How many times this boot's kernel log says the under-voltage bit set."""
    _rc, out = run(board, f"journalctl -b -k --no-pager -o cat | grep -c '{UNDERVOLTAGE_LINE}'")
    m = re.match(r"\s*(\d+)", out)
    return int(m[1]) if m else None


def bench_verdict(alarm_before, alarms, uv_before, uv_after, boot_before, boot_after, lost):
    """(ok, lines) for the bench: no under-voltage alarm and no reset or brown-out during the load.
    alarm_before: rpi_volt's alarm before the load ("0"/"1", None without rpi_volt); alarms: its samples during the load;
    uv_before/uv_after: the kernel's under-voltage line count; boot_*: the boot id; lost: why the load's shell ended
    early, or None."""
    lines, ok = [], True
    if alarm_before is None:
        lines.append("bench: no rpi_volt alarm on this board; the kernel's under-voltage lines and the boot id decide")
    elif "1" in alarms and alarm_before == "0":
        ok = False
        lines.append(f"bench: UNDER-VOLTAGE alarm during the load (rpi_volt in0_lcrit_alarm samples {''.join(alarms)})")
    else:
        lines.append(f"bench: rpi_volt alarm {alarm_before} before the load, samples {''.join(alarms) or 'none'} during it"
                     + (" (set before the load: the kernel's lines decide)" if alarm_before == "1" else ""))
    if uv_before is None or uv_after is None:
        if boot_before == boot_after:
            ok = False
            lines.append("bench: the kernel's under-voltage lines could not be counted")
    elif uv_after > uv_before:
        ok = False
        lines.append(f"bench: UNDER-VOLTAGE: the kernel logged '{UNDERVOLTAGE_LINE}' {uv_after - uv_before} time(s) during the load")
    else:
        lines.append(f"bench: no '{UNDERVOLTAGE_LINE}' kernel line during the load ({uv_after} this boot)")
    if boot_before is None or boot_after is None or boot_before != boot_after:
        ok = False
        lines.append(f"bench: RESET or brown-out during the load: boot id {boot_before} before, {boot_after} after"
                     + (f" ({lost})" if lost else ""))
    else:
        lines.append(f"bench: no reset during the load (boot id {boot_before} unchanged)")
    return ok, lines


def check_supply(rep, board, load=True, app=None, no_camera="no --app", styx=False, bench=False):
    dev = power_monitor(board)
    if dev is None:
        rep.add("supply", True, ["no ina2xx power monitor in lemnosd's list: nothing to read (not a fault of this board)"])
        return
    idle = supply_samples(board, dev, 5)
    if not idle:
        rep.add("supply", False, [f"{dev}: no reading from lemnos-ctl read {dev} (owner Lemnos ina2xx)"])
        return
    v0, a0 = median([v for v, _ in idle]), median([a for _, a in idle])
    idle_watts = telemetry_percentiles([v * a for v, a in idle])
    ok = v0 >= SUPPLY_MIN_V or bench
    lines = [
        f"{dev} idle: {v0:.3f} V at {a0:.3f} A = {v0 * a0:.2f} W (median of {len(idle)}; floor {SUPPLY_MIN_V} V; power {format_percentiles(idle_watts, 'W')})"
        + ("" if v0 >= SUPPLY_MIN_V else f": below the floor by {SUPPLY_MIN_V - v0:.2f} V"
           + (" (on the bench: not judged by the floor)" if bench else ", the board can brown out under load"))
    ]
    supply_telemetry = {
        "device": dev,
        "floor_v": SUPPLY_MIN_V,
        "idle_v": round(v0, 3),
        "idle_a": round(a0, 3),
        "idle_watts": idle_watts,
    }
    if not load:
        lines.append("load part skipped (--no-load)")
        rep.telemetry["supply"] = supply_telemetry
        rep.add("supply", ok, lines)
        return
    # The load: SUPPLY_LOAD_CORES busy loops on the board (stopped by PID) while the camera streams, which the app's
    # own frame counter shows (read over its websocket during the same seconds).
    fps = {}
    watcher = None
    if app:
        host, port = re.match(r"https?://([^:/]+)(?::(\d+))?", app).groups()

        def watch():
            try:
                for m in pv_ws().read(host, int(port or 80), 12.0):
                    r = m.get("updatePipelineResult") if isinstance(m, dict) else None
                    for cam, d in (r.items() if isinstance(r, dict) else ()):
                        if isinstance(d, dict) and isinstance(d.get("fps"), (int, float)):
                            fps.setdefault(cam, []).append(d["fps"])
            except OSError as e:
                fps["error"] = str(e)
        watcher = threading.Thread(target=watch)
        watcher.start()
    before, started = (styx_list(board)[0], time.monotonic()) if styx else (None, 0.0)
    # What the bench verdict reads, before the load: the alarm, the kernel's under-voltage lines, the boot id.
    _rc, hw = run(board, RPI_VOLT)
    hw = hw.strip().splitlines()[0] if hw.strip() else None
    alarm_cmd = f'echo "alarm $(cat {hw}/in0_lcrit_alarm)"; ' if hw else ""
    alarm_before = None
    if hw:
        _rc, a_out = run(board, f"cat {hw}/in0_lcrit_alarm")
        alarm_before = a_out.strip()[:1] or None
    uv_before, boot_before = undervoltage_count(board), boot_id(board)
    loops = " ".join(["sh -c 'while :; do :; done' & p=\"$p $!\";"] * SUPPLY_LOAD_CORES)
    lost = None
    try:
        _rc, out = run(board, f"p=; {loops} sleep 4; i=0; while [ $i -lt 6 ]; do lemnos-ctl read {dev}; {alarm_cmd}echo --; "
                              f"i=$((i+1)); sleep 1; done; kill $p")
    except SystemExit as gone:
        # The board went away during the load: the bench verdict says so (a reset); off the bench it is the floor's RED.
        out, lost = "", str(gone)
    if watcher:
        watcher.join()
    if styx:
        # Styx's own count of delivered frames, read before and after the load: a camera that gained frames while
        # still `streaming` at the end streamed through it.
        after, why = styx_list(board)
        seconds = time.monotonic() - started
        if before is None or after is None:
            fps["error"] = f"styx.list: {why or 'the read before the load did not succeed'}"
        else:
            for cam, (good, _text, gained) in camera_progress(before, after, seconds).items():
                if good:
                    fps[cam] = [gained / seconds]
    loaded, cur = [], {}
    for line in out.splitlines():
        m = re.match(r"(bus_voltage|current) = (-?[0-9.]+)", line.strip())
        if m:
            cur[m[1]] = float(m[2])
        elif line.strip() == "--" and "bus_voltage" in cur:
            loaded.append((cur["bus_voltage"], abs(cur.get("current", 0.0))))
            cur = {}
    # The median and percentiles: the app derives fps from frame intervals, so one burst after a stall reads in the
    # thousands; report AVG/P50/P90/P99/MAX and floor FPS (strictly zero `min` keys in JSON telemetry).
    streaming = {k: v for k, v in fps.items() if k != "error" and median(v) > 0}
    cam_fps_telemetry = {cam: telemetry_percentiles(vals) for cam, vals in streaming.items()}
    if app is None and not styx:
        camera = f"camera not checked ({no_camera})"
    elif streaming:
        camera = "camera streaming " + ", ".join(
            f"{cam}: {format_percentiles(cam_fps_telemetry[cam], 'fps')}" for cam in sorted(streaming)
        )
    else:
        ok = False
        camera = "camera NOT streaming during the load" + (f" ({fps['error']})" if "error" in fps else "") + \
                 ": the floor is not proven under the ruled load"
    alarms = re.findall(r"^alarm (\d)", out, re.M)
    bench_ok, bench_lines = True, []
    if bench:
        boot_after = boot_id(board) if lost is None else wait_for(lambda: boot_id(board), time.time() + 180, 5)
        uv_after = undervoltage_count(board) if boot_after == boot_before else None
        bench_ok, bench_lines = bench_verdict(alarm_before, alarms, uv_before, uv_after, boot_before, boot_after, lost)
        supply_telemetry.update({"bench": True, "alarm_samples": "".join(alarms)})
    if not loaded:
        rep.telemetry["supply"] = supply_telemetry
        rep.add("supply", False, lines + [f"{dev}: no reading under load" + (f" ({lost})" if lost else "")] + bench_lines)
        return
    v1, a1 = min(v for v, _ in loaded), median([a for _, a in loaded])
    load_watts = telemetry_percentiles([v * a for v, a in loaded])
    sag = (v0 - v1) / (a1 - a0) if a1 - a0 > 0.02 else None
    held = v1 >= SUPPLY_MIN_V
    ok &= bench_ok if bench else held
    supply_telemetry.update({
        "load_cores": SUPPLY_LOAD_CORES,
        "load_floor_v": round(v1, 3),
        "load_a": round(a1, 3),
        "load_watts": load_watts,
        "sag_v_per_a": round(sag, 3) if sag is not None else None,
        "camera_fps": cam_fps_telemetry,
    })
    rep.telemetry["supply"] = supply_telemetry
    lines.append(
        f"{dev} {SUPPLY_LOAD_CORES} busy cores, {camera}: floor {v1:.3f} V at {a1:.3f} A = {v1 * a1:.2f} W "
        f"(power {format_percentiles(load_watts, 'W')})"
        + (f"; sag {sag:.2f} V per A" if sag is not None else "")
        + ("" if held else f": below the floor by {SUPPLY_MIN_V - v1:.2f} V" + (" (on the bench: not judged by the floor)" if bench else ""))
    )
    rep.add("supply", ok, lines + bench_lines)


def http(url, data=None, timeout=15):
    req = urllib.request.Request(url, data=data, headers={"Content-Type": "application/json"} if data else {})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.status, r.read()


def app_network_config(app):
    _s, body = http(f"{app}/api/settings/photonvision_config.zip", timeout=30)
    with zipfile.ZipFile(io.BytesIO(body)) as z, tempfile.TemporaryDirectory() as d:
        z.extract("photon.sqlite", d)
        con = sqlite3.connect(os.path.join(d, "photon.sqlite"))
        try:
            return json.loads(dict(con.execute("select * from global"))["networkConfig"])
        finally:
            con.close()


def set_app_network_config(app, config):
    try:
        http(f"{app}/api/settings/general", json.dumps(config).encode())
    except OSError:
        pass  # the app restarts its web server on this call and drops the answer; the read-back decides
    for _ in range(30):
        try:
            if app_network_config(app) == config:
                return True
        except OSError:
            pass
        time.sleep(2)
    return False


def check_app(rep, app):
    try:
        status, _b = http(app + "/")
        rep.add("app", status == 200, [f"GET {app}/ -> {status}"])
    except OSError as e:
        rep.add("app", False, [f"GET {app}/ failed: {e}"])


def pc_address_toward(board_host):
    out = subprocess.run(["ip", "-o", "route", "get", board_host], capture_output=True, text=True).stdout
    return re.search(r" src (\S+)", out)[1]


def check_nt(rep, app, nt_python, board_host):
    pc = pc_address_toward(board_host)
    original = app_network_config(app)
    server = subprocess.Popen(
        [nt_python, "-I", "-u", "-c", NT_SERVER, "90"], stdout=subprocess.PIPE, text=True)
    lines, ok, version, flips = [], False, None, set()
    try:
        set_app_network_config(app, original | {"ntServerAddress": pc})
        for line in server.stdout:
            line = line.strip()
            if line.startswith("VERSION "):
                ok = True
                lines.append(f"the app connected to this PC's NT4 server ({pc}:5810) and published /photonvision/version = {line[8:]}")
                version = line[8:]
            elif line == "NOCAMERA":
                ok = False
                lines.append("PC -> app: no /photonvision/<camera>/driverMode topic (no camera in the app)")
            elif line.startswith(("SET ", "RESTORE ")):
                kind, cam, want, res = line.split(" ", 3)
                good = res.startswith("ok")
                flips.add(kind)
                ok &= good
                lines.append(f"PC -> app: {cam}/driverModeRequest = {want} " +
                             (f"{'set' if kind == 'SET' else 'put back'}, the app's driverMode followed in {res[3:]}"
                              if good else "-> the app's driverMode did NOT follow within 15 s"))
        if version is not None and flips != {"SET", "RESTORE"} and not any("no /photonvision/<camera>" in x for x in lines):
            ok = False
            lines.append("PC -> app: the driver-mode flip did not finish within 90 s")
        if version is None:
            ok = False
            lines.append(f"no /photonvision/version from the app on this PC's NT4 server ({pc}:5810) within 90 s")
    finally:
        server.terminate()
        restored = set_app_network_config(app, original)
        lines.append(f"ntServerAddress put back to {original['ntServerAddress']!r}: {'yes' if restored else 'NO'}")
        ok &= restored
    rep.add("nt", ok, lines)
    if version is not None:
        named = version not in ("", "dev-unknown", "unknown", "UNKNOWN")
        rep.add("app-version", named, [f"/photonvision/version = {version!r}" + ("" if named else
                                       " (owner Styx/Gaia: the build does not stamp its version)")])


NT_SERVER = r"""
import sys, time, ntcore
inst = ntcore.NetworkTableInstance.getDefault()
inst.startServer(persist_filename="")
# A subscription to everything, so the camera tables' topics are announced to this server.
everything = ntcore.MultiSubscriber(inst, ["/"])
end = time.time() + int(sys.argv[1])
while time.time() < end:
    v = inst.getEntry("/photonvision/version").getValue()
    if v.isValid():
        print("VERSION", v.value(), flush=True)
        break
    time.sleep(0.5)
else:
    sys.exit(0)
# PC -> app: driver mode flipped on the first camera's table through driverModeRequest, the app's
# driverMode must follow; then put back the same way.
cams = []
while time.time() < end and not cams:
    cams = sorted(t.getName()[: -len("/driverMode")] for t in inst.getTopics("/photonvision/")
                  if t.getName().endswith("/driverMode"))
    time.sleep(0.5)
if not cams:
    print("NOCAMERA", flush=True)
    sys.exit(0)
cam = cams[0]
state = inst.getBooleanTopic(cam + "/driverMode").subscribe(False)
req = inst.getBooleanTopic(cam + "/driverModeRequest").publish()
time.sleep(1.0)
orig = state.get()
def flip(want, label):
    req.set(want)
    inst.flush()
    t = time.time()
    while time.time() - t < 15:
        if state.get() == want:
            print(label, cam, want, "ok %.1fs" % (time.time() - t), flush=True)
            return
        time.sleep(0.1)
    print(label, cam, want, "TIMEOUT", flush=True)
flip(not orig, "SET")
flip(orig, "RESTORE")
"""


def boot_id(board):
    """The board's boot id, or None while it cannot be reached (rebooting)."""
    p = subprocess.run([ORION_RUN, board, "root", "cat /proc/sys/kernel/random/boot_id"],
                       capture_output=True, text=True, timeout=180)
    m = re.match(r"\s*([0-9a-f-]{36})\s*\[exit 0\]", p.stdout)
    return m[1] if m else None


def orion_hostname(board, what="get"):
    """({name, default, said}, None) from Orion's host-name service (orion-run --hostname), or (None, why)."""
    p = subprocess.run([ORION_RUN, board, "--hostname", what], capture_output=True, text=True, timeout=120)
    if p.returncode != 0:
        return None, p.stderr.strip() or f"orion-run exit {p.returncode}"
    return {k: v for k, _, v in (line.partition(" = ") for line in p.stdout.splitlines()) if k}, None


def orion_identity(board):
    """(node key fingerprint, the identity and SSH host key files' listing): what a restart must leave as it was."""
    p = subprocess.run([ORION_RUN, board, "--node", "facts"], capture_output=True, text=True, timeout=120)
    m = re.search(r"^fingerprint = (\S+)", p.stdout, re.M)
    _rc, listing = run(board, "ls -la --full-time /data/orion/node-identity.ed25519 /data/orion/ssh_host_ed25519_key")
    return (m[1] if m else None), " | ".join(" ".join(l.split()[5:]) for l in listing.strip().splitlines())


def wait_for(read, deadline, pause=3):
    """read() until it gives something other than None, or the deadline passes."""
    while time.time() < deadline:
        try:
            got = read()
        except (OSError, subprocess.TimeoutExpired):
            got = None
        if got is not None:
            return got
        time.sleep(pause)
    return None


class DarkLeds:
    """The LED ring dark for the whole check: `atlas leds <board> dark` runs beside it and holds the ring's application
    layer with a dark frame (again after a restart) until its stdin closes; then it puts back what the ring showed. If
    this check dies, the pipe closes and the same happens; if both die, the board puts the ring back when the session
    ends (Lemnos releases a gone caller's holds)."""

    SETTLED = ("LEDs dark", "LEDs not darkened", "LEDs: no ring")

    def __init__(self, board):
        self.lines, self.proc, self.why = [], None, None
        try:
            self.proc = subprocess.Popen([ATLAS, "leds", board, "dark"], stdin=subprocess.PIPE,
                                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        except OSError as e:
            self.why = f"{ATLAS}: {e}"
            return
        self.reader = threading.Thread(target=self._read, daemon=True)
        self.reader.start()

    def _read(self):
        for line in self.proc.stdout:
            self.lines.append(line.rstrip("\n"))

    def settle(self, wait=60):
        """Waits until the ring is dark, or said why not, at most `wait` seconds."""
        deadline = time.time() + wait
        while self.proc and time.time() < deadline and self.proc.poll() is None:
            if any(line.startswith(self.SETTLED) for line in self.lines):
                return
            time.sleep(0.5)

    def end(self, rep):
        """Puts the ring back and adds the leds item."""
        if self.proc is None:
            rep.add("leds", False, [f"not darkened: {self.why}"])
            return
        try:
            self.proc.stdin.close()
            self.proc.wait(timeout=90)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.lines.append("atlas leds did not end within 90 s: stopped; the board puts the ring back as its session ends")
        self.reader.join(timeout=5)
        dark = any(line.startswith("LEDs dark") for line in self.lines)
        back = any(line.startswith(("LEDs put back", "LEDs: the session that held")) for line in self.lines)
        lines = list(self.lines) or [f"atlas leds said nothing (exit {self.proc.returncode})"]
        if dark and not back:
            lines.append("not put back by Atlas: the board puts the ring back when Atlas's session ends")
        if not dark:
            lines.append("the check ran with the ring as it was (owner of a fix: Lemnos, no dim over another caller's layer)"
                         if any("another caller owns" in line for line in self.lines) else
                         "the check ran with the ring as it was")
        rep.add("leds", dark and back, lines)


def mounted_from(mounts, path):
    """What `path` is mounted from, by a board's /proc/mounts; None when it is not mounted. The last mount is on top."""
    found = [f[0] for f in (l.split() for l in mounts.splitlines()) if len(f) > 1 and f[1] == path]
    return found[-1] if found else None


def link_target(listing):
    """The path an `ls -l` line says it links to; None when it is no link."""
    return listing.strip().rpartition(" -> ")[2] if " -> " in listing else None


def data_recovery(source, log):
    """(ok, lines) of data-clean: the kernel log of a boot that followed a planned restart, for /data's device."""
    device = source.rsplit("/", 1)[-1]
    about = [l.strip() for l in log.splitlines() if f"EXT4-fs ({device}):" in l]
    recovered = [l for l in about if "recovery complete" in l]
    if recovered:
        return False, [f"/data ({device}) needed a recovery after a planned restart: {l}" for l in recovered]
    mounted = [l for l in about if "mounted filesystem" in l]
    if not mounted:
        return False, [f"could not check: this boot's kernel log has no mount of {device}, which /data is mounted from"]
    return True, [f"/data ({device}) mounted with no recovery: {mounted[0]}"]


def check_data_clean(rep, board):
    """The board has no readlink or awk (2026-12-10): what it prints is worked out here."""
    for cmd in ("cat /proc/mounts", "journalctl -b -k --no-pager -o cat"):
        rc, out = run(board, cmd)
        if rc != 0:
            rep.add("data-clean", False, [f"could not check: {cmd} ended {rc}: {out.strip()[:200]}"])
            return
        if cmd.startswith("cat"):
            source = mounted_from(out, "/data")
    if source is None or not source.startswith("/dev/"):
        rep.add("data-clean", False, [f"could not check: /data is mounted from {source}, not a device"])
        return
    rc, listing = run(board, f"ls -l {shlex.quote(source)}")
    if rc != 0:
        rep.add("data-clean", False, [f"could not check: ls -l {source} ended {rc}: {listing.strip()[:200]}"])
        return
    rep.add("data-clean", *data_recovery(link_target(listing) or source, out))


def check_settings(rep, board, app, pv):
    """A marker setting is written, the board restarts, the marker is read back, and the marker is removed: the item
    proves persistence itself, so a board that carried nothing (a first flash) cannot pass on its fresh defaults.

    The marker is the board's host name as Orion keeps it (/data/orion/host-name), on every image; on a PhotonVision
    slot also the app's own hostname setting, a row in its database (photon.sqlite, global.networkConfig), read back
    from the app's export. The node's key fingerprint and the identity files' times must be the same after the restart.
    """
    lines, ok = [], True
    boot_after = None
    marker = f"board-check-{int(time.time())}"
    before, why = orion_hostname(board)
    if before is None:
        rep.add("settings", False, [f"the board's host name cannot be read through Orion: {why}"])
        rep.skip("data-clean", "the board was not restarted")
        return
    fp_before, files_before = orion_identity(board)
    lines.append(f"before: host name {before.get('name')!r} (image's {before.get('default')!r}); Orion identity {fp_before}")
    original_app = app_network_config(app) if pv else None
    set_now, why = orion_hostname(board, marker)
    host_set = set_now is not None and set_now.get("name") == marker
    ok &= host_set
    lines.append(f"marker: host name {marker!r} through Orion: " + ("read back" if host_set else f"NOT read back ({why or set_now})"))
    app_set = True
    if pv:
        app_set = set_app_network_config(app, original_app | {"hostname": marker, "shouldManage": False})
        ok &= app_set
        lines.append(f"marker: the app's hostname {marker!r} (photon.sqlite global.networkConfig): "
                     + ("read back" if app_set else "NOT read back"))
    try:
        if host_set and app_set:
            boot_before = boot_id(board)
            subprocess.run([ORION_RUN, board, "root", "systemctl reboot"], capture_output=True, timeout=60)
            deadline = time.time() + 300
            boot_after = wait_for(lambda: (lambda now: now if now not in (None, boot_before) else None)(boot_id(board)), deadline, 5)
            ok &= boot_after is not None
            lines.append(f"restarted: {'yes, boot ' + boot_after if boot_after else 'NO new boot id within 300 s'}")
            if boot_after:
                after = wait_for(lambda: orion_hostname(board)[0], deadline)
                kept = after is not None and after.get("name") == marker
                ok &= kept
                lines.append(f"after the restart: host name {after.get('name') if after else None!r}: "
                             + ("the marker, kept" if kept else "NOT the marker"))
                if pv:
                    back = wait_for(lambda: app_network_config(app), deadline)
                    app_kept = back is not None and back.get("hostname") == marker
                    ok &= app_kept
                    lines.append(f"after the restart: the app's hostname {back.get('hostname') if back else None!r}: "
                                 + ("the marker, kept" if app_kept else "NOT the marker"))
                fp_after, files_after = orion_identity(board)
                same = fp_after == fp_before and files_after == files_before
                ok &= same
                lines.append(f"Orion identity after the restart: {fp_after}, " + ("unchanged" if same else
                             f"CHANGED (files before: {files_before}; after: {files_after})"))
                lines.append(f"identity files: {files_after}")
    finally:
        put = "reset" if before.get("name") == before.get("default") else before.get("name")
        restored, why = orion_hostname(board, put)
        host_back = restored is not None and restored.get("name") == before.get("name")
        ok &= host_back
        lines.append(f"marker removed: host name {'back to ' + repr(before.get('name')) if host_back else 'NOT put back (' + str(why or restored) + ')'}")
        if pv:
            app_back = set_app_network_config(app, original_app)
            ok &= app_back
            lines.append(f"marker removed: the app's hostname {'put back' if app_back else 'NOT put back'}")
    rep.add("settings", ok, lines)
    if boot_after:
        check_data_clean(rep, board)
    else:
        rep.skip("data-clean", "the board was not restarted")


def pv_ws():
    import importlib.util
    spec = importlib.util.spec_from_file_location("pv_ws", os.path.join(HERE, "pv_ws.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


UNNAMED = ("", "dev-unknown", "unknown", "Unknown", "UNKNOWN", None)


def app_acceleration(general):
    """The backend acceleration field from PV's General settings: Styx reports `acceleration`, legacy builds `gpuAcceleration`."""
    accel = general.get("acceleration")
    if accel not in UNNAMED:
        return "Acceleration", accel
    gpu = general.get("gpuAcceleration")
    if gpu not in UNNAMED:
        return "GPU", gpu
    return "Acceleration", accel if accel is not None else gpu


def check_app_info(rep, board, app, camera):
    ws = pv_ws()
    host, port = re.match(r"https?://([^:/]+):?(\d*)", app).groups()
    try:
        general, cameras, fps, thr = ws.summary(ws.read(host, int(port or 80), seconds=8))
    except OSError as e:
        rep.add("app-info", False, [f"the app's UI websocket did not answer: {e}"])
        return
    lines, ok = [], True
    for key, label in (("version", "Version"), ("imageVersion", "Image Version")):
        v = general.get(key)
        good = v not in UNNAMED
        ok &= good
        lines.append(f"{label}: {v!r}" + ("" if good else " (owner Styx/Gaia: not stamped)"))
    for key, label in (("hardwarePlatform", "Platform"), ("hardwareModel", "Model")):
        v = general.get(key)
        good = v not in UNNAMED
        ok &= good
        lines.append(f"{label}: {v!r}" + ("" if good else " (owner Styx: not detected)"))
    accel_label, accel_val = app_acceleration(general)
    good = accel_val not in UNNAMED
    ok &= good
    lines.append(f"{accel_label}: {accel_val!r}" + ("" if good else " (owner Styx: not detected)"))
    _rc, osr = run(board, "cat /etc/os-release")
    os_id = (re.search(r'^ID="?([^"\n]*)', osr, re.M) or [None, ""])[1]
    platform = general.get("hardwarePlatform") or ""
    if "raspbian" in platform.lower() and os_id.lower() not in ("raspbian", "debian"):
        ok = False
        lines.append(f"Platform says Raspbian, but the image's /etc/os-release ID is {os_id!r} (owner Styx: platform detection)")
    good = thr not in UNNAMED
    ok &= good
    lines.append(f"CPU Throttling: {thr!r}" + ("" if good else " (owner Styx: no throttle reading)"))
    if camera:
        listed = camera in cameras or (cameras and camera == "*")
        flowing = any(v > 0 for v in fps.values())
        ok &= bool(listed) and flowing
        lines.append(f"cameras listed: {cameras}; best FPS seen in 8 s: {fps or 'none'}")
    rep.add("app-info", ok, lines)


SSH_OPTIONS = ["-F", "/dev/null", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "IdentitiesOnly=yes",
               "-o", "IdentityAgent=none", "-o", "StrictHostKeyChecking=accept-new"]


def local_addresses(fib_trie):
    """The board's own IPv4 addresses, from /proc/net/fib_trie, without the loopback's."""
    found = re.findall(r"\|-- ([0-9.]+)\n\s+/32 host LOCAL", fib_trie)
    return [a for a in dict.fromkeys(found) if not a.startswith("127.")]


def lemnos_switch(out):
    """(on or off as Lemnos keeps the switch, or None; whether it covers Orion) from `lemnos-ctl security <d> state`."""
    m = re.search(r"^switch (on|off)\b", out, re.M)
    return (m[1] if m else None), not re.search(r"^orion: not covered", out, re.M)


def ssh_login(folder, address, key):
    """(\"root\" | \"refused\" | \"unreachable\", what ssh said): a command run as root over SSH, with `key` or none."""
    how = ["-i", key] if key else ["-o", "PubkeyAuthentication=no"]
    try:
        p = subprocess.run(["ssh", *SSH_OPTIONS, "-o", f"UserKnownHostsFile={os.path.join(folder, 'hosts')}", *how,
                            f"root@{address}", "id -u"], capture_output=True, text=True, timeout=45)
    except subprocess.TimeoutExpired:
        return "unreachable", "no answer in 45 s"
    said = " ".join(l for l in p.stderr.strip().splitlines() if not l.startswith("Warning: Permanently added"))
    if p.returncode == 0 and p.stdout.strip() == "0":
        return "root", "uid 0"
    if re.search(r"Permission denied|Too many authentication failures", said):
        return "refused", said
    return "unreachable", said or f"exit {p.returncode}, {p.stdout.strip()!r}"


def ssh_verdict(security, logins):
    """(ok, lines) for `logins`, a list of (address, must be reached, what was used, (outcome, said))."""
    ok, lines = True, []
    for address, must, used, (outcome, said) in logins:
        want = "root" if security == "off" or used == "the enrolled key" else "refused"
        if outcome == "unreachable" and not must:
            lines.append(f"{address} ({used}): this PC does not reach it ({said})")
            continue
        good = outcome == want
        ok &= good
        what = {"root": "ran a command as root", "refused": "refused", "unreachable": f"no login ({said})"}[outcome]
        lines.append(f"{address} ({used}): {what}" + ("" if good else f"; with the switch {security} it must be {want}"))
    return ok, lines


def check_ssh(rep, board, host, key=None):
    p = subprocess.run([ORION_RUN, board, "--node", "facts"], capture_output=True, text=True, timeout=120)
    m = re.search(r"^fact security = (\S+)", p.stdout, re.M)
    if not m or m[1] not in ("on", "off"):
        rep.add("ssh", False, [f"Orion does not say the security switch on or off ({m[1] if m else 'no `security` fact'})"])
        return
    security = m[1]
    _rc, ways = run(board, "systemctl show -p Environment orion-comm; grep -s '^ssh\\.' /etc/orion/orion.conf")
    if not re.search(r"ORION_SSH_(LISTEN|INTERFACE)=|^ssh\.(listen|interface)\s*=", ways, re.M):
        rep.skip("ssh", "the image has no SSH way in (neither ssh.listen nor ssh.interface is set)")
        return
    _rc, said = run(board, "lemnos-ctl security security state")
    kept, covers = lemnos_switch(said)
    _rc, trie = run(board, "cat /proc/net/fib_trie")
    with tempfile.TemporaryDirectory(prefix="board-check-ssh-") as folder:
        stranger = os.path.join(folder, "stranger")
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "board-check", "-f", stranger], check=True)
        ways_in = [("no key", None), ("a key nobody enrolled", stranger)]
        if key and security == "on":
            ways_in.append(("the enrolled key", key))
        logins = [(address, address == host, used, ssh_login(folder, address, k))
                  for address in dict.fromkeys([host, *local_addresses(trie)]) for used, k in ways_in]
    ok, lines = ssh_verdict(security, logins)
    if kept is None:
        lines.append("Lemnos does not say the switch: " + " | ".join(said.split("\n")[:2]))
    elif covers and kept != security:
        ok = False
        lines.append(f"the switch is {kept} as Lemnos keeps it, and {security} as Orion reads it")
    if security == "on" and not key:
        lines.append("an enrolled operator's login is not checked: no --ssh-key")
    rep.add("ssh", ok, [f"the security switch is {security}", *lines])
    other = "on" if security == "off" else "off"
    rep.skip(f"ssh with the switch {other}", "this check never turns it" if covers else
             "turning the switch does not reach Orion on this image (Lemnos: \"orion: not covered by this switch on this "
             "board\"): SSH and Orion's sessions stay open either way")


def self_test():
    """Offline self-test for AVG/P50/P90/P99/MAX stats, zero-min guard, and 5.0 V supply floor."""
    coral = "\n".join([
        "[    9.100000] raze kernel: usb 1-1: reset high-speed USB device number 2 using xhci-hcd",
        "[    9.400000] raze kernel: usb 1-1: device firmware changed",
        "[    9.410000] raze kernel: usb 1-1: USB disconnect, device number 2",
        "[    9.700000] raze kernel: usb 1-1: new high-speed USB device number 3 using xhci-hcd",
    ])
    assert [l for l, _why in kernel_findings(coral)[1]] == ["usb 1-1: reset high-speed USB device number 2 using xhci-hcd"], kernel_findings(coral)
    assert kernel_findings(coral)[0] == [], kernel_findings(coral)
    oom = [
        "[   50.1] raze kernel: eat invoked oom-killer: gfp_mask=0xcc0(GFP_KERNEL), order=0, oom_score_adj=0",
        r"[   50.2] raze kernel: oom-kill:constraint=CONSTRAINT_MEMCG,nodemask=(null),cpuset=/,mems_allowed=0-7,oom_memcg=/system.slice/system-helios\x2daddon.slice/helios-addon@memeat_main.service,task_memcg=/system.slice/system-helios\x2daddon.slice/helios-addon@memeat_main.service,task=eat,pid=302028,uid=960",
        "[   50.2] raze kernel: Memory cgroup out of memory: Killed process 302028 (eat) total-vm:51536kB, anon-rss:32416kB",
    ]
    assert [len(x) for x in kernel_findings("\n".join(oom))] == [0, 3], kernel_findings("\n".join(oom))
    # Another program's limit, and the whole board out of memory, stay RED.
    styx = [l.replace(r"system-helios\x2daddon.slice/helios-addon@memeat_main", "styx-service") for l in oom]
    assert [len(x) for x in kernel_findings("\n".join(styx))] == [3, 0], kernel_findings("\n".join(styx))
    whole = [oom[0], "[   50.2] raze kernel: Out of memory: Killed process 302028 (eat) total-vm:51536kB"]
    assert [len(x) for x in kernel_findings("\n".join(whole))] == [2, 0], kernel_findings("\n".join(whole))
    held = "lemnosd: device gadget (driver usb-gadget): the hold the daemon before lent is taken up: the holder's link goes on"
    dropped = "lemnosd: device gadget (driver usb-gadget): the hold the daemon before lent is dropped"
    assert [v for _l, _o, v, _w in triage([held, dropped])] == ["harmless", "fault"]
    # A reset with no firmware change, one on another port, or one followed too late stays RED.
    for case in (
        "[    9.1] raze kernel: usb 1-1: reset high-speed USB device number 2 using xhci-hcd",
        "[    9.1] raze kernel: usb 1-1: reset high-speed USB device number 2 using xhci-hcd\n[    9.4] raze kernel: usb 1-2: device firmware changed",
        "[    9.1] raze kernel: usb 1-1: reset high-speed USB device number 2 using xhci-hcd\n[   19.4] raze kernel: usb 1-1: device firmware changed",
    ):
        assert len(kernel_findings(case)[0]) == 1, case
    assert SUPPLY_MIN_V == 5.0, f"expected ruled 5.0 V floor, got {SUPPLY_MIN_V}"
    stats = telemetry_percentiles([10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0, 100.0])
    assert stats == {
        "count": 10,
        "avg": 55.0,
        "p50": 50.0,
        "p90": 90.0,
        "p99": 100.0,
        "max": 100.0,
    }, f"unexpected stats: {stats}"
    assert telemetry_percentiles([]) is None

    rep = Report()
    rep.telemetry["supply"] = {
        "device": "power",
        "floor_v": SUPPLY_MIN_V,
        "idle_v": 5.12,
        "load_floor_v": 5.04,
        "idle_watts": telemetry_percentiles([2.5, 2.6, 2.7]),
        "load_watts": telemetry_percentiles([3.8, 4.0, 4.1]),
    }
    rep.add("supply", True, ["ok"])
    doc = rep.to_dict(meta={"family": "raze", "serial": "00000000"})
    raw = json.dumps(doc)
    assert '"min' not in raw and "_min" not in raw, f"forbidden min key leaked: {raw}"

    for bad in ({"min": 1}, {"min_v": 4.9}, {"supply_min": 4.9}, {"loop_min_us": 10}):
        try:
            assert_no_forbidden_min_keys(bad)
            raise AssertionError(f"expected ValueError for {bad}")
        except ValueError:
            pass

    slot_init_lines = [
        "lemnos-slot-init 2.0.1-dev (c2950b2afa64e0e07f70e887ff63ff65bd7d6eef)",
        "the boot disk is mmcblk0",
        "first boot after a flash, or the baseline is unknown: the firmware's count 2 is the baseline; the restarts are counted from here",
        "the firmware's count 0 is below the baseline 2: a power loss reset it; the baseline is 0",
        "the slot's root can start lemnosd (systemd unit enabled)",
        "the data partition's grow: not-needed",
        "the data partition's grow: grown",
        "/data/board/slots is given to lemnos (900:900)",
        "starting slot photonvision-pv2027-styx-2026.1.0-dev.1503-f8e69cb8 (photonvision-pv2027-styx 2026.1.0-dev.1503+f8e69cb8, on trial)",
        "machine id bound read-only over /etc/machine-id",
    ]
    for line, owner, verdict, _why in triage(slot_init_lines):
        assert (owner, verdict) == ("Lemnos slot-init", "harmless"), f"untriaged slot-init line: {line!r} -> {(owner, verdict)}"
    plain_cases = {
        "styx-orion-bridge: connect failed (connection refused); retrying in 500ms": "harmless",
        "helios-api: connection error: reset by peer": "harmless",
        "daedalusd: warn: 2 connections did not close in time": "harmless",
        "daedalusd: plugin vision was not released": "harmless",
        "daedalusd: warn: pipeline stalled": "fault",
        "styx-service: camera lemnos:cam0-sensor: isp down": "fault",
        "styx-service: mode 1456x1088 did not start": "fault",
        "styx-orion-bridge: bridge disconnected": "fault",
        "helios-api: failed to bind 0.0.0.0:80": "fault",
    }
    for line, want in plain_cases.items():
        got = triage([line], PLAIN_KNOWN)[0][2]
        assert got == want, f"plain line {line!r}: {got}, expected {want}"
    assert triage(["daedalusd: started"], PLAIN_KNOWN)[0][1] is None
    unknown_res = triage(["totally unexpected kernel error"])[0]
    assert unknown_res[1] is None and unknown_res[2] == "unknown", f"expected unknown, got {unknown_res}"

    assert app_acceleration({"acceleration": "Styx (PiSP ISP)", "gpuAcceleration": ""}) == ("Acceleration", "Styx (PiSP ISP)")
    assert app_acceleration({"gpuAcceleration": "Libcamera GPU"}) == ("GPU", "Libcamera GPU")
    assert app_acceleration({"acceleration": "", "gpuAcceleration": ""})[1] in UNNAMED

    one = [{"id": "cam0", "state": "streaming", "frames": 100, "last_id": 99, "measured_milli": 30000, "health": "ok"},
           {"id": "cam1", "state": "backoff", "frames": 7, "last_id": 6, "last_error": "no such device"}]
    two = [{"id": "cam0", "state": "streaming", "frames": 190, "last_id": 189, "measured_milli": 30000, "health": "ok"},
           {"id": "cam1", "state": "backoff", "frames": 7, "last_id": 6, "last_error": "no such device"}]
    got = camera_progress(one, two, 3.0)
    assert got["cam0"][0] and got["cam0"][2] == 90 and "(30.0 fps)" in got["cam0"][1], got["cam0"]
    assert not got["cam1"][0] and "backoff" in got["cam1"][1] and "owner Styx" in got["cam1"][1], got["cam1"]
    stalled = camera_progress(one[:1], one[:1], 3.0)
    assert not stalled["cam0"][0], "a streaming camera whose frame count stood still must be RED"
    assert not camera_progress([], two[:1], 3.0)["cam0"][0], "a camera missing from the first read must be RED"

    assert is_pv_slot("photonvision-2027.0.0-dev.1515")
    assert not is_pv_slot("helios-raze-2026.1.0-dev.1") and not is_pv_slot(None)
    rep = Report()
    rep.add("units", True, [])
    rep.skip("app-info", "the slot (helios-raze-1) is not a PV product")
    doc = rep.to_dict()
    assert doc["ok"] and [i["name"] for i in doc["items"]] == ["units"], "a skipped item must not count as GREEN"
    assert doc["not_checked"] == [{"name": "app-info", "why": "the slot (helios-raze-1) is not a PV product"}]

    # The bench: listed serials (8 or 16 hex digits name one board), and the verdict of what the floor stands for.
    with tempfile.TemporaryDirectory() as d:
        assert bench_serials(d) == set() and bench_serials(None) == set()
        with open(os.path.join(d, "bench"), "w", encoding="utf-8") as f:
            f.write("# the boards on the bench\nA317BCBEE5226D57  # one\n\nb00a37bc\n")
        listed = bench_serials(d)
        assert listed == {"a317bcbee5226d57", "b00a37bc"}, listed
        assert on_bench("e5226d57", listed) and on_bench("0708c973b00a37bc", listed)
        assert not on_bench("12345678", listed)
    boot = "0f0e0d0c-0b0a-0908-0706-050403020100"
    ok, lines = bench_verdict("0", list("000000"), 0, 0, boot, boot, None)
    assert ok and any("no reset" in l for l in lines), lines
    assert not bench_verdict("0", list("001100"), 0, 1, boot, boot, None)[0], "an alarm during the load is RED"
    assert not bench_verdict("1", list("111111"), 2, 3, boot, boot, None)[0], "a new kernel under-voltage line is RED"
    assert bench_verdict("1", list("111111"), 2, 2, boot, boot, None)[0], "an alarm set before the load: the lines decide"
    ok, lines = bench_verdict("0", [], 0, None, boot, "1" + boot[1:], "orion-run: session: closed")
    assert not ok and any("RESET" in l for l in lines), lines
    assert not bench_verdict(None, [], 0, 0, boot, None, "gone")[0], "a board not back after the load is RED"
    assert bench_verdict(None, [], 0, 0, boot, boot, None)[0], "no rpi_volt: the kernel lines and the boot id decide"

    # The camera item is frames advancing: Raze #2's cam0 on 2026-12-10, its frame id standing while every service ran.
    frozen = [{"id": "lemnos:cam0-sensor", "state": "retrying", "health": "failed", "frames": 43586, "last_id": 32772}]
    ok, text, _g = camera_progress(frozen, frozen, 2.0)["lemnos:cam0-sensor"]
    assert not ok and "frame id 32772 → 32772 over 2.0 s (0.0 fps); state retrying, health failed" in text, text
    # Streaming with a count gone up but the frame id standing is not frames advancing.
    stuck = [dict(frozen[0], state="streaming")]
    assert not camera_progress(stuck, [dict(stuck[0], frames=43600)], 2.0)["lemnos:cam0-sensor"][0]
    ok, text, _g = camera_progress(stuck, [dict(stuck[0], frames=43826, last_id=33012)], 2.0)["lemnos:cam0-sensor"]
    assert ok and "frame id 32772 → 33012 over 2.0 s (120.0 fps); state streaming" in text, text
    # Idle (Styx f5c02a74): a camera nobody reads. The check reads each one while it counts: idle while read is RED;
    # idle and unreadable (no preview topic) is healthy, not counted.
    idle = [{"id": "lemnos:cam0-sensor", "state": "idle", "frames": 900, "last_id": 900}]
    ok, text, _g = camera_progress(idle, idle, 3.0)["lemnos:cam0-sensor"]
    assert not ok and "idle while the check read it" in text, text
    ok, text, _g = camera_progress(idle, idle, 3.0, ["lemnos:cam0-sensor"])["lemnos:cam0-sensor"]
    assert ok and "idle, healthy" in text, text

    class Watch:
        def __init__(self, ended=False):
            self.ended, self.ends = ended, []
        def poll(self):
            return 0 if self.ended else None
        def terminate(self):
            self.ends.append("term")
            self.ended = True
        def wait(self, timeout):
            return 0
        def kill(self):
            self.ends.append("kill")
    started = []
    def popen(argv, **_kw):
        started.append(argv)
        return Watch()
    two = [{"id": "a", "preview_topic": "styx.a.preview"}, {"id": "b"}]
    with Readers("orion://x", two, popen=popen) as readers:
        assert [a[2:] for a in started] == [["--watch", "styx.a.preview", str(READ_HOLD_S)]], started
        assert readers.unread() == ["b"]
        readers.keep()
        assert len(started) == 1, "a watch that runs is not started again"
        readers.procs["a"].ended = True
        readers.keep()
        assert len(started) == 2, "a watch that ended is started again"
        held = readers.procs["a"]
    assert held.ends == ["term"], "the check ends its own watch"
    # The reads wait for the camera to leave idle once it is read, and say how long that took.
    states = iter(["idle", "idle", "streaming"])
    clock = iter([0.0, 0.0, 0.5, 1.0, 1.5, 2.0, 2.5])
    cams, took, why = read_open(lambda: ([{"id": "a", "state": next(states)}, {"id": "b", "state": "idle"}], None),
                                Readers("x", two, popen=popen), sleep=lambda _s: None, clock=lambda: next(clock))
    assert cams[0]["state"] == "streaming" and why is None and took > 0, (cams, took)
    # A camera that stays idle while read: the reads end at the bound, idle, for the item to call RED.
    clock = iter(0.5 * n for n in range(100))
    cams, took, _why = read_open(lambda: ([{"id": "a", "state": "idle"}], None), Readers("x", two, popen=popen),
                                 sleep=lambda _s: None, clock=lambda: next(clock))
    assert cams[0]["state"] == "idle" and took >= READ_OPEN_S, took

    # A restart item: the time to each camera's frames that last; past the bound RED, naming the camera and its state.
    def cams(cam0, usb, states=("streaming", "streaming")):
        return [{"id": "lemnos:cam0-sensor", "state": states[0], "last_id": cam0},
                {"id": "usb:x", "state": states[1], "last_id": usb}]
    ids = ["lemnos:cam0-sensor", "usb:x"]

    def frames_after(reads):
        reads = iter(reads)
        return restart_frames(ids, lambda: next(reads), 15.0)
    came = frames_after([(None, 0.4), (cams(3862, 9), 1.0), (cams(22, 12), 1.5), (cams(80, 18), 2.0), (cams(140, 24), 2.5),
                         (cams(200, 30), 3.0), (cams(260, 36), 3.5), (cams(320, 42), 4.0)])
    assert came == {"lemnos:cam0-sensor": (2.0, "streaming"), "usb:x": (1.5, "streaming")}, came
    ok, lines = restart_lines("restart-lemnosd", "lemnosd", came, 15.0)
    assert ok and "lemnos:cam0-sensor: frames 2.0 s after lemnosd was active again, and steady" in lines, lines
    # Raze #2 on 2026-12-10: cam0's last frames from before the stop, then its stream ended. Not frames back.
    off = ("backoff", "streaming")
    came = frames_after([(cams(3800, 9), 0.0), (cams(3862, 12), 0.5), *[(cams(3862, 12 + 6 * n, off), 0.5 + n) for n in range(1, 20)]])
    assert came["lemnos:cam0-sensor"] == (None, "backoff") and came["usb:x"][0] == 0.5, came
    ok, lines = restart_lines("restart-lemnosd", "lemnosd", came, 15.0)
    assert not ok and any(l.startswith("lemnos:cam0-sensor: no lasting frames within 15 s of lemnosd active; state backoff")
                          for l in lines), lines
    assert not any("known fault" in l for l in restart_lines("restart-styx", "styx-service", came, 15.0)[1]), "styx's has none"
    assert any("known fault, still RED" in l for l in restart_lines("kill-lemnosd", "lemnosd", came, 15.0)[1])
    # A camera gone from the list is RED, named; so is one whose frame id stands.
    came = frames_after([(cams(3862, 9 + 6 * n)[1:], 0.5 * n) for n in range(40)])
    assert came["lemnos:cam0-sensor"] == (None, "not listed"), came
    came = frames_after([(cams(3862, 9 + 6 * n), 0.5 * n) for n in range(40)])
    assert came["lemnos:cam0-sensor"] == (None, "streaming") and came["usb:x"][0] == 0.5, came
    # Frames that began just inside the bound get their steady time; frames past it are RED.
    came = frames_after([(cams(22 if t < 14.6 else int(60 * t), int(60 * t)), t) for t in (0.5 * n for n in range(40))])
    assert came["lemnos:cam0-sensor"][0] == 15.0, came
    came = frames_after([(cams(22 if t < 15.6 else int(60 * t), int(60 * t)), t) for t in (0.5 * n for n in range(40))])
    assert came["lemnos:cam0-sensor"][0] is None, came
    assert restart_lines("restart-styx", "styx-service", {}, 15.0)[0], "no camera was named: nothing to wait for"
    assert helios_resource("raze", "e5226d57") == "helios-raze-e5226d57"

    # A pipeline's results: new ones that go on coming, whatever the topic kept from before.
    line = 't=1.250 field=0 bytes=99 {"active":true,"graph":"apriltag","sequence":812,"timestamp_ns":5000000,"detections":[]}'
    assert detections_line(line) == (812, 5000000, "apriltag")
    assert detections_line('t=1.250 field=0 bytes=16 {"active":false}') is None and detections_line("field 0: 1 samples, 0.00/s") is None
    flow = [(0.1 * n, 800 + n, 1000 * n, "apriltag") for n in range(1, 60)]
    assert results_coming([(0.0, 800, 900, "apriltag")] + flow, 15.0)[0] < 1.0
    assert results_coming([(0.0, 800, 900, "apriltag")], 15.0) is None, "the kept result alone is not a new one"
    assert results_coming(flow[:15], 15.0) is None, "results that stop again (1.4 s of them) are not coming"
    assert results_coming([(t, seq, 5000, g) for t, seq, _ts, g in flow], 15.0) is None, "the timestamp stands"
    assert results_coming([(t + 14.8, *rest) for t, *rest in flow], 15.0) is None, "past the bound"
    # A graph started again counts from 0: its sequence goes down, its timestamps go on.
    assert results_coming([(0.0, 9000, 900, "a")] + [(3 + 0.1 * n, n, 1000 * n, "a") for n in range(1, 60)], 15.0)[0] > 3.0

    # Add-ons: on is not enough; each must do what it did.
    listing = "addon-limelight kind=addon state=Ready\n  action addon-limelight.slots.get\n  topic addon-limelight.limelight\n"
    assert topics_of(listing) == ["addon-limelight.limelight"]
    assert new_values("t=0.000 field=1 bytes=8 <binary>\nt=0.001 field=2 bytes=8 1.0\nfield 1: 1 samples, 0.00/s\n") == 0, "kept values"
    assert new_values("t=0.000 field=1 bytes=8 1\nt=0.508 field=1 bytes=8 2\n") == 1
    ll = {"name": "limelight", "state": "running", "why": None, "cameras": [], "nt4": {"state": "active"}}
    assert addon_verdict(ll, None, [], None, ["addon-limelight.limelight"], ["addon-limelight.limelight"])[0]
    ok, text = addon_verdict(ll, None, [], None, [], ["addon-limelight.limelight"])
    assert not ok and text == "addon-limelight.limelight gives no new value", text
    assert not addon_verdict(ll | {"state": "crashed", "why": "it ends as soon as it starts"}, None, [], None, [], [])[0]
    assert not addon_verdict(ll | {"nt4": {"state": "refused", "reason": "x"}}, None, [], None, [], [])[0]
    pv = {"name": "photonvision", "state": "running", "why": None, "cameras": ["lemnos:cam0-sensor"], "nt4": None}
    cam = {"id": "lemnos:cam0-sensor", "state": "streaming", "claimed_by": "photonvision"}
    assert addon_verdict(pv, "200", [cam], ["cam0"], [], [])[0]
    # dev.1299: after a restart it runs, its page answers, and it has no camera.
    ok, text = addon_verdict(pv, "200", [cam | {"claimed_by": None}], [], [], [])
    assert not ok and "held by nobody" in text and "PhotonVision lists no camera" in text, text
    assert not addon_verdict(pv, "http://172.31.12.81:5801/: refused", [cam], None, [], [])[0]

    # The robot from tags: placed, not placed, or nothing to judge.
    tag = lambda *ids: [{"id": n} for n in ids]
    assert robot_verdict([{"detections": tag(1), "poses": tag(1), "robot_pose": {"valid": True, "source": "vision"}}])[0]
    assert robot_verdict([{"detections": [], "robot_pose": None}])[0] is None
    placed = {"detections": tag(1), "poses": tag(1), "robot_pose": {"valid": True, "source": "vision"}}
    assert robot_verdict([placed, placed | {"robot_pose": {"valid": False, "source": "standby"}}])[0], "one frame without it"
    assert robot_verdict([{"detections": tag(1, 3), "poses": tag(1, 3), "robot_pose": {"valid": False, "source": "standby"}}])[0] is None
    assert robot_verdict([{"detections": tag(1), "poses": tag(1), "robot_pose": {"valid": False, "source": "standby"}}])[0] is False
    assert robot_verdict([{"detections": tag(1, 3), "poses": tag(1), "robot_pose": {"valid": True}}])[0] is False
    assert robot_verdict([{"detections": tag(1), "poses": tag(1), "robot_pose": None}])[0] is False

    # data-clean: no recovery on /data's own partition after a planned restart.
    mount = "EXT4-fs (mmcblk0p2): mounted filesystem 5ade-01 r/w with ordered data mode. Quota mode: none."
    assert data_recovery("/dev/mmcblk0p2", mount)[0]
    assert data_recovery("/dev/mmcblk0p2", mount + "\nEXT4-fs (sda1): recovery complete")[0], "another disk's recovery"
    ok, lines = data_recovery("/dev/mmcblk0p2", "EXT4-fs (mmcblk0p2): recovery complete\n" + mount)
    assert not ok and "recovery complete" in lines[0], lines
    assert not data_recovery("/dev/nvme0n1p2", mount)[0], "no mount of /data's device in the log"
    mounts = "/dev/root / erofs ro 0 0\n/dev/disk/by-label/data /data ext4 rw 0 0\n/dev/mmcblk0p2 /data/app ext4 rw 0 0\n"
    assert mounted_from(mounts, "/data") == "/dev/disk/by-label/data" and mounted_from(mounts, "/none") is None
    assert link_target("lrwxrwxrwx 1 root root 15 Dec 10 12:00 /dev/disk/by-label/data -> ../../mmcblk0p2\n") == "../../mmcblk0p2"
    assert link_target("brw-rw---- 1 root disk 179, 2 Dec 10 12:00 /dev/mmcblk0p2") is None

    # ssh: what each login must do follows the switch.
    root, refused, gone = ("root", "uid 0"), ("refused", "Permission denied"), ("unreachable", "timed out")
    assert ssh_verdict("off", [("a", True, "no key", root), ("a", True, "a key nobody enrolled", root)])[0]
    assert not ssh_verdict("off", [("a", True, "no key", refused)])[0]
    assert not ssh_verdict("off", [("a", True, "no key", gone)])[0]
    assert ssh_verdict("off", [("a", True, "no key", root), ("b", False, "no key", gone)])[0], "another address, not reached"
    assert ssh_verdict("on", [("a", True, "no key", refused), ("a", True, "the enrolled key", root)])[0]
    assert not ssh_verdict("on", [("a", True, "no key", root)])[0], "let in with the switch on"
    assert not ssh_verdict("on", [("a", True, "the enrolled key", refused)])[0]
    assert not ssh_verdict("on", [("a", True, "no key", gone)])[0], "not reached is not refused"
    assert lemnos_switch("switch off\ngeneration 0\norion: not covered by this switch on this board\n") == ("off", False)
    assert lemnos_switch("switch on\ngeneration 3\norion answered\n") == ("on", True)
    trie = "  |-- 127.0.0.1\n     /32 host LOCAL\n  |-- 172.31.12.80\n     /30 link UNICAST\n  |-- 172.31.12.81\n     /32 host LOCAL\n"
    assert local_addresses(trie + trie) == ["172.31.12.81"]

    # coral: the NPU as Raze #2's Orion lists it; a working Coral; the 2026-12-10 fault (every inference failed while
    # the NPU read Ready: faults climbing, no `ml`); a model still loading at the deadline; the pipeline put back.
    listing = ("lemnos.npu:usb:4-1 kind=lemnos.device node=raze-e5226d57 state=Ready\n  action lemnos.npu:usb:4-1.call\n"
               "  topic lemnos.npu:usb:4-1.status\n[1 resources]\n")
    assert npu_resources(listing) == ["lemnos.npu:usb:4-1"], npu_resources(listing)
    assert npu_resources("[0 resources]\n") == []
    row = lambda calls, rps=29.8, p50=6100.0: {"node_id": CORAL_NODE, "nodes": [CORAL_NODE], "calls": calls,
                                              "runs_per_sec": rps, "p50_us": p50}
    assert classifier_row([{"node_id": "Camera Input", "nodes": ["Camera Input"]}, row(5)]) == row(5)
    ml = {"classes": [{"label": "water bottle", "score": 0.61}]}
    good = [(1.0, None, None, 0), (19.5, None, row(0, 0.0), 0), (20.6, ml, row(31), 0), (21.7, ml, row(64), 0)]
    ok, line = coral_verdict(good)
    assert ok and "water bottle" in line and "29.8 runs/s" in line and "p50 6.1 ms" in line, line
    broken = [(float(t), None, row(3 * t, 0.0), 3 * t) for t in range(0, 31, 3)]
    ok, line = coral_verdict(broken)
    assert not ok and "no `ml` with classes" in line and "faults keep growing (0 → 90)" in line, line
    loading = [(float(t), None, None, 0) for t in range(0, 31, 3)]
    ok, line = coral_verdict(loading)
    assert not ok and f"no {CORAL_NODE} row" in line, line
    ok, line = coral_verdict([(1.0, None, None, 0), (20.6, ml, row(31), 0), (21.7, ml, row(31), 0)])
    assert not ok and "calls do not rise" in line, line
    before = [{"graph": "mapping-3d-live", "cameras": ["/run/styx/cameras/a.sock"], "family": "apriltag_36h11",
               "tracked": True, "model_path": None, "top_k": 5, "run_id": 5},
              {"graph": "stereo-depth-live", "cameras": ["/run/styx/cameras/b.sock"]}]
    assert restore_args(before) == [
        {"name": "mapping-3d-live", "cameras": ["/run/styx/cameras/a.sock"], "family": "apriltag_36h11", "tracked": True,
         "top_k": 5},
        {"name": "stereo-depth-live", "cameras": ["/run/styx/cameras/b.sock"], "additive": True}], restore_args(before)

    print("board-check: self-test passed (coral verdict, 5.0 V floor, AVG/P50/P90/P99/MAX stats, zero-min guard, slot-init KNOWN, plain-line table, acceleration, slot's app items, camera frames advancing (each camera read while counted), restart frames, pipeline results, add-ons, the robot from tags, /data clean, bench supply verdict)")
    return 0


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--self-test", action="store_true", help="run offline self-tests and exit")
    ap.add_argument("--board", help="the board's Orion address, orion+tcp://<ip>:9200")
    ap.add_argument("--serial")
    ap.add_argument("--family", help="the board file's [board] id, e.g. raze")
    ap.add_argument("--state", help="a directory that keeps each board's MACs between checks")
    ap.add_argument("--app", help="the application's web address, e.g. http://<ip>:5800")
    ap.add_argument("--nt-python", help="a python with pyntcore, for the NT item")
    ap.add_argument("--persist", action="store_true", help="the settings item: write a marker, restart the board, read it back, remove it")
    ap.add_argument("--no-load", action="store_true", help="skip the supply item's one-core load")
    ap.add_argument("--no-restarts", action="store_true",
                    help="skip the capture and the restart and kill items (they change the board's state)")
    ap.add_argument("--camera", help="a camera that must be listed with frames flowing, or * for any: Styx's camera id "
                                     "(the camera item), and on a PV slot the app's nickname for it (app-info)")
    ap.add_argument("--ssh-key", help="an OpenSSH private key of an operator the board has enrolled, for the ssh item "
                                      "on a board whose security switch is on")
    ap.add_argument("--ml-models", help="a folder holding the coral item's classifier and labels, put on a board that "
                                        "lacks them (default <state>/ml-models)")
    ap.add_argument("--json-out", help="write a structured zero-min Gaia-compatible JSON report to this path")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    if not a.board or not a.serial or not a.family:
        ap.error("--board, --serial, and --family are required unless --self-test is passed")
    host = re.search(r"//\[?([^\]/]+?)\]?:\d+", a.board)[1]
    rep = Report()
    leds = DarkLeds(a.board)
    leds.settle()
    try:
        checks(rep, a, host)
    finally:
        leds.end(rep)
    if a.json_out:
        rep.write_json(a.json_out, meta={"board": a.board, "serial": a.serial, "family": a.family})
    return 0 if rep.print() else 1


def checks(rep, a, host):
    """Every item but leds, in order, with the LED ring held dark around them (main)."""
    bench = on_bench(a.serial, bench_serials(a.state))
    check_mac(rep, a.board, a.serial, a.family, a.state)
    check_units(rep, a.board)
    check_journal(rep, a.board)
    check_kernel(rep, a.board)
    slot = board_slot(a.board)
    pv = is_pv_slot(slot)
    not_pv = f"the slot ({slot}) is not a PV product"
    if pv:
        check_data(rep, a.board)
    else:
        check_data(rep, a.board, app_dir=None)
    check_mdns(rep, a.board, host)
    styx = check_camera(rep, a.board, a.camera)
    results = check_results(rep, a.board, a.family, a.serial)
    check_robot(rep, a.board, results)
    addons = check_addons(rep, a.board, a.family, a.serial, host)
    if styx:
        check_supply(rep, a.board, load=not a.no_load, styx=True, bench=bench)
    elif pv or not a.app:
        check_supply(rep, a.board, load=not a.no_load, app=a.app, bench=bench)
    else:
        check_supply(rep, a.board, load=not a.no_load, no_camera=f"no {STYX_BRIDGE} runs, and {not_pv}", bench=bench)
    check_ssh(rep, a.board, host, a.ssh_key)
    if a.app:
        check_app(rep, a.app)
        if pv:
            check_app_info(rep, a.board, a.app, a.camera)
            if a.nt_python:
                check_nt(rep, a.app, a.nt_python, host)
        else:
            asked = ["app-info"] + (["nt", "app-version"] if a.nt_python else [])
            for name in asked:
                rep.skip(name, not_pv)
    # What changes the board's state comes after every read-only item. The coral item runs a classifier and puts the
    # pipeline back; then the capture (the board as it was), the restarts, and the settings item's reboot.
    check_coral(rep, a.board, a.family, a.serial, host,
                a.ml_models or (os.path.join(a.state, "ml-models") if a.state else None))
    if a.no_restarts:
        for name in RESTART_ITEMS:
            rep.skip(name, "--no-restarts")
    elif not styx:
        for name in RESTART_ITEMS:
            rep.skip(name, f"no {STYX_BRIDGE} runs on this image: no camera's frames to read after a restart")
    else:
        folder = (os.path.join(a.state, "captures") if a.state
                  else os.path.dirname(os.path.abspath(a.json_out)) if a.json_out else os.getcwd())
        check_capture(rep, a.board, a.family, a.serial, folder)
        kill = "systemctl kill -s KILL"
        check_restart(rep, a.board, "restart-lemnosd", "lemnosd", results=results)
        check_restart(rep, a.board, "restart-styx", "styx-service", results=results)
        if not check_restart(rep, a.board, "kill-lemnosd", "lemnosd", how=kill, results=results):
            run(a.board, "systemctl restart styx-service")
        check_restart(rep, a.board, "kill-styx", "styx-service", how=kill, results=results)
        check_addons_killed(rep, a.board, a.family, a.serial, host, addons)
    if a.persist:
        if pv and not a.app:
            rep.add("settings", False, ["a PhotonVision slot's settings item needs --app (the app's own setting)"])
            rep.skip("data-clean", "the board was not restarted")
            rep.skip("addons-boot", "the board was not restarted")
        else:
            check_settings(rep, a.board, a.app, pv)
            check_addons_boot(rep, a.board, a.family, a.serial, host, addons)
    else:
        rep.skip("settings", "needs --persist (it restarts the board)")
        rep.skip("data-clean", "needs --persist (it judges the boot after that restart)")
        rep.skip("addons-boot", "needs --persist (it judges the boot after that restart)")


if __name__ == "__main__":
    sys.exit(main())
