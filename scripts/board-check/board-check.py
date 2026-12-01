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
              an unknown line is RED until it has an owner here.
  kernel      under-voltage, throttling, mmc/USB errors, I/O errors, OOM kills, ext4/erofs/verity errors.
  data        the application's data store is writable by its user; no sqlite/SQLException/read-only/
              permission denied/EACCES/EROFS line in the journal; Orion's stores under /data/orion owned right.
  app         the application answers on --app (HTTP 200).
  nt          (--nt-python) an NT4 server on this PC: the app connects to it and publishes /photonvision/version.
              The app's ntServerAddress is pointed at this PC for the check and put back after.
  app-version (with nt) the version the app publishes is a real one, not dev-unknown.
  app-info    the app's General page as its UI websocket sends it (scripts/board-check/pv_ws.py): Version and Image
              Version are real, Platform, GPU and CPU Throttling are named; with --camera the camera is listed and
              its frames flow (FPS > 0).
  persist     (--persist) a setting written through the app's API survives a reboot; then it is put back.
Exit 0 when every item is GREEN, 1 otherwise, 2 when the board cannot be reached.
"""

import argparse
import hashlib
import io
import json
import os
import re
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.request
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
ORION_RUN = os.environ.get("ORION_RUN", "/mnt/nvme-wd/atlas/target/orion-probe/release/orion-run")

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
    (r"slot-init: |watchdog armed: \d+ s .*slot-init feeds it|the boot disk \S+ is listed after \d+ ms|waiting up to \d+ s for the boot disk",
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
]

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

    def add(self, name, ok, lines):
        self.items.append((name, ok, lines))

    def print(self):
        for name, ok, lines in self.items:
            print(f"{'GREEN' if ok else 'RED  '}  {name}")
            for line in lines:
                print(f"         {line}")
        return all(ok for _n, ok, _l in self.items)


def triage(lines):
    """[(line, owner, verdict, why)] for each line; unknown lines get owner None."""
    out = []
    for line in lines:
        for pat, owner, verdict, why in KNOWN:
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
    rep.add("journal", ok, lines or ["no warning-or-worse line since boot"])


def check_kernel(rep, board):
    _rc, out = run(board, "journalctl -b -k --no-pager -o cat")
    bad = [l for l in out.splitlines() if KERNEL_BAD.search(l)]
    lines = [f"kernel: {l[:200]}" for l in bad] or ["no power, thermal, storage, USB, OOM or verity error"]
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
    lines, ok = [], True
    _rc, out = run(board, f"ls -ld /data/app /data/calibrations /data/orion /data/orion/node {app_dir} 2>&1; "
                          f"find {app_dir} -name '*.sqlite' -exec ls -l {{}} \\;")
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
    lines, ok, version = [], False, None
    try:
        set_app_network_config(app, original | {"ntServerAddress": pc})
        for line in server.stdout:
            line = line.strip()
            if line.startswith("VERSION "):
                ok = True
                lines.append(f"the app connected to this PC's NT4 server ({pc}:5810) and published /photonvision/version = {line[8:]}")
                version = line[8:]
                break
        if not ok:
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
end = time.time() + int(sys.argv[1])
while time.time() < end:
    v = inst.getEntry("/photonvision/version").getValue()
    if v.isValid():
        print("VERSION", v.value(), flush=True)
        break
    time.sleep(0.5)
"""


def boot_id(board):
    """The board's boot id, or None while it cannot be reached (rebooting)."""
    p = subprocess.run([ORION_RUN, board, "root", "cat /proc/sys/kernel/random/boot_id"],
                       capture_output=True, text=True, timeout=180)
    m = re.match(r"\s*([0-9a-f-]{36})\s*\[exit 0\]", p.stdout)
    return m[1] if m else None


def check_persist(rep, board, app):
    original = app_network_config(app)
    marked = original | {"hostname": f"board-check-{int(time.time())}", "shouldManage": False}
    lines, rebooted, kept = [], False, False
    try:
        ok = set_app_network_config(app, marked)
        lines.append(f"set hostname {marked['hostname']!r} through the app's API: {'read back' if ok else 'NOT read back'}")
        before = boot_id(board)
        subprocess.run([ORION_RUN, board, "root", "systemctl reboot"], capture_output=True, timeout=60)
        deadline = time.time() + 300
        while time.time() < deadline and not rebooted:
            time.sleep(5)
            now = boot_id(board)
            rebooted = now is not None and now != before
        back = None
        while rebooted and time.time() < deadline and back is None:
            try:
                back = app_network_config(app)
            except OSError:
                time.sleep(3)
        kept = back is not None and back.get("hostname") == marked["hostname"]
        lines.append(f"rebooted (new boot id): {'yes' if rebooted else 'NO'}; setting kept: {'yes' if kept else 'NO'}")
    finally:
        restored = set_app_network_config(app, original)
        lines.append(f"put back: {'yes' if restored else 'NO'}")
    rep.add("persist", ok and rebooted and kept and restored, lines)


def pv_ws():
    import importlib.util
    spec = importlib.util.spec_from_file_location("pv_ws", os.path.join(HERE, "pv_ws.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


UNNAMED = ("", "dev-unknown", "unknown", "Unknown", "UNKNOWN", None)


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
    for key, label in (("hardwarePlatform", "Platform"), ("hardwareModel", "Model"), ("gpuAcceleration", "GPU")):
        v = general.get(key)
        good = v not in UNNAMED
        ok &= good
        lines.append(f"{label}: {v!r}" + ("" if good else " (owner Styx: not detected)"))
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


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--board", required=True, help="the board's Orion address, orion+tcp://<ip>:9200")
    ap.add_argument("--serial", required=True)
    ap.add_argument("--family", required=True, help="the board file's [board] id, e.g. raze")
    ap.add_argument("--state", help="a directory that keeps each board's MACs between checks")
    ap.add_argument("--app", help="the application's web address, e.g. http://<ip>:5800")
    ap.add_argument("--nt-python", help="a python with pyntcore, for the NT item")
    ap.add_argument("--persist", action="store_true", help="also reboot the board to prove the app's settings persist")
    ap.add_argument("--camera", help="a camera the app must list with frames flowing (its nickname, or * for any)")
    a = ap.parse_args()
    host = re.search(r"//\[?([^\]/]+?)\]?:\d+", a.board)[1]
    rep = Report()
    check_mac(rep, a.board, a.serial, a.family, a.state)
    check_units(rep, a.board)
    check_journal(rep, a.board)
    check_kernel(rep, a.board)
    check_data(rep, a.board)
    if a.app:
        check_app(rep, a.app)
        check_app_info(rep, a.board, a.app, a.camera)
        if a.nt_python:
            check_nt(rep, a.app, a.nt_python, host)
        if a.persist:
            check_persist(rep, a.board, a.app)
    return 0 if rep.print() else 1


if __name__ == "__main__":
    sys.exit(main())
