#!/usr/bin/env python3
"""Set the reference camera's pitch and yaw, and give Kuluu the same view (kuluu-next-xjqd).

Reference: yaw turns with Arrow Left/Right through the control port `key` command. Pitch comes
from a synthetic right-button drag: SDL3 mouse events pushed with SDL_PushEvent through the
`lua` command (LuaJIT ffi), one event per control call, one game frame between calls.
Kuluu: the key-drive `{"camera":{"pitch":..,"yaw":..}}` line, read back with `world_input`.

Conventions (kuluu-next-xjqd):
  pitch    camera look pitch in radians as the reference reports it: 0 is the horizon, negative
           looks down. The zone-in view is -0.359. Kuluu's chase pitch is the negation.
  look-rot compass byte of the view direction, as in `!pos ... ROT` (0 = +x, rising toward -z).
           The zone-in view looks along the player heading. Kuluu yaw is -rot*tau/256 - pi/2.

The reference side is open loop unless the reference runs with FFXI_MOTIONLOG=<file>. Then the
tool reads the camera eye and look rows, reports the achieved pitch and yaw, and corrects up to
three times; it also learns the sign of the arrow key from the first yaw move.

  camera_view.py reference --port 54300 --pitch 0 --look-rot 64 [--start-rot 64] [--motionlog F]
  camera_view.py kuluu --port 9538 --pitch 0 --look-rot 64
  camera_view.py drag --port 54300 --dy -60            # raw right-drag, for calibration
"""
import argparse, json, math, socket, sys, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from reference_packet_tap import Control  # noqa: E402

TAU = 2 * math.pi
RESET_PITCH = -0.359  # zone-in and !pos view (docs/mouse-cam-view-and-mouse-control-observations.json)
ARROW_RAD_PER_FRAME = 0.0558  # Arrow Left/Right orbit rate, same document
PITCH_RAD_PER_PX = 0.0075  # live w37: 40 to 65 px moved 0.0075 to 0.0099 rad per px; the closed loop corrects the rest
KEY_LATENCY_FRAMES = 4  # a held arrow keeps turning about this many frames after key-up (measured live, w37)
STEP_PX = 12  # pointer travel per frame; the yaw limiter shows the rig rate-limits
SETTLE_FRAMES = 30
PITCH_TOL, YAW_TOL = 0.03, 0.05
SDL_SYMBOLS = ("SDL_PushEvent", "SDL_GetWindows", "SDL_GetWindowID", "SDL_GetWindowSize")

# SDL3 event layout (include/SDL3/SDL_events.h): type u32 @0, windowID u32 @16, which u32 @20.
# Motion: state u32 @24, x,y,xrel,yrel f32 @28..40. Button: button u8 @24, down u8 @25, clicks u8 @26,
# x,y f32 @28,32. Type 0x400 motion, 0x401 button down, 0x402 button up. Right button is 3.
POINTER = r"""
local ffi = require('ffi')
pcall(ffi.cdef, [[ bool SDL_PushEvent(void* e); void** SDL_GetWindows(int* count);
  uint32_t SDL_GetWindowID(void* w); bool SDL_GetWindowSize(void* w, int* wd, int* ht); ]])
local n = ffi.new('int[1]')
local wins = ffi.C.SDL_GetWindows(n)
if wins == nil or n[0] < 1 then return { ok = false, why = 'no window' } end
local win = wins[0]
local P = rawget(_G, 'kuluu_ptr') or { x = 0, y = 0 }
_G.kuluu_ptr = P
local e = ffi.new('uint8_t[128]')
local u32, f32 = ffi.cast('uint32_t*', e), ffi.cast('float*', e)
local function motion(dx, dy)
  ffi.fill(e, 128)
  P.x, P.y = P.x + dx, P.y + dy
  u32[0], u32[4], u32[5], u32[6] = 0x400, ffi.C.SDL_GetWindowID(win), 1, 4
  f32[7], f32[8], f32[9], f32[10] = P.x, P.y, dx, dy
  return ffi.C.SDL_PushEvent(ffi.cast('void*', e))
end
local function button(type, down)
  ffi.fill(e, 128)
  u32[0], u32[4], u32[5] = type, ffi.C.SDL_GetWindowID(win), 1
  e[24], e[25], e[26] = 3, down, 1
  f32[7], f32[8] = P.x, P.y
  return ffi.C.SDL_PushEvent(ffi.cast('void*', e))
end
local act = '@ACTION@'
if act == 'down' then
  local w, h = ffi.new('int[1]'), ffi.new('int[1]')
  ffi.C.SDL_GetWindowSize(win, w, h)
  P.x, P.y = w[0] / 2, h[0] / 2
  motion(0, 0)
  return { ok = button(0x401, 1) }
elseif act == 'move' then
  return { ok = motion(@DX@, @DY@) }
end
return { ok = button(0x402, 0) }
"""


class CameraError(Exception):
    pass


def wrap(a):
    return (a + math.pi) % TAU - math.pi


def pointer_code(action, dx=0, dy=0):
    if action not in ("down", "move", "up"):
        raise CameraError(f"unknown pointer action {action!r}")
    code = POINTER.replace("@ACTION@", action).replace("@DX@", repr(float(dx))).replace("@DY@", repr(float(dy)))
    for word in ("os.", "io.", "load", "write_", "alloc"):
        if word in code:
            raise CameraError(f"pointer template contains {word!r}")
    return code


class Reference(Control):
    """Control connection with the non-lua commands this tool needs."""

    def call(self, cmd, **args):
        self.rid += 1
        self.sock.sendall((json.dumps({"id": self.rid, "cmd": cmd, "args": args}) + "\n").encode())
        while True:
            while b"\n" in self.buf:
                line, self.buf = self.buf.split(b"\n", 1)
                if not line.strip():
                    continue
                msg = json.loads(line)
                if msg.get("id") != self.rid:
                    continue
                if not msg.get("ok"):
                    raise CameraError(msg.get("error") or f"{cmd} refused")
                return msg.get("result")
            data = self.sock.recv(1 << 20)
            if not data:
                raise ConnectionError("control port closed")
            self.buf += data

    def pointer(self, action, dx=0, dy=0):
        res = self.lua(pointer_code(action, dx, dy))
        if not (isinstance(res, dict) and res.get("ok") is True):
            raise CameraError(f"pointer {action} refused: {res}")

    def wait(self, frames):
        self.call("wait", frames=int(frames))


def drag_dy(ctl, total_dy):
    """Right-button drag of total_dy pixels down the screen (negative raises the view)."""
    ctl.pointer("down")
    ctl.wait(2)
    left = total_dy
    while abs(left) > 1e-6:
        step = max(-STEP_PX, min(STEP_PX, left))
        ctl.pointer("move", 0, step)
        ctl.wait(1)
        left -= step
    ctl.wait(2)
    ctl.pointer("up")


def turn_yaw(ctl, delta, key_for_positive):
    """Hold an arrow key for the frames that turn the view by delta radians (positive = look rotation up)."""
    total = round(abs(delta) / ARROW_RAD_PER_FRAME)
    if total < 1:
        return 0
    frames = max(total - KEY_LATENCY_FRAMES, 0)  # a bare tap turns about 2 frames (0.11 rad), live w37
    key = key_for_positive if delta > 0 else {"left": "right", "right": "left"}[key_for_positive]
    ctl.call("key", key=key, down=True)
    try:
        if frames:
            ctl.wait(frames)
    finally:
        ctl.call("key", key=key, down=False)
    return frames


def read_motionlog(path):
    """(pitch, look_rot_radians) from the last whole row, or None. Row: ns dt px py pz ex ey ez lx ly lz n.

    Eye and look are game coordinates with y down. Look direction angle is atan2(-dz, dx).
    """
    try:
        rows = Path(path).read_text().splitlines()
    except OSError:
        return None
    for line in reversed(rows[-5:]):
        f = line.split()
        if len(f) != 12:
            continue
        ex, ey, ez, lx, ly, lz = map(float, f[5:11])
        horiz = math.hypot(lx - ex, lz - ez)
        if horiz < 1e-6:
            continue
        return math.atan2(ey - ly, horiz), math.atan2(-(lz - ez), lx - ex)
    return None


def set_reference(ctl, pitch, look_rot, start_rot=None, motionlog=None, key_for_positive="right",
                  passes=3, sleep=time.sleep):
    target_yaw = look_rot * TAU / 256
    cur_pitch, cur_yaw = RESET_PITCH, (start_rot * TAU / 256 if start_rot is not None else None)
    log = read_motionlog(motionlog) if motionlog else None
    if log:
        cur_pitch, cur_yaw = log
    if cur_yaw is None:
        raise CameraError("need --start-rot (the !pos rotation byte) or --motionlog")
    report = {"passes": []}
    for i in range(passes if motionlog else 1):
        dyaw, dpitch = wrap(target_yaw - cur_yaw), pitch - cur_pitch
        if motionlog and abs(dyaw) < YAW_TOL and abs(dpitch) < PITCH_TOL:
            break
        frames = turn_yaw(ctl, dyaw, key_for_positive)
        if dpitch:
            drag_dy(ctl, -dpitch / PITCH_RAD_PER_PX)
        ctl.wait(SETTLE_FRAMES)
        entry = {"dyaw": dyaw, "dpitch": dpitch, "arrow_frames": frames, "key_for_positive": key_for_positive}
        if motionlog:
            sleep(0.2)
            seen = read_motionlog(motionlog)
            if not seen:
                raise CameraError(f"no camera rows in {motionlog}")
            cur_pitch, cur_yaw = seen
            err = abs(wrap(target_yaw - cur_yaw))
            if frames and err > abs(dyaw) + 0.2:
                key_for_positive = {"left": "right", "right": "left"}[key_for_positive]
                entry["flipped_key"] = True
            entry["achieved"] = {"pitch": cur_pitch, "look_rot_rad": cur_yaw}
        report["passes"].append(entry)
    report["assumed_open_loop"] = not motionlog
    report["target"] = {"pitch": pitch, "look_rot_rad": target_yaw}
    return report


def kuluu_angles(pitch, look_rot):
    """Kuluu chase pitch and yaw for a reference pitch and look rotation byte."""
    return -pitch, wrap(-look_rot * TAU / 256 - math.pi / 2)


def set_kuluu(port, pitch, look_rot, host="127.0.0.1", timeout=5.0):
    kp, ky = kuluu_angles(pitch, look_rot)
    sock = socket.create_connection((host, port), timeout=timeout)
    buf = b""

    def send(obj, reply=False):
        nonlocal buf
        sock.sendall((json.dumps(obj) + "\n").encode())
        while reply:
            while b"\n" in buf:
                line, buf = buf.split(b"\n", 1)
                if line.strip():
                    return json.loads(line)
            data = sock.recv(1 << 20)
            if not data:
                raise ConnectionError("key-drive closed")
            buf += data

    send({"camera": {"pitch": kp, "yaw": ky}})
    time.sleep(0.5)
    cam = (send({"query": "world_input"}, reply=True) or {}).get("camera") or {}
    got = (cam.get("chase_pitch"), cam.get("chase_yaw"))
    if got[0] is None or abs(got[0] - kp) > 0.02 or abs(wrap(got[1] - ky)) > 0.02:
        raise CameraError(f"Kuluu camera readback {got} differs from requested {(kp, ky)}")
    return {"requested": {"pitch": kp, "yaw": ky}, "readback": {"pitch": got[0], "yaw": got[1]}}


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("reference", "kuluu"):
        p = sub.add_parser(name)
        p.add_argument("--port", type=int, required=True)
        p.add_argument("--pitch", type=float, required=True, help="radians, 0 = horizon, negative looks down")
        p.add_argument("--look-rot", type=float, required=True, help="view direction as a !pos rotation byte")
    r = sub.choices["reference"]
    r.add_argument("--start-rot", type=float, help="view rotation byte now, right after !pos (default: motionlog)")
    r.add_argument("--motionlog", help="FFXI_MOTIONLOG file of this reference, for closed-loop correction")
    r.add_argument("--yaw-key", choices=("left", "right"), default="right",
                   help="arrow key that raises the rotation byte (assumed; learned with --motionlog)")
    d = sub.add_parser("drag")
    d.add_argument("--port", type=int, required=True)
    d.add_argument("--dy", type=float, required=True, help="pixels down the screen; negative raises the view")
    args = ap.parse_args(argv)
    try:
        if args.cmd == "kuluu":
            out = set_kuluu(args.port, args.pitch, args.look_rot)
        elif args.cmd == "drag":
            drag_dy(Reference(args.port), args.dy)
            out = {"dragged_px": args.dy}
        else:
            out = set_reference(Reference(args.port), args.pitch, args.look_rot, args.start_rot,
                                args.motionlog, args.yaw_key)
    except (CameraError, OSError, ConnectionError) as err:
        print(f"camera_view: {err}", file=sys.stderr)
        return 2
    print(json.dumps(out))
    return 0


if __name__ == "__main__":
    sys.exit(main())
