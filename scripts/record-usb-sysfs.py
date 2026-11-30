#!/usr/bin/env python3
"""Records this computer's USB tree from sysfs, the part `atlas doctor usb` reads, as a fixture.

    scripts/record-usb-sysfs.py <out file>       (made new; an existing one is refused)

The recording is a text manifest, one line per file or link, at its path under /sys (no colon-named files in the
repository: Windows cannot check them out). The tests rebuild the tree from it (tests/doctor.rs):
    f <path> <contents, one line>
    l <path> <link target>
What is kept:
- bus/usb/devices/<name>: a relative link to the device, as the kernel makes it;
- each USB device: idVendor, idProduct, product, manufacturer, speed, maxchild, devnum, busnum, version;
- each port (`usb1-port4`, `1-4.4-port1`): state, connect_type, over_current_count;
- each root hub's PCI controller: vendor, device, class, and its `driver` link into bus/pci/drivers.
Serial numbers are left out: a fixture never carries this computer's devices' serials.
"""

import os
import re
import shutil
import sys
import tempfile

SYS = "/sys"
DEVICE_ATTRS = ["idVendor", "idProduct", "product", "manufacturer", "speed", "maxchild", "devnum", "busnum", "version"]
PORT_ATTRS = ["state", "connect_type", "over_current_count"]
PCI_ATTRS = ["vendor", "device", "class"]
PORT = re.compile(r"^(usb\d+|\d+-[\d.]+)-port\d+$")


def read(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            return f.read()
    except OSError:
        return None


def copy_attrs(src, dst, names):
    os.makedirs(dst, exist_ok=True)
    for name in names:
        text = read(os.path.join(src, name))
        if text is not None:
            with open(os.path.join(dst, name), "w", encoding="utf-8") as f:
                f.write(text)


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: scripts/record-usb-sysfs.py <out file>")
    out = sys.argv[1]
    if os.path.exists(out):
        sys.exit(f"record-usb-sysfs: {out} exists; give a new file")
    scratch = tempfile.mkdtemp(prefix="record-usb-sysfs.")
    root = os.path.join(scratch, "sys")
    links = os.path.join(root, "bus/usb/devices")
    os.makedirs(links)
    devices = os.path.join(SYS, "bus/usb/devices")
    for name in sorted(os.listdir(devices)):
        if ":" in name:
            continue  # interfaces: only their ports are kept, below
        real = os.path.realpath(os.path.join(devices, name))
        rel = os.path.relpath(real, SYS)
        dst = os.path.join(root, rel)
        copy_attrs(real, dst, DEVICE_ATTRS)
        os.symlink(os.path.relpath(dst, links), os.path.join(links, name))
        # Ports sit in the device's first interface (a hub's) or, for a root hub, in N-0:1.0.
        for entry in sorted(os.listdir(real)):
            iface = os.path.join(real, entry)
            if ":" not in entry or not os.path.isdir(iface):
                continue
            for port in sorted(os.listdir(iface)):
                if PORT.match(port):
                    copy_attrs(os.path.join(iface, port), os.path.join(dst, entry, port), PORT_ATTRS)
        if name.startswith("usb"):
            pci = os.path.dirname(real)
            pci_dst = os.path.dirname(dst)
            copy_attrs(pci, pci_dst, PCI_ATTRS)
            driver = os.path.join(pci, "driver")
            if os.path.islink(driver) and not os.path.lexists(os.path.join(pci_dst, "driver")):
                drv = os.path.join(root, "bus/pci/drivers", os.path.basename(os.path.realpath(driver)))
                os.makedirs(drv, exist_ok=True)
                os.symlink(os.path.relpath(drv, pci_dst), os.path.join(pci_dst, "driver"))
    lines = []
    for here, dirs, files in os.walk(root):
        dirs.sort()
        for name in sorted(dirs + files):
            path = os.path.join(here, name)
            rel = os.path.relpath(path, root)
            if os.path.islink(path):
                lines.append(f"l {rel} {os.readlink(path)}")
            elif os.path.isfile(path):
                with open(path, encoding="utf-8") as f:
                    lines.append(f"f {rel} {f.read().strip()}")
    with open(out, "x", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    shutil.rmtree(scratch)
    print(f"record-usb-sysfs: {out} ({len(lines)} entries)")


if __name__ == "__main__":
    main()
