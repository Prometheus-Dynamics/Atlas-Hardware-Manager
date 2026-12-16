"""Read PhotonVision's UI websocket (/websocket_data) with the standard library only.

PV sends msgpack frames (DataSocketHandler, MessagePackFactory): on connect the whole configuration
({"settings": {"general": {...}}, "cameraSettings": [...]}), then "metrics" (DeviceMetrics: cpuThr, ...) and
"updatePipelineResult" ({<camera uniqueName>: {"fps": ...}}) as they happen. read(host, port, seconds) returns every
decoded message seen in that time.
"""

import base64
import os
import socket
import struct
import time


def _unpack(b, i):
    t = b[i]
    i += 1
    if t <= 0x7F:
        return t, i
    if 0x80 <= t <= 0x8F:
        return _map(b, i, t & 0x0F)
    if 0x90 <= t <= 0x9F:
        return _arr(b, i, t & 0x0F)
    if 0xA0 <= t <= 0xBF:
        n = t & 0x1F
        return b[i : i + n].decode("utf-8", "replace"), i + n
    if t >= 0xE0:
        return t - 0x100, i
    fixed = {0xC0: None, 0xC2: False, 0xC3: True}
    if t in fixed:
        return fixed[t], i
    ints = {0xCC: ">B", 0xCD: ">H", 0xCE: ">I", 0xCF: ">Q", 0xD0: ">b", 0xD1: ">h", 0xD2: ">i", 0xD3: ">q",
            0xCA: ">f", 0xCB: ">d"}
    if t in ints:
        f = ints[t]
        n = struct.calcsize(f)
        return struct.unpack_from(f, b, i)[0], i + n
    sized = {0xD9: (">B", "s"), 0xDA: (">H", "s"), 0xDB: (">I", "s"), 0xC4: (">B", "b"), 0xC5: (">H", "b"),
             0xC6: (">I", "b"), 0xDC: (">H", "a"), 0xDD: (">I", "a"), 0xDE: (">H", "m"), 0xDF: (">I", "m")}
    if t in sized:
        f, kind = sized[t]
        n = struct.unpack_from(f, b, i)[0]
        i += struct.calcsize(f)
        if kind == "s":
            return b[i : i + n].decode("utf-8", "replace"), i + n
        if kind == "b":
            return bytes(b[i : i + n]), i + n
        return (_arr if kind == "a" else _map)(b, i, n)
    exts = {0xD4: 1, 0xD5: 2, 0xD6: 4, 0xD7: 8, 0xD8: 16}
    if t in exts:
        return None, i + 1 + exts[t]
    if t in (0xC7, 0xC8, 0xC9):
        f = {0xC7: ">B", 0xC8: ">H", 0xC9: ">I"}[t]
        n = struct.unpack_from(f, b, i)[0]
        return None, i + struct.calcsize(f) + 1 + n
    raise ValueError(f"msgpack: unknown type byte 0x{t:02x} at {i - 1}")


def _arr(b, i, n):
    out = []
    for _ in range(n):
        v, i = _unpack(b, i)
        out.append(v)
    return out, i


def _map(b, i, n):
    out = {}
    for _ in range(n):
        k, i = _unpack(b, i)
        v, i = _unpack(b, i)
        out[k if isinstance(k, (str, int, float, bool, type(None))) else repr(k)] = v
    return out, i


def unpack(data):
    value, _ = _unpack(bytes(data), 0)
    return value


def _recv_exact(sock, n):
    buf = b""
    while len(buf) < n:
        chunk = sock.recv(n - len(buf))
        if not chunk:
            raise ConnectionError("websocket closed")
        buf += chunk
    return buf


def _frame(sock):
    h = _recv_exact(sock, 2)
    fin, op, masked, n = h[0] & 0x80, h[0] & 0x0F, h[1] & 0x80, h[1] & 0x7F
    if n == 126:
        n = struct.unpack(">H", _recv_exact(sock, 2))[0]
    elif n == 127:
        n = struct.unpack(">Q", _recv_exact(sock, 8))[0]
    mask = _recv_exact(sock, 4) if masked else None
    data = _recv_exact(sock, n)
    if mask:
        data = bytes(c ^ mask[k % 4] for k, c in enumerate(data))
    return bool(fin), op, data


def _send(sock, op, data=b""):
    mask = os.urandom(4)
    n = len(data)
    head = bytes([0x80 | op])
    if n < 126:
        head += bytes([0x80 | n])
    elif n < 65536:
        head += bytes([0x80 | 126]) + struct.pack(">H", n)
    else:
        head += bytes([0x80 | 127]) + struct.pack(">Q", n)
    sock.sendall(head + mask + bytes(c ^ mask[k % 4] for k, c in enumerate(data)))


def read(host, port=5800, seconds=8.0, path="/websocket_data"):
    """Every msgpack message PV sends in `seconds` after connecting, decoded."""
    sock = socket.create_connection((host, port), timeout=10)
    try:
        key = base64.b64encode(os.urandom(16)).decode()
        sock.sendall(
            f"GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode()
        )
        head = b""
        while b"\r\n\r\n" not in head:
            chunk = sock.recv(1)
            if not chunk:
                raise ConnectionError("websocket: no handshake answer")
            head += chunk
        if b" 101 " not in head.split(b"\r\n", 1)[0]:
            raise ConnectionError(f"websocket: {head.split(b'\r\n', 1)[0].decode(errors='replace')}")
        out, parts, end = [], b"", time.time() + seconds
        while time.time() < end:
            sock.settimeout(max(0.1, end - time.time()))
            try:
                fin, op, data = _frame(sock)
            except (socket.timeout, TimeoutError):
                break
            if op == 0x9:
                _send(sock, 0xA, data)
                continue
            if op == 0x8:
                break
            if op in (0x0, 0x1, 0x2):
                parts += data
                if fin:
                    try:
                        out.append(unpack(parts))
                    except (ValueError, IndexError, struct.error):
                        pass
                    parts = b""
        try:
            _send(sock, 0x8, struct.pack(">H", 1000))
        except OSError:
            pass
        return out
    finally:
        sock.close()


def summary(messages):
    """The General page fields, the cameras listed, the best FPS seen per camera, and the CPU throttle text."""
    general, cameras, fps, thr = {}, [], {}, None
    for m in messages:
        if not isinstance(m, dict):
            continue
        s = m.get("settings")
        if isinstance(s, dict) and isinstance(s.get("general"), dict):
            general = s["general"]
        if isinstance(m.get("cameraSettings"), list):
            cameras = [c.get("nickname") or c.get("uniqueName") for c in m["cameraSettings"] if isinstance(c, dict)]
        r = m.get("updatePipelineResult")
        if isinstance(r, dict):
            for cam, d in r.items():
                if isinstance(d, dict) and isinstance(d.get("fps"), (int, float)):
                    fps[cam] = max(fps.get(cam, 0), d["fps"])
        mt = m.get("metrics")
        if isinstance(mt, dict) and "cpuThr" in mt:
            thr = mt["cpuThr"]
    return general, cameras, fps, thr
