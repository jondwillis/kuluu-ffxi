#!/usr/bin/env python3
"""Walk one client along waypoints with a closed loop, and write a trace JSON.

It attaches to a client you already launched. It never launches, stops, or leases anything.

  waypoint_walk.py reference --port P [--motionlog F] --wp -74,77 --wp -89,100 --wp -88,112 --trace T.json
  waypoint_walk.py kuluu --key-drive K --wp -74,77 --wp -89,100 --wp -88,112 --trace T.json
  waypoint_walk.py replay T.json kuluu --key-drive K [--follow-path 3] --trace T2.json

Each tick reads the position and the walk heading, then either turns or walks:
  - Turn when the heading error is outside the deadband. The deadband widens near the target,
    so a small final error does not start a turn that the coarse reference arrow cannot make.
  - Otherwise walk forward for a step sized from the distance (slow-down near the target).
  - A waypoint is reached inside its radius. Intermediate waypoints use the wider pass radius.
  - Stop with `stuck` when the walk steps stop closing the distance, for example at a collision.
  - Stop with `timeout` after --timeout seconds, and with `steer_failed` when turns do not steer.

Walk heading means the direction a forward key moves the character, in the state x/y plane
(math angle: 0 is +x, positive turns toward +y). Forward walking follows the camera, so the
character's state heading is not used: it changes only while walking, which made the earlier
scratch steering oscillate. Sources, by side:
  reference + --motionlog   the camera eye-to-look direction from FFXI_MOTIONLOG (absolute)
  reference                 the direction of the last clean walk step, plus the commanded turns
  kuluu                     key-drive camera.chase_yaw + pi/2 (absolute)
A constant offset between an absolute source and the walked direction is learned from clean steps.
Without an absolute source, the first tick walks a short probe step to measure the heading,
and the sign of the turn keys is learned from the next walk.

Reference turns use the arrow keys through the control `key` and `wait` commands (frame counted,
like scripts/camera_view.py). Kuluu turns set the chase yaw through key-drive. Both sides walk with
--walk-key held (default numpad8). Every exit path releases held keys.

The trace has the route, the parameters, one entry per tick (position, heading reading, estimate,
action, key, hold), and a result. `replay` runs the same route on another side; --follow-path
instead follows the positions the trace visited, spaced by that many yalms.

Exit codes: 0 arrived, 1 drive error, 2 usage, 3 timeout, 7 stuck or steer_failed.
"""
import argparse
import json
import math
import os
import signal
import sys
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import camera_view  # noqa: E402
import pair_drive  # noqa: E402

TAU = 2 * math.pi
EXIT_OK, EXIT_ERROR, EXIT_USAGE, EXIT_TIMEOUT, EXIT_STUCK = 0, 1, 2, 3, 7
TRACE_VERSION = 1

# Reference arrow turn, measured live for camera_view.py (kuluu-next-xjqd): 0.0558 rad per held
# frame, about 4 more frames after key-up, and about 0.11 rad for a bare tap.
ARROW_RAD_PER_FRAME = camera_view.ARROW_RAD_PER_FRAME
KEY_LATENCY_FRAMES = camera_view.KEY_LATENCY_FRAMES
TAP_RAD = 0.11
# Frames to wait after a turn or a walk, so the trailing motion ends before the next read.
TURN_SETTLE_FRAMES = 6
WALK_SETTLE_FRAMES = 3
# The motion log adds one row a frame; the tail holds the newest whole row.
MOTIONLOG_TAIL_BYTES = 4096


class WalkError(Exception):
    pass


def wrap(a):
    return (a + math.pi) % TAU - math.pi


@dataclass
class Params:
    radius: float = 1.0          # final waypoint arrival radius, yalms
    pass_radius: float = 2.0     # intermediate waypoint radius, yalms
    deadband: float = 0.15       # heading error (rad) that is walked without a turn
    lateral_frac: float = 0.7    # near the target, an error that misses by under this * radius is walked
    speed: float = 5.0           # initial walk speed guess, yalms per second of hold; learned
    min_step_s: float = 0.12
    max_step_s: float = 1.2
    probe_s: float = 0.5         # first step when no heading source exists yet
    timeout_s: float = 120.0
    max_ticks: int = 400
    stuck_window: int = 3        # walk steps the stuck check looks back over
    stuck_progress: float = 0.5  # the window must close at least this many yalms
    max_turns: int = 6           # consecutive turns without a walk before steer_failed
    min_observe: float = 0.4     # a walk step shorter than this does not update the heading

    def check(self):
        if self.radius <= 0 or self.pass_radius < self.radius:
            raise WalkError("radius must be positive and pass_radius at least radius")
        if not 0 < self.min_step_s <= self.max_step_s:
            raise WalkError("need 0 < min_step_s <= max_step_s")
        if self.min_step_s * self.speed > 2 * self.radius:
            raise WalkError("the shortest step overshoots the arrival radius; lower min_step_s or raise radius")
        return self


@dataclass
class Pose:
    x: float
    y: float
    z: float = None
    cam: float = None       # absolute walk-heading reading, or None
    heading: float = None   # state heading, recorded only

    def xyz(self):
        return [round(self.x, 3), round(self.y, 3), None if self.z is None else round(self.z, 3)]


@dataclass
class HeadingTracker:
    """Keeps the walk-heading estimate.

    With an absolute source the estimate is the reading plus a learned offset. Without one it is
    the last clean walk direction, moved by each commanded turn. A clean walk also checks the turn
    keys: a turn that moved the walk the other way flips them; a turn that did not move it counts
    toward steer_failed.
    """
    estimate: float = None
    offset: float = 0.0
    offset_known: bool = False
    pending_from: float = None
    pending_turn: float = 0.0
    ineffective: int = 0
    events: list = field(default_factory=list)

    def observe_pose(self, pose):
        if pose.cam is not None:
            self.estimate = wrap(pose.cam + self.offset)

    def after_turn(self, achieved, absolute):
        if self.pending_from is None:
            self.pending_from = self.estimate
        self.pending_turn += achieved
        if not absolute and self.estimate is not None:
            self.estimate = wrap(self.estimate + achieved)

    def after_walk(self, before, after, cam, min_move):
        """Update from one walk step. Returns 'flip', 'ineffective' or None."""
        dx, dy = after.x - before.x, after.y - before.y
        if math.hypot(dx, dy) < min_move:
            return None
        seen = math.atan2(dy, dx)
        verdict = None
        after_turn = self.pending_from is not None
        # The character turns toward the camera over a step, so the first walk after a turn
        # drifts from the camera heading. With a camera reading the turn check ran at the turn.
        if cam is None and after_turn and abs(self.pending_turn) > 0.3:
            plus = abs(wrap(seen - (self.pending_from + self.pending_turn)))
            minus = abs(wrap(seen - (self.pending_from - self.pending_turn)))
            moved = abs(wrap(seen - self.pending_from))
            if abs(self.pending_turn) > 0.5 and moved < 0.3 * abs(self.pending_turn):
                self.ineffective += 1
                verdict = "ineffective"
            elif minus + 0.2 < plus:
                verdict = "flip"
                self.ineffective = 0
            else:
                self.ineffective = 0
        if verdict:
            self.events.append({"event": verdict, "seen": round(seen, 3), "from": round(self.pending_from, 3),
                                "turn": round(self.pending_turn, 3)})
        self.pending_from, self.pending_turn = None, 0.0
        if cam is not None:
            if after_turn:
                self.estimate = wrap(cam + self.offset)
                return verdict
            measured = wrap(seen - cam)
            if not self.offset_known:
                self.offset, self.offset_known = measured, True
            elif abs(wrap(measured - self.offset)) < 0.6:
                self.offset = wrap(self.offset + 0.3 * wrap(measured - self.offset))
            self.estimate = wrap(cam + self.offset)
        else:
            self.estimate = seen
        return verdict


def plan(x, y, estimate, target, radius, params, speed):
    """Return ('turn', delta_rad) or ('walk', seconds) for one tick."""
    dx, dy = target[0] - x, target[1] - y
    d = math.hypot(dx, dy)
    err = wrap(math.atan2(dy, dx) - estimate)
    band = max(params.deadband, math.asin(min(1.0, params.lateral_frac * radius / max(d, 1e-6))))
    if abs(err) > band:
        return "turn", err
    along = d * math.cos(err)
    return "walk", min(params.max_step_s, max(params.min_step_s, along / speed))


class StuckCheck:
    def __init__(self, params):
        self.params, self.window = params, []

    def reset(self):
        self.window = []

    def add(self, dist_before, dist_after):
        self.window = (self.window + [dist_before - dist_after])[-self.params.stuck_window:]

    def stuck(self):
        return len(self.window) >= self.params.stuck_window and sum(self.window) < self.params.stuck_progress


def walk_route(walker, waypoints, params, emit=None):
    """Run the closed loop on one walker. Returns the trace dict; keys are released on every exit."""
    params.check()
    if not waypoints:
        raise WalkError("no waypoints")
    tracker, stuck = HeadingTracker(), StuckCheck(params)
    speed = params.speed
    steps, reached = [], []
    t0 = walker.now()
    status, detail = None, ""
    wp, turns, probes_failed = 0, 0, 0
    pose = None
    try:
        pose = walker.read()
        tracker.observe_pose(pose)
        while status is None:
            elapsed = walker.now() - t0
            if wp >= len(waypoints):
                status = "arrived"
                break
            if elapsed > params.timeout_s or len(steps) >= params.max_ticks:
                status, detail = "timeout", f"waypoint {wp} not reached after {elapsed:.1f}s and {len(steps)} ticks"
                break
            target = waypoints[wp]
            radius = params.radius if wp == len(waypoints) - 1 else params.pass_radius
            dist = math.hypot(target[0] - pose.x, target[1] - pose.y)
            if dist <= radius:
                reached.append({"waypoint": wp, "t": round(elapsed, 3), "pos": pose.xyz(), "dist": round(dist, 3)})
                wp += 1
                stuck.reset()
                continue
            entry = {"tick": len(steps), "t": round(elapsed, 3), "wp": wp, "pos": pose.xyz(), "dist": round(dist, 3),
                     "cam": None if pose.cam is None else round(pose.cam, 4),
                     "heading": None if pose.heading is None else round(pose.heading, 4),
                     "est": None if tracker.estimate is None else round(tracker.estimate, 4)}
            if tracker.estimate is None:
                kind, value = "probe", params.probe_s
            else:
                kind, value = plan(pose.x, pose.y, tracker.estimate, target, radius, params, speed)
                entry["err"] = round(wrap(math.atan2(target[1] - pose.y, target[0] - pose.x) - tracker.estimate), 4)
            entry["action"] = kind
            if kind == "turn":
                turns += 1
                if turns > params.max_turns:
                    status, detail = "steer_failed", f"{params.max_turns} turns without a walk step"
                    steps.append(entry)
                    break
                achieved, info = walker.turn(value)
                entry.update(info, turn=round(achieved, 4))
                tracker.after_turn(achieved, walker.absolute)
                after = walker.read()
                if walker.absolute and after.cam is not None and pose.cam is not None and abs(achieved) > 0.3:
                    if wrap(after.cam - pose.cam) * achieved < 0:
                        walker.flip_turn()
                        tracker.events.append({"event": "flip", "source": "absolute"})
                        entry["flipped"] = True
                pose = after
                tracker.observe_pose(pose)
            else:
                turns = 0
                info = walker.walk(value)
                entry.update(info, hold_s=round(value, 3))
                after = walker.read()
                moved = math.hypot(after.x - pose.x, after.y - pose.y)
                entry["moved"] = round(moved, 3)
                if moved >= 0.4 * speed * value and value >= 0.3:
                    speed = min(15.0, max(1.0, 0.7 * speed + 0.3 * moved / value))
                verdict = tracker.after_walk(pose, after, after.cam, params.min_observe)
                if kind == "probe" and moved < params.min_observe:
                    probes_failed += 1
                    if probes_failed >= 3:
                        status, detail = "stuck", "probe steps did not move; no heading to steer from"
                if verdict == "flip":
                    walker.flip_turn()
                    entry["flipped"] = True
                elif verdict == "ineffective" and tracker.ineffective >= 2:
                    status, detail = "steer_failed", "turns did not change the walk direction; check --turn-keys"
                if kind == "walk":
                    stuck.add(dist, math.hypot(target[0] - after.x, target[1] - after.y))
                    if status is None and stuck.stuck():
                        status, detail = "stuck", (f"last {params.stuck_window} steps closed under "
                                                   f"{params.stuck_progress} yd toward waypoint {wp}")
                pose = after
                tracker.observe_pose(pose)
            steps.append(entry)
            if emit:
                emit(entry)
    except (WalkError, OSError, ConnectionError, camera_view.CameraError, pair_drive.DriveError) as err:
        status, detail = "error", str(err)
    finally:
        walker.release()
    result = {"status": status, "detail": detail, "reached": reached, "waypoints_reached": len(reached),
              "final_pos": pose.xyz() if pose else None, "elapsed_s": round(walker.now() - t0, 3),
              "ticks": len(steps), "learned_speed": round(speed, 3), "heading_offset": round(tracker.offset, 4),
              "heading_events": tracker.events}
    if pose is not None and waypoints:
        last = waypoints[-1]
        result["final_dist"] = round(math.hypot(last[0] - pose.x, last[1] - pose.y), 3)
    return {"tool": "waypoint_walk", "version": TRACE_VERSION, "side": walker.side,
            "walker": walker.describe(), "heading_source": walker.heading_source,
            "route": {"waypoints": [list(map(float, w)) for w in waypoints]}, "params": asdict(params),
            "started_unix": round(time.time(), 3), "steps": steps, "result": result}


def exit_code(trace):
    return {"arrived": EXIT_OK, "timeout": EXIT_TIMEOUT, "stuck": EXIT_STUCK,
            "steer_failed": EXIT_STUCK}.get(trace["result"]["status"], EXIT_ERROR)


# --- walkers -----------------------------------------------------------------------------------

def motionlog_yaw(path):
    """Walk heading from the newest whole FFXI_MOTIONLOG row, or None.

    Row: ns dt px py pz ex ey ez lx ly lz n. The game's y is vertical, and state x/y are the
    game's x/z (the player row and the control `state` position agree on this), so the camera's
    forward direction in the state plane is atan2(lz - ez, lx - ex).
    """
    try:
        with open(path, "rb") as f:
            f.seek(0, os.SEEK_END)
            size = f.tell()
            f.seek(max(0, size - MOTIONLOG_TAIL_BYTES))
            rows = f.read().decode("ascii", "replace").splitlines()
    except OSError:
        return None
    for line in reversed(rows):
        parts = line.split()
        if len(parts) != 12:
            continue
        try:
            ex, _, ez, lx, _, lz = map(float, parts[5:11])
        except ValueError:
            continue
        if math.hypot(lx - ex, lz - ez) < 1e-6:
            continue
        return math.atan2(lz - ez, lx - ex)
    return None


class ReferenceWalker:
    """The reference through its control port. `ctl.call(cmd, **args)` is one request on a kept connection.

    Turns hold an arrow key for a counted number of frames. The positive key raises the walk
    heading (turns toward +y); Arrow Left by default, from camera_view's live finding that Arrow
    Right raises the rotation byte. The loop flips it if a walk shows otherwise.
    """
    side = "reference"

    def __init__(self, ctl, motionlog=None, walk_key="numpad8", turn_keys=("left", "right"), clock=time.monotonic,
                 fps=camera_view.ARROW_RATE_FPS):
        self.ctl, self.motionlog, self.walk_key = ctl, motionlog, walk_key
        # The arrow turn rate is per second, so a frame turns less at a higher frame rate.
        self.rad_per_frame = ARROW_RAD_PER_FRAME * camera_view.ARROW_RATE_FPS / fps
        self.positive, self.negative = turn_keys
        self.clock = clock
        self.absolute = bool(motionlog)
        self.heading_source = "motionlog" if motionlog else "displacement"

    def now(self):
        return self.clock()

    def describe(self):
        return {"walk_key": self.walk_key, "positive_turn_key": self.positive, "negative_turn_key": self.negative,
                "motionlog": self.motionlog, "rad_per_frame": round(self.rad_per_frame, 4)}

    def read(self):
        state = self.ctl.call("state") or {}
        pos = (state.get("player") or {}).get("position")
        if not pos:
            raise WalkError("reference state has no player position")
        cam = motionlog_yaw(self.motionlog) if self.motionlog else None
        if self.motionlog and cam is None:
            raise WalkError(f"no camera rows in {self.motionlog}; launch the reference with FFXI_MOTIONLOG")
        return Pose(float(pos["x"]), float(pos["y"]), pos.get("z"), cam, pos.get("heading"))

    def turn(self, delta):
        frames = max(0, round(abs(delta) / self.rad_per_frame - KEY_LATENCY_FRAMES))
        key = self.positive if delta > 0 else self.negative
        self.ctl.call("key", key=key, down=True)
        try:
            if frames:
                self.ctl.call("wait", frames=frames)
        finally:
            self.ctl.call("key", key=key, down=False)
        self.ctl.call("wait", frames=TURN_SETTLE_FRAMES)
        achieved = (frames + KEY_LATENCY_FRAMES) * self.rad_per_frame if frames else TAP_RAD
        return math.copysign(achieved, delta), {"key": key, "frames": frames}

    def walk(self, seconds):
        self.ctl.call("keys", keys=[self.walk_key], hold_ms=int(round(seconds * 1000)), gap_ms=0)
        self.ctl.call("wait", frames=WALK_SETTLE_FRAMES)
        return {"key": self.walk_key}

    def flip_turn(self):
        self.positive, self.negative = self.negative, self.positive

    def release(self):
        try:
            self.ctl.call("release_keys")
        except (OSError, ConnectionError, camera_view.CameraError, WalkError):
            pass
        sock = getattr(self.ctl, "sock", None)
        if sock is not None:
            sock.close()


class KuluuWalker:
    """Kuluu through key-drive. Walk heading is chase_yaw + pi/2; turns set the yaw directly."""
    side = "kuluu"
    absolute = True
    heading_source = "chase_yaw"

    def __init__(self, drive, walk_key="numpad8", settle=0.5, clock=time.monotonic, sleep=time.sleep):
        self.k, self.walk_key, self.settle = drive, walk_key, settle
        self.clock, self.sleep = clock, sleep
        self.yaw = None

    def now(self):
        return self.clock()

    def describe(self):
        return {"walk_key": self.walk_key, "key_drive": self.k.key_port, "turn_settle_s": self.settle}

    def read(self):
        try:
            reply = self.k.query("world_input")
        except pair_drive.DriveError as err:
            raise WalkError(str(err))
        pose = reply.get("published_self_pose")
        pos = pose.get("pos", pose) if isinstance(pose, dict) else None
        if not pos or "x" not in pos:
            raise WalkError("Kuluu world_input has no published_self_pose")
        self.yaw = (reply.get("camera") or {}).get("chase_yaw")
        cam = None if self.yaw is None else wrap(self.yaw + math.pi / 2)
        return Pose(float(pos["x"]), float(pos["y"]), pos.get("z"), cam, None)

    def turn(self, delta):
        if self.yaw is None:
            raise WalkError("Kuluu world_input has no camera.chase_yaw")
        new = wrap(self.yaw + delta)
        self._drive([{"camera": {"yaw": new}}])
        self.sleep(self.settle)
        return delta, {"yaw": round(new, 4)}

    def walk(self, seconds):
        self._drive([{"key": self.walk_key, "down": True}, seconds, {"key": self.walk_key, "up": True}])
        self.sleep(0.1)
        return {"key": self.walk_key}

    def _drive(self, msgs):
        try:
            self.k.drive(msgs, sleep=self.sleep)
        except pair_drive.DriveError as err:
            raise WalkError(str(err))

    def flip_turn(self):
        pass

    def release(self):
        try:
            self.k.reset()
        except pair_drive.DriveError:
            pass


# --- traces ------------------------------------------------------------------------------------

def parse_waypoint(text):
    try:
        x, y = (float(v) for v in str(text).split(","))
    except ValueError:
        raise WalkError(f"waypoint {text!r} must be X,Y")
    return [x, y]


def follow_path(trace, spacing):
    """Waypoints from the positions a trace visited, about `spacing` yalms apart, ending at its final pose."""
    if spacing <= 0:
        raise WalkError("--follow-path spacing must be positive")
    final = trace["result"].get("final_pos")
    visited = [s["pos"][:2] for s in trace.get("steps", [])] + ([final[:2]] if final else [])
    if not visited:
        raise WalkError("the trace has no positions to follow")
    out = []
    for p in visited:
        if not out or math.hypot(p[0] - out[-1][0], p[1] - out[-1][1]) >= spacing:
            out.append([float(p[0]), float(p[1])])
    end = [float(visited[-1][0]), float(visited[-1][1])]
    if out[-1] != end:
        out.append(end)
    # The first point is the trace's start pose, where the replay walker already stands.
    return out[1:] if len(out) > 1 else out


def write_trace(trace, path):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(trace, indent=1) + "\n")


def run_side(side, args_like, waypoints, params, emit=None):
    """Build the walker for one side from connection values and walk. Used by the CLI and pair_drive."""
    if side in ("ref", "reference"):
        port = args_like.get("port")
        if not port:
            raise WalkError("the reference walk needs its control port")
        ctl = camera_view.Reference(int(port), timeout=args_like.get("timeout", 30.0))
        fps, _source = camera_view.reference_fps(int(port), args_like.get("fps"))
        walker = ReferenceWalker(ctl, args_like.get("motionlog"), args_like.get("walk_key", "numpad8"),
                                 tuple(args_like.get("turn_keys", ("left", "right"))), fps=fps)
    elif side == "kuluu":
        port = args_like.get("key_drive")
        if not port:
            raise WalkError("the Kuluu walk needs its key-drive port")
        walker = KuluuWalker(pair_drive.Kuluu(None, int(port)), args_like.get("walk_key", "numpad8"),
                             args_like.get("settle", 0.5))
    else:
        raise WalkError(f"unknown side {side!r}")
    return walk_route(walker, waypoints, params, emit)


def _terminate(signum, _frame):
    raise SystemExit(128 + signum)


def build_parser():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)

    def common(sp, route=True):
        if route:
            sp.add_argument("--wp", action="append", required=True, help="X,Y in state coordinates; repeat in order")
        sp.add_argument("--trace", help="write the trace JSON here")
        sp.add_argument("--walk-key", default="numpad8")
        sp.add_argument("--quiet", action="store_true", help="print only the result line")
        for name, default in asdict(Params()).items():
            sp.add_argument("--" + name.replace("_", "-"), type=type(default), default=None)

    def side_args(sp):
        sp.add_argument("--port", type=int, help="reference control port")
        sp.add_argument("--motionlog", help="the reference's FFXI_MOTIONLOG file: absolute camera heading")
        sp.add_argument("--turn-keys", default="left,right", help="reference keys that raise and lower the heading")
        sp.add_argument("--fps", type=float, help="reference frame rate; default is the launch record")
        sp.add_argument("--key-drive", type=int, help="Kuluu key-drive port")
        sp.add_argument("--settle", type=float, default=0.5, help="Kuluu wait after a yaw set, seconds")

    for name in ("reference", "kuluu"):
        sp = sub.add_parser(name)
        common(sp)
        side_args(sp)
    rp = sub.add_parser("replay", help="walk a trace's route on a side")
    rp.add_argument("source", help="trace JSON from an earlier walk")
    rp.add_argument("side", choices=("reference", "kuluu"))
    rp.add_argument("--follow-path", type=float, help="follow the visited positions at this spacing, yalms")
    common(rp, route=False)
    side_args(rp)
    return p


def main(argv=None):
    try:
        args = build_parser().parse_args(argv)
    except SystemExit as exc:
        return EXIT_USAGE if exc.code else EXIT_OK
    signal.signal(signal.SIGTERM, _terminate)
    try:
        values = {k: v for k, v in asdict(Params()).items()}
        side = args.cmd
        if args.cmd == "replay":
            source = json.loads(Path(args.source).read_text())
            values.update(source.get("params") or {})
            side = args.side
            waypoints = (follow_path(source, args.follow_path) if args.follow_path
                         else source["route"]["waypoints"])
        else:
            waypoints = [parse_waypoint(w) for w in args.wp]
        for name in values:
            given = getattr(args, name, None)
            if given is not None:
                values[name] = given
        params = Params(**values)
        conn = {"port": args.port or os.environ.get("XI_CONTROL_PORT"), "motionlog": args.motionlog,
                "walk_key": args.walk_key, "turn_keys": args.turn_keys.split(","),
                "key_drive": args.key_drive or os.environ.get("FFXI_KEY_DRIVE"), "settle": args.settle,
                "fps": args.fps}
        emit = None if args.quiet else (lambda e: print(json.dumps(e), flush=True))
        trace = run_side(side, conn, waypoints, params, emit)
        if args.cmd == "replay":
            trace["replay_of"] = {"path": str(args.source), "side": source.get("side"),
                                  "follow_path": args.follow_path}
    except (WalkError, OSError, ConnectionError, camera_view.CameraError, KeyError, ValueError) as err:
        print(f"waypoint_walk: {err}", file=sys.stderr)
        return EXIT_ERROR
    if args.trace:
        write_trace(trace, args.trace)
    print(json.dumps({"result": trace["result"], "trace": args.trace}))
    return exit_code(trace)


if __name__ == "__main__":
    sys.exit(main())
