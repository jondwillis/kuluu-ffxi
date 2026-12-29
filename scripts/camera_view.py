#!/usr/bin/env python3
"""Set the reference camera's pitch, yaw, and distance, and give Kuluu the same view (kuluu-next-xjqd).

Reference: yaw turns with Arrow Left/Right through the control port `key` command. Pitch comes
from a synthetic right-button drag: SDL3 mouse events pushed with SDL_PushEvent through the
`lua` command (LuaJIT ffi), one event per control call, one game frame between calls.
Kuluu: the key-drive `{"camera":{"pitch":..,"yaw":..,"distance":..}}` line, read back with `world_input`.

Conventions (kuluu-next-xjqd):
  pitch    camera look pitch in radians as the reference reports it: 0 is the horizon, negative
           looks down. The zone-in view is -0.359. Kuluu's chase pitch is the negation.
  distance horizontal eye-to-player standoff in yalms. Kuluu's chase_distance is the same standoff and
           the request clamps to 3..6. The reference value is the motion-log eye minus the player
           position in x and z; the reference side needs --motionlog and turns the mouse wheel.
  look-rot compass byte of the view direction, as in `!pos ... ROT` (0 = +x, rising toward -z).
           The zone-in view looks along the player heading. Kuluu yaw is -rot*tau/256 - pi/2.

The reference side is open loop unless the reference runs with FFXI_MOTIONLOG=<file>. Then the
tool reads the camera eye and look rows and corrects until both are within tolerance. Each pitch pass
re-estimates the signed drag gain from the last readback, which varies 2 to 3 times and can change
sign, and moves at most STEP_MAX_RAD. It also learns the sign of the arrow key from the first yaw move.
A loop that ends outside tolerance prints its report with `final_error` and exits 2.

Kuluu clamps chase pitch to KULUU_PITCH_CLAMP, short of vertical. Below chase pitch
KULUU_FLOOR_PITCH the Kuluu eye is on its floor and closes in along the ground.
Open loop takes the start pitch from --start-pitch, else from the reference view matrix
(reference_readback.py pins), else it assumes the zone-in reset pitch and says so on stderr.
When the view matrix gave the start pitch, the tool reads it again after the turn and sends up to
PITCH_CORRECTIONS pitch-only drags until the readback is within PITCH_ACCEPT. The drag gain can be twice
the open-loop guess, most often after a yaw turn in the same call. It exits 2 when the pitch stays outside.

The arrow keys orbit at a fixed speed in time, so one held frame turns further at a lower frame rate.
The reference side takes the rate from --fps, else from the launcher's record of the control port.
Without either it assumes the launcher default of 15 FPS and says so on stderr.

  camera_view.py reference --port 54300 --pitch 0 --look-rot 64 [--start-rot 64] [--motionlog F]
  camera_view.py reference --port 54300 --pitch 0 --look-rot 64 --distance 5 --motionlog F
  camera_view.py kuluu --port 9538 --pitch 0 --look-rot 64 [--distance 5]
  camera_view.py kuluu --port 9538 --distance 4.0   (distance only; pitch and yaw untouched)
  camera_view.py drag --port 54300 --dy -60            # raw right-drag, for calibration
"""
import argparse, json, math, socket, sys, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import client_pacing  # noqa: E402
import key_drive_reply  # noqa: E402
import reference_readback as rb  # noqa: E402
from reference_packet_tap import Control  # noqa: E402

TAU = 2 * math.pi
RESET_PITCH = -0.359  # zone-in and !pos view (docs/mouse-cam-view-and-mouse-control-observations.json)
ARROW_RAD_PER_FRAME = 0.0558  # Arrow Left/Right orbit per frame at ARROW_RATE_FPS, same document
ARROW_RATE_FPS = 30
LAUNCH_DEFAULT_FPS = 15  # run-reference.py pacing_default with no FFXI_VERIFICATION_FPS_DIVISOR
PITCH_RAD_PER_PX = 0.0097  # open-loop guess only. The sign differs per launch (w11 positive raised, w13 and w14 lowered); 0.0055-0.0110 rad/px
PITCH_LIMIT = 1.0  # the reference pitch stalls near 1.05; never aim past this
PROBE_PX = 10  # first drag of a closed loop: small, so a wrong guess of the sign costs about 0.1 rad
DAMP = 0.8  # fraction of the computed step sent per pass, so a nonlinear gain does not overshoot
DRAG_MAX_PX = 150  # per-pass drag cap so one bad gain cannot slam the limit
STEP_MAX_RAD = 0.3  # closed-loop pitch change aimed for in one pass, so a gain 3x too low stays under 0.9 rad
CLOSED_LOOP_PASSES = 10
GROWTH_LIMIT = 3  # wrong-way passes in a row; one reading of the wrong sign costs two, the move and the move back
YAW_ACCEPT = math.radians(5)  # the yaw error a paired view may keep; an arrow tap can exceed YAW_TOL
KULUU_PITCH_CLAMP = math.pi / 2 - 0.05  # +/- ChaseCamera::PITCH_MIN and PITCH_MAX
KULUU_FLOOR_PITCH = -0.3151  # ChaseCamera::FLOOR_PITCH
KEY_LATENCY_FRAMES = 4  # a held arrow keeps turning about this many frames after key-up (measured live, w37)
STEP_PX = 12  # pointer travel per frame; the yaw limiter shows the rig rate-limits
SETTLE_FRAMES = 30
PITCH_TOL, YAW_TOL = 0.03, 0.05
PITCH_ACCEPT = 0.05  # open-loop pitch error against the view-matrix readback
PITCH_CORRECTIONS = 4
SDL_SYMBOLS = ("SDL_PushEvent", "SDL_GetWindows", "SDL_GetWindowID", "SDL_GetWindowSize")
DIST_MIN, DIST_MAX = 3.0, 6.0  # Kuluu ChaseCamera::DIST_MIN and DIST_MAX
DIST_TOL = 0.15
WHEEL_GUESS_YALMS = -0.5  # assumed distance change per notch of positive wheel; learned from the first move
WHEEL_NOTCH_LIMIT = 12

# SDL3 event layout (include/SDL3/SDL_events.h): type u32 @0, windowID u32 @16, which u32 @20.
# Motion: state u32 @24, x,y,xrel,yrel f32 @28..40. Button: button u8 @24, down u8 @25, clicks u8 @26,
# x,y f32 @28,32. Type 0x400 motion, 0x401 button down, 0x402 button up. Right button is 3.
# Wheel 0x403: windowID u32 @16, which u32 @20, x,y f32 @24,28, direction u32 @32 (0 normal).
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
elseif act == 'wheel' then
  ffi.fill(e, 128)
  u32[0], u32[4], u32[5] = 0x403, ffi.C.SDL_GetWindowID(win), 1
  f32[6], f32[7] = 0, @DY@
  return { ok = ffi.C.SDL_PushEvent(ffi.cast('void*', e)) }
end
return { ok = button(0x402, 0) }
"""


class CameraError(Exception):
    pass


def wrap(a):
    return (a + math.pi) % TAU - math.pi


def pointer_code(action, dx=0, dy=0):
    if action not in ("down", "move", "up", "wheel"):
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

    def wheel(self, notches):
        res = self.lua(pointer_code("wheel", 0, notches))
        if not (isinstance(res, dict) and res.get("ok") is True):
            raise CameraError(f"wheel refused: {res}")

    def wait(self, frames):
        self.call("wait", frames=int(frames))


def drag_dy(ctl, total_dy):
    """Right-button drag of total_dy pixels down the screen (the sign of its effect on pitch differs per reference launch)."""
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


def reference_fps(port, requested=None):
    """Return (fps, source) for the reference on this control port: --fps, the launch record, or the default."""
    if requested is not None:
        if requested <= 0:
            raise CameraError("--fps must be positive")
        return requested, "--fps"
    recorded = client_pacing.launched_fps(port)
    if recorded:
        return recorded, "launch record"
    return LAUNCH_DEFAULT_FPS, "default"


def turn_yaw(ctl, delta, key_for_positive, fps=ARROW_RATE_FPS):
    """Hold an arrow key for the frames that turn the view by delta radians (positive = look rotation up)."""
    total = round(abs(delta) / (ARROW_RAD_PER_FRAME * ARROW_RATE_FPS / fps))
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


def read_motionlog_distance(path):
    """Horizontal eye-to-player distance in yalms from the last whole motion-log row, or None."""
    try:
        rows = Path(path).read_text().splitlines()
    except OSError:
        return None
    for line in reversed(rows[-5:]):
        f = line.split()
        if len(f) != 12:
            continue
        px, pz = float(f[2]), float(f[4])
        ex, ez = float(f[5]), float(f[7])
        return math.hypot(ex - px, ez - pz)
    return None


def pitch_of_view(view):
    """Camera look pitch from a row-vector view matrix in FFXI axes (y down); negative looks down."""
    forward = [float(view[i]) for i in (2, 6, 10)]
    if not abs(math.hypot(*forward) - 1.0) < 0.01:
        raise rb.ReadbackError(f"view matrix forward axis is not a unit vector: {forward}")
    return math.asin(max(-1.0, min(1.0, -forward[1])))


def read_reference_pitch(ctl, port):
    """The pitch the reference view holds now, or None with the reason on stderr."""
    try:
        pin = rb.lookup_pin(rb.read_stamp_commit(None, port), "30261102_0")
        reply = ctl.lua(rb.build_sun_code(pin))
        if isinstance(reply, str):
            reply = json.loads(reply)
        rb.check_sun_signature(pin, reply["sig"])
        pitch = pitch_of_view(reply["view"])
        if abs(pitch) > PITCH_LIMIT + 0.2:
            raise rb.ReadbackError(f"pitch {pitch:.3f} is outside the reference range")
        return pitch
    except (rb.ReadbackError, OSError, RuntimeError, KeyError, IndexError, ValueError, TypeError) as err:
        print(f"camera_view: cannot read the reference pitch ({err}); assuming the zone-in pitch {RESET_PITCH} "
              "(pass --start-pitch after an earlier turn)", file=sys.stderr)
        return None


def set_reference_distance(ctl, distance, motionlog, passes=4, sleep=time.sleep):
    """Turn the wheel until the motion-log standoff matches distance, learning yalms per notch.

    The first move uses WHEEL_GUESS_YALMS; each later move divides the measured change by the
    notches sent. Returns the pass log and the achieved distance.
    """
    gain, log = WHEEL_GUESS_YALMS, []
    cur = read_motionlog_distance(motionlog)
    if cur is None:
        raise CameraError(f"no camera rows in {motionlog}")
    for _ in range(passes):
        err = distance - cur
        if abs(err) <= DIST_TOL:
            break
        notches = max(-WHEEL_NOTCH_LIMIT, min(WHEEL_NOTCH_LIMIT, round(err / gain)))
        if notches == 0:
            break
        ctl.wheel(notches)
        ctl.wait(SETTLE_FRAMES)
        sleep(0.2)
        seen = read_motionlog_distance(motionlog)
        if seen is None:
            raise CameraError(f"no camera rows in {motionlog}")
        if abs(seen - cur) > 0.05:
            gain = (seen - cur) / notches
        log.append({"notches": notches, "before": cur, "after": seen, "yalms_per_notch": gain})
        cur = seen
    return {"passes": log, "target": distance, "achieved": cur, "within_tolerance": abs(distance - cur) <= DIST_TOL}


def set_reference(ctl, pitch, look_rot, start_rot=None, motionlog=None, key_for_positive="right",
                  passes=CLOSED_LOOP_PASSES, sleep=time.sleep, start_pitch=None, fps=ARROW_RATE_FPS):
    """Turn the reference camera to pitch and look rotation.

    Closed loop (with a motionlog): the drag sign differs between reference launches and the gain is
    nonlinear and drifts, so the first pitch pass is a small probe drag. Each pass then re-learns the
    signed gain from the readback and sends a damped, bounded step. The gain magnitude is the larger of
    the last two readings, which undershoots rather than overshoots. It aborts when GROWTH_LIMIT passes
    in a row move away from the target, and reports `converged` and `final_error`.

    Open loop starts from `start_pitch` (the pitch the view holds now), else from the zone-in reset
    pitch. A repeated or chained call must pass the previous report's `estimated_pitch`, or the
    drag is computed from the wrong start and the error compounds.
    """
    target_yaw = look_rot * TAU / 256
    cur_pitch, cur_yaw = RESET_PITCH if start_pitch is None else start_pitch, (start_rot * TAU / 256 if start_rot is not None else None)
    log = read_motionlog(motionlog) if motionlog else None
    if log:
        cur_pitch, cur_yaw = log
    if cur_yaw is None:
        raise CameraError("need --start-rot (the !pos rotation byte) or --motionlog")
    report = {"passes": []}
    pitch = max(-PITCH_LIMIT, min(PITCH_LIMIT, pitch))
    gain = None if motionlog else PITCH_RAD_PER_PX  # signed rad per px; None until probed
    seen_magnitude = None
    grown = 0
    for i in range(passes if motionlog else 1):
        dyaw, dpitch = wrap(target_yaw - cur_yaw), pitch - cur_pitch
        if motionlog and abs(dyaw) < YAW_TOL and abs(dpitch) < PITCH_TOL:
            break
        frames = turn_yaw(ctl, dyaw, key_for_positive, fps)
        sent_dy = 0.0
        probe = False
        if abs(dpitch) > (PITCH_TOL if motionlog else 0):
            if gain is None:
                probe = True
                sent_dy = math.copysign(PROBE_PX, dpitch)  # assume positive raises; the readback decides
            else:
                step = max(-STEP_MAX_RAD, min(STEP_MAX_RAD, dpitch * DAMP)) if motionlog else dpitch
                sent_dy = max(-DRAG_MAX_PX, min(DRAG_MAX_PX, step / gain))
            drag_dy(ctl, sent_dy)
        ctl.wait(SETTLE_FRAMES)
        entry = {"dyaw": dyaw, "dpitch": dpitch, "arrow_frames": frames, "key_for_positive": key_for_positive}
        entry["drag_px"] = sent_dy
        if probe:
            entry["probe_px"] = sent_dy
        if motionlog:
            sleep(0.2)
            seen = read_motionlog(motionlog)
            if not seen:
                raise CameraError(f"no camera rows in {motionlog}")
            moved = seen[0] - cur_pitch
            if abs(sent_dy) >= 3 and abs(moved) > 0.004:
                measured = moved / sent_dy  # signed, so a flipped drag direction is learned here
                if gain is not None and measured * gain < 0:
                    entry["flipped_sign"] = True
                gain = math.copysign(max(abs(measured), seen_magnitude or 0.0), measured)
                seen_magnitude = abs(measured)
                entry["pitch_gain"] = measured
            elif probe:
                gain = None  # the probe did not move the view; probe again, larger
                entry["probe_stalled"] = True
            if abs(sent_dy) >= 3 and abs(moved) > 0.004 and moved * dpitch < 0:
                entry["moved_away"] = True
            cur_pitch, cur_yaw = seen
            # An overshoot is not counted: the bounded step and the pass limit hold it.
            grown = grown + 1 if entry.get("moved_away") and not probe else 0
            if grown >= GROWTH_LIMIT:
                report["passes"].append(entry)
                raise CameraError(f"pitch loop diverged (final pitch error {pitch - cur_pitch:+.3f} rad, yaw error "
                                  f"{wrap(target_yaw - cur_yaw):+.3f} rad after {i + 1} passes); report {report}")
            err = abs(wrap(target_yaw - cur_yaw))
            if frames and err > abs(dyaw) + 0.2:
                key_for_positive = {"left": "right", "right": "left"}[key_for_positive]
                entry["flipped_key"] = True
            entry["achieved"] = {"pitch": cur_pitch, "look_rot_rad": cur_yaw}
            standoff = read_motionlog_distance(motionlog)
            if standoff is not None:
                entry["standoff"] = standoff
        report["passes"].append(entry)
    report["assumed_open_loop"] = not motionlog
    if not motionlog:
        report["start_pitch"] = RESET_PITCH if start_pitch is None else start_pitch
        report["estimated_pitch"] = pitch  # open loop: the view is assumed to land on the target
    report["target"] = {"pitch": pitch, "look_rot_rad": target_yaw}
    if motionlog:
        report["pitch_within_tolerance"] = abs(pitch - cur_pitch) <= PITCH_TOL
        report["final_error"] = {"pitch": pitch - cur_pitch, "yaw": wrap(target_yaw - cur_yaw)}
        report["converged"] = (report["pitch_within_tolerance"]
                               and abs(report["final_error"]["yaw"]) <= YAW_ACCEPT)
        if abs(cur_pitch) > PITCH_LIMIT + 0.02:
            raise CameraError(f"reference pitch {cur_pitch:.3f} is past the {PITCH_LIMIT} limit")
    return report


def correct_pitch(ctl, target, start, sent_px, read):
    """Drag the pitch onto target after an open-loop pass that sent sent_px from the pitch start.

    `read` returns the pitch the view holds, or None. Each drag uses the signed gain that the last one
    measured. Returns the readbacks, one more than the drags sent; the last is the achieved pitch.
    """
    gain, before = PITCH_RAD_PER_PX, start
    readbacks = [read()]
    while readbacks[-1] is not None and abs(target - readbacks[-1]) > PITCH_ACCEPT:
        now = readbacks[-1]
        if abs(sent_px) >= 3 and abs(now - before) > 0.004:
            gain = (now - before) / sent_px
        if len(readbacks) > PITCH_CORRECTIONS:
            break
        sent_px = max(-DRAG_MAX_PX, min(DRAG_MAX_PX, (target - now) / gain))
        before = now
        drag_dy(ctl, sent_px)
        ctl.wait(SETTLE_FRAMES)
        readbacks.append(read())
    return readbacks


def kuluu_angles(pitch, look_rot):
    """Kuluu chase pitch and yaw for a reference pitch and look rotation byte."""
    return -pitch, wrap(-look_rot * TAU / 256 - math.pi / 2)


def set_kuluu(port, pitch, look_rot, host="127.0.0.1", timeout=5.0, distance=None):
    """Send the Kuluu camera line. With pitch and look_rot both None only the distance is sent and checked.

    Distance-only avoids the free-eye collision step that rewrites an absolute pitch (kuluu-next-wceb).
    """
    distance_only = pitch is None and look_rot is None
    if distance_only and distance is None:
        raise CameraError("kuluu needs --pitch and --look-rot, or --distance alone")
    if (pitch is None) != (look_rot is None):
        raise CameraError("--pitch and --look-rot go together")
    kp, ky = (None, None) if distance_only else kuluu_angles(pitch, look_rot)
    sock = socket.create_connection((host, port), timeout=timeout)
    buf = b""

    def send(obj, reply=False):
        nonlocal buf
        sock.sendall((json.dumps(obj) + "\n").encode())
        while reply:
            while b"\n" in buf:
                line, buf = buf.split(b"\n", 1)
                if line.strip():
                    answer = json.loads(line)
                    reason = key_drive_reply.refusal(answer)
                    if reason:
                        raise CameraError(f"key-drive refused: {reason}")
                    if key_drive_reply.accepted(answer):
                        continue  # the ack of an earlier request, not the reading
                    return answer
            data = sock.recv(1 << 20)
            if not data:
                raise ConnectionError("key-drive closed")
            buf += data

    request = {} if distance_only else {"pitch": kp, "yaw": ky}
    want_distance = None
    if distance is not None:
        want_distance = max(DIST_MIN, min(DIST_MAX, distance))
        request["distance"] = distance
    send({"camera": request})
    time.sleep(0.5)
    cam = (send({"query": "world_input"}, reply=True) or {}).get("camera") or {}
    got = (cam.get("chase_pitch"), cam.get("chase_yaw"))
    if distance_only:
        out = {"requested": {}, "readback": {"pitch": got[0], "yaw": got[1]}}
    else:
        if got[0] is None or abs(got[0] - kp) > 0.02 or abs(wrap(got[1] - ky)) > 0.02:
            raise CameraError(f"Kuluu camera readback {got} differs from requested {(kp, ky)}; Kuluu clamps chase "
                              f"pitch to +/-{KULUU_PITCH_CLAMP:.3f}")
        out = {"requested": {"pitch": kp, "yaw": ky}, "readback": {"pitch": got[0], "yaw": got[1]}}
    if want_distance is not None:
        seen = cam.get("chase_distance")
        if seen is None or abs(seen - want_distance) > 0.02:
            raise CameraError(f"Kuluu chase_distance readback {seen} differs from requested {want_distance}")
        out["requested"]["distance"] = distance
        out["readback"]["distance"] = seen
        out["clamped"] = want_distance != distance
    out["kuluu_pitch_clamp"] = {"chase_pitch": [-KULUU_PITCH_CLAMP, KULUU_PITCH_CLAMP],
                                "eye_on_floor_below": KULUU_FLOOR_PITCH}
    return out


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("reference", "kuluu"):
        p = sub.add_parser(name)
        p.add_argument("--port", type=int, required=True)
        need = name == "reference"
        p.add_argument("--pitch", type=float, required=need, help="radians, 0 = horizon, negative looks down"
                       + ("" if need else " (omit with --look-rot for distance-only)"))
        p.add_argument("--look-rot", type=float, required=need, help="view direction as a !pos rotation byte")
        p.add_argument("--distance", type=float, help="horizontal eye standoff in yalms (Kuluu clamps to 3..6)")
    r = sub.choices["reference"]
    r.add_argument("--start-rot", type=float, help="view rotation byte now, right after !pos (default: motionlog)")
    r.add_argument("--start-pitch", type=float,
                   help="pitch the view holds now, for an open-loop call (default: read from the view matrix, "
                        "else the zone-in reset)")
    r.add_argument("--motionlog", help="FFXI_MOTIONLOG file of this reference, for closed-loop correction")
    r.add_argument("--yaw-key", choices=("left", "right"), default="right",
                   help="arrow key that raises the rotation byte (assumed; learned with --motionlog)")
    r.add_argument("--fps", type=float,
                   help="reference frame rate, which scales the arrow yaw per frame (default: the launch record "
                        f"of --port, else {LAUNCH_DEFAULT_FPS}, the launcher default)")
    d = sub.add_parser("drag")
    d.add_argument("--port", type=int, required=True)
    d.add_argument("--dy", type=float, required=True, help="pixels down the screen; positive raises the view")
    args = ap.parse_args(argv)
    try:
        if args.cmd == "kuluu":
            out = set_kuluu(args.port, args.pitch, args.look_rot, distance=args.distance)
        elif args.cmd == "drag":
            drag_dy(Reference(args.port), args.dy)
            out = {"dragged_px": args.dy}
        else:
            if args.distance is not None and not args.motionlog:
                raise CameraError("--distance on the reference needs --motionlog to read the standoff")
            fps, fps_source = reference_fps(args.port, args.fps)
            if fps_source == "default":
                print(f"camera_view: no launch record for port {args.port}; assuming {fps} FPS (pass --fps)",
                      file=sys.stderr)
            ctl = Reference(args.port)
            start_pitch, pitch_source = args.start_pitch, "--start-pitch"
            if start_pitch is None and not args.motionlog:
                start_pitch = read_reference_pitch(ctl, args.port)
                pitch_source = "zone-in reset" if start_pitch is None else "view matrix"
            out = set_reference(ctl, args.pitch, args.look_rot, args.start_rot, args.motionlog, args.yaw_key,
                                start_pitch=start_pitch, fps=fps)
            if not args.motionlog:
                out["start_pitch_source"] = pitch_source
                if pitch_source == "view matrix":
                    target = out["target"]["pitch"]
                    readbacks = correct_pitch(ctl, target, start_pitch, out["passes"][0]["drag_px"],
                                              lambda: read_reference_pitch(ctl, args.port))
                    out["pitch_readbacks"], out["readback_pitch"] = readbacks, readbacks[-1]
                    if readbacks[-1] is not None and abs(target - readbacks[-1]) > PITCH_ACCEPT:
                        print(json.dumps(out))
                        raise CameraError(f"pitch readback {readbacks[-1]:+.3f} is not within {PITCH_ACCEPT} of "
                                          f"{target:+.3f} after {len(readbacks) - 1} corrections")
            out["fps"] = {"value": fps, "source": fps_source}
            if args.distance is not None:
                # Live 2026-12-04 (kuluu-next-3dac): the wheel changes the projection focal length, not the
                # eye standoff (docs/camera-wheel-zoom-observations.json), so the loop never converges.
                # Read the standoff only, and fail when it differs from the request.
                seen = read_motionlog_distance(args.motionlog)
                out["distance"] = {"target": args.distance, "achieved": seen,
                                   "within_tolerance": seen is not None and abs(seen - args.distance) <= DIST_TOL}
                if not out["distance"]["within_tolerance"]:
                    print(json.dumps(out))
                    raise CameraError("reference eye standoff is fixed (wheel changes focal length); "
                                      "use --distance equal to the readback (4.0 at zone-in)")
            if args.motionlog and not out["converged"]:
                print(json.dumps(out))
                err = out["final_error"]
                raise CameraError(f"did not converge after {len(out['passes'])} passes: pitch error "
                                  f"{err['pitch']:+.3f} rad, yaw error {err['yaw']:+.3f} rad")
    except (CameraError, OSError, ConnectionError) as err:
        print(f"camera_view: {err}", file=sys.stderr)
        return 2
    print(json.dumps(out))
    return 0


if __name__ == "__main__":
    sys.exit(main())
