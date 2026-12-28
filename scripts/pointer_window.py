#!/usr/bin/env python3
"""Post real OS pointer events to an owned window, only while it is topmost.

macOS only. Needs Accessibility trust for the calling terminal and pyobjc (Quartz, AppKit).
Content coordinates are relative to the window rect minus --inset-top (title bar height).
Subcommands: check, move, edge, drag, capture.
drag holds the right button from --from to --to and prints where the OS pointer is before, during and after.
check without --point and capture test a grid over the whole content area, not only the centre.
Every subcommand that raises the window runs under the host focus lease (focus_cue.py). Exit 0 ok, 2 refused (not topmost or occluded), 1 error.
"""
import argparse
import json
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from focus_cue import hold  # noqa: E402

REFUSED = 2


def rect_contains(rect, x, y):
    return rect[0] <= x < rect[0] + rect[2] and rect[1] <= y < rect[1] + rect[3]


def content_rect(bounds, inset_top=0):
    x, y, w, h = bounds
    inset = min(max(inset_top, 0), h)
    return (x, y + inset, w, h - inset)


def content_to_screen(bounds, point, inset_top=0):
    cx, cy, _, _ = content_rect(bounds, inset_top)
    return (cx + point[0], cy + point[1])


def edge_point(bounds, edge, inset_top=0):
    """Screen point on the outermost content pixel of the edge, centred on the other axis."""
    x, y, w, h = content_rect(bounds, inset_top)
    return {
        "left": (x, y + h / 2),
        "right": (x + w - 1, y + h / 2),
        "top": (x + w / 2, y),
        "bottom": (x + w / 2, y + h - 1),
    }[edge]


def coverage_points(bounds, inset_top=0, cols=5, rows=4):
    """Grid of screen points spread over the whole content area, edges inset by 2 px.

    A covering window rarely hides the centre only; the capture needs every part of the window visible.
    """
    x, y, w, h = content_rect(bounds, inset_top)
    xs = [x + 2 + (w - 5) * i / (cols - 1) for i in range(cols)]
    ys = [y + 2 + (h - 5) * j / (rows - 1) for j in range(rows)]
    return [(px, py) for py in ys for px in xs]


def occluders(stack, target_id, point):
    """stack lists windows front to back. Returns windows in front of the target that cover point."""
    found = []
    for w in stack:
        if w["id"] == target_id:
            return found
        if w.get("alpha", 1.0) > 0.05 and rect_contains(w["bounds"], *point):
            found.append(w)
    return found + [{"id": target_id, "missing": True}]


def interpolate(a, b, steps):
    steps = max(1, steps)
    return [(a[0] + (b[0] - a[0]) * i / steps, a[1] + (b[1] - a[1]) * i / steps) for i in range(1, steps + 1)]


def quartz():
    try:
        import Quartz
        return Quartz
    except ImportError:
        sys.exit("pointer_window: pyobjc Quartz is required (pip install pyobjc-framework-Quartz)")


def click_through_overlay(owner, layer, bounds, display):
    """macOS 15 keeps a transparent Dock window over the whole display; events pass through it."""
    return owner == "Dock" and layer > 0 and tuple(bounds) == tuple(display)


def window_stack():
    Q = quartz()
    d = Q.CGDisplayBounds(Q.CGMainDisplayID())
    display = (d.origin.x, d.origin.y, d.size.width, d.size.height)
    opts = Q.kCGWindowListOptionOnScreenOnly | Q.kCGWindowListExcludeDesktopElements
    out = []
    for w in Q.CGWindowListCopyWindowInfo(opts, Q.kCGNullWindowID) or []:
        b = w["kCGWindowBounds"]
        if w.get("kCGWindowOwnerName") == "Window Server" and w.get("kCGWindowName") == "Cursor":
            continue
        if click_through_overlay(w.get("kCGWindowOwnerName"), int(w.get("kCGWindowLayer", 0)),
                                 (b["X"], b["Y"], b["Width"], b["Height"]), display):
            continue
        out.append({
            "id": int(w["kCGWindowNumber"]), "pid": int(w["kCGWindowOwnerPID"]),
            "owner": w.get("kCGWindowOwnerName", ""), "layer": int(w.get("kCGWindowLayer", 0)),
            "alpha": float(w.get("kCGWindowAlpha", 1.0)),
            "bounds": (b["X"], b["Y"], b["Width"], b["Height"]),
        })
    return out


def target_window(stack, pid):
    mine = [w for w in stack if w["pid"] == pid and w["layer"] == 0 and w["bounds"][2] > 50 and w["bounds"][3] > 50]
    if not mine:
        sys.exit(f"pointer_window: no on-screen window for pid {pid}")
    # The client's main window is its largest; a small auxiliary window must not stand in for it.
    return max(mine, key=lambda w: w["bounds"][2] * w["bounds"][3])


def raise_pid(pid):
    app = None
    try:
        from AppKit import NSApplicationActivateIgnoringOtherApps, NSRunningApplication
    except ImportError:
        # A host without pyobjc AppKit raises the window through System Events alone.
        NSRunningApplication = None
    if NSRunningApplication is not None:
        for _ in range(10):
            app = NSRunningApplication.runningApplicationWithProcessIdentifier_(pid)
            if app is not None:
                break
            time.sleep(0.2)
        if app is not None:
            app.activateWithOptions_(NSApplicationActivateIgnoringOtherApps)
    # activateWithOptions_ is ignored for some owners (a Kuluu window stayed behind another client on
    # macOS 27), so also ask System Events; the occluder check still decides whether events post.
    script = f'tell application "System Events" to set frontmost of (first process whose unix id is {pid}) to true'
    if subprocess.call(["osascript", "-e", script], stderr=subprocess.DEVNULL) and app is None:
        sys.exit(f"pointer_window: cannot raise pid {pid}")
    time.sleep(0.4)


def locate(args, points_fn, raise_first=True):
    """Raise, then return (window, screen points, occluders per point)."""
    if raise_first:
        raise_pid(args.pid)
    stack = window_stack()
    win = target_window(stack, args.pid)
    points = points_fn(win["bounds"])
    blockers = {}
    for p in points:
        found = occluders(stack, win["id"], p)
        if found:
            blockers[p] = found
    return win, points, blockers


def report(win, points, blockers, extra=None):
    data = {
        "window_id": win["id"], "pid": win["pid"], "bounds": win["bounds"],
        "points": points, "topmost": not blockers,
        "occluders": sorted({(w["owner"], w["id"]) for ws in blockers.values() for w in ws if "owner" in w}),
    }
    data.update(extra or {})
    print(json.dumps(data))


def post_move(point):
    Q = quartz()
    ev = Q.CGEventCreateMouseEvent(None, Q.kCGEventMouseMoved, point, Q.kCGMouseButtonLeft)
    Q.CGEventPost(Q.kCGHIDEventTap, ev)


def post_right(kind, point, delta=(0, 0)):
    Q = quartz()
    ev = Q.CGEventCreateMouseEvent(None, kind, point, Q.kCGMouseButtonRight)
    Q.CGEventSetIntegerValueField(ev, Q.kCGMouseEventDeltaX, int(delta[0]))
    Q.CGEventSetIntegerValueField(ev, Q.kCGMouseEventDeltaY, int(delta[1]))
    Q.CGEventPost(Q.kCGHIDEventTap, ev)


def drag_events(start, dest, steps, locked):
    """(event location, delta) for each drag step.

    While an app dissociates the pointer (CGAssociateMouseAndMouseCursorPosition false), hardware
    events keep one location and carry the motion in the delta fields. locked posts that shape.
    """
    out, at = [], start
    for p in interpolate(start, dest, steps):
        out.append((start if locked else p, (round(p[0] - at[0]), round(p[1] - at[1]))))
        at = p
    return out


def right_drag(start, dest, steps, settle, locked=False, while_held=None):
    """Drag with the right button held. The button always goes up, also on an error.

    while_held is called once at the drag end, before the release.
    """
    Q = quartz()
    post_move(start)
    time.sleep(0.2)
    out = {"before": cursor_location(), "during": []}
    post_right(Q.kCGEventRightMouseDown, start)
    try:
        time.sleep(settle)
        for location, delta in drag_events(start, dest, steps, locked):
            post_right(Q.kCGEventRightMouseDragged, location, delta)
            time.sleep(0.03)
            out["during"].append(cursor_location())
        time.sleep(settle)
        out["held"] = cursor_location()
        if while_held:
            while_held()
    finally:
        # The release carries the pointer's own position, so it does not move the pointer.
        post_right(Q.kCGEventRightMouseUp, cursor_location())
    time.sleep(settle)
    out["released"] = cursor_location()
    return out


def crop_args(bounds, out):
    """sips arguments that cut bounds (points, main display) out of a full-display picture at out."""
    x, y, w, h = (int(v) for v in bounds)
    return ["sips", "--cropOffset", str(y), str(x), "-c", str(h), str(w), out]


def capture_with_cursor(bounds, out):
    """screencapture -C omits the OS pointer with -R (macOS 15), so capture the display and crop."""
    rc = subprocess.call(["screencapture", "-x", "-C", out])
    return rc or subprocess.call(crop_args(bounds, out), stdout=subprocess.DEVNULL)


def cursor_location():
    Q = quartz()
    loc = Q.CGEventGetLocation(Q.CGEventCreate(None))
    return (loc.x, loc.y)


def require_trusted():
    try:
        from ApplicationServices import AXIsProcessTrusted
        if not AXIsProcessTrusted():
            sys.exit("pointer_window: Accessibility permission is missing for this terminal")
    except ImportError:
        pass


def parse_xy(text):
    x, y = text.split(",")
    return (float(x), float(y))


def path_points(win_bounds, args):
    start = cursor_location()
    dest = content_to_screen(win_bounds, parse_xy(args.to), args.inset_top)
    return interpolate(start, dest, args.steps) if rect_contains(win_bounds, *start) else [dest]


def run(args):
    if args.cmd == "check":
        def pts(b):
            if args.point:
                return [content_to_screen(b, parse_xy(args.point), args.inset_top)]
            return coverage_points(b, args.inset_top)
        win, points, blockers = locate(args, pts, raise_first=not args.no_raise)
        report(win, points, blockers)
        return REFUSED if blockers else 0
    if args.cmd in ("move", "edge"):
        if args.cmd == "move":
            def pts(b):
                dest = content_to_screen(b, parse_xy(args.to), args.inset_top)
                return [dest]
        else:
            def pts(b):
                return [edge_point(b, args.edge, args.inset_top)]
        win, points, blockers = locate(args, pts, raise_first=not args.no_raise)
        report(win, points, blockers, {"dry_run": args.dry_run})
        if blockers:
            return REFUSED
        if args.dry_run:
            return 0
        require_trusted()
        dest = points[0]
        for p in interpolate(cursor_location(), dest, args.steps):
            post_move(p)
            time.sleep(0.01)
        end = time.time() + (args.hold if args.cmd == "edge" else 0)
        while time.time() < end:
            post_move(dest)
            time.sleep(0.05)
        time.sleep(0.05)
        print(json.dumps({"cursor": cursor_location()}))
        return 0
    if args.cmd == "drag":
        win, points, blockers = locate(args, lambda b: [
            content_to_screen(b, parse_xy(args.start), args.inset_top),
            content_to_screen(b, parse_xy(args.to), args.inset_top)], raise_first=not args.no_raise)
        report(win, points, blockers, {"dry_run": args.dry_run})
        if blockers:
            return REFUSED
        if args.dry_run:
            return 0
        require_trusted()
        shoot = (lambda: capture_with_cursor(win["bounds"], args.held_out)) if args.held_out else None
        print(json.dumps(right_drag(points[0], points[1], args.steps, args.settle,
                                    locked=args.locked, while_held=shoot)))
        if args.out:
            return capture_with_cursor(win["bounds"], args.out)
        return 0
    if args.cmd == "capture":
        win, points, blockers = locate(args, lambda b: coverage_points(b, args.inset_top), raise_first=not args.no_raise)
        report(win, points, blockers)
        if blockers:
            return REFUSED
        cmd = ["screencapture", "-x", "-C", "-o", "-l", str(win["id"]), args.out]
        return subprocess.call(cmd)
    return 1


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    sub = p.add_subparsers(dest="cmd", required=True)
    for name in ("check", "move", "edge", "drag", "capture"):
        s = sub.add_parser(name)
        s.add_argument("--pid", type=int, required=True)
        s.add_argument("--inset-top", type=float, default=0, help="title bar height excluded from content")
        s.add_argument("--no-raise", action="store_true")
        s.add_argument("--dry-run", action="store_true", help="report without posting events")
        if name == "check":
            s.add_argument("--point")
        if name == "move":
            s.add_argument("--to", required=True)
            s.add_argument("--steps", type=int, default=8)
        if name == "edge":
            s.add_argument("--edge", choices=["left", "right", "top", "bottom"], required=True)
            s.add_argument("--hold", type=float, default=0)
            s.add_argument("--steps", type=int, default=8)
        if name == "drag":
            s.add_argument("--from", dest="start", required=True)
            s.add_argument("--to", required=True)
            s.add_argument("--steps", type=int, default=10)
            s.add_argument("--locked", action="store_true",
                           help="post drag events as a dissociated pointer does: location at --from, motion in the deltas")
            s.add_argument("--held-out", help="picture of the window's screen area with the OS pointer while the button is held")
            s.add_argument("--settle", type=float, default=0.5, help="seconds held before, after and past the drag")
            s.add_argument("--out", help="picture of the window's screen area with the OS pointer, after the release")
        if name == "capture":
            s.add_argument("--out", required=True)
    args = p.parse_args(argv)
    # Raising a window, posting pointer events, and grabbing a window all need the user's hands off.
    needs_focus = args.cmd != "check" or not args.no_raise
    if args.dry_run and args.no_raise:
        needs_focus = False
    if not needs_focus:
        return run(args)
    needs = "the mouse" if args.cmd in ("move", "edge", "drag") else "to bring a game window to the front"
    with hold(f"pointer_window {args.cmd} {os.environ.get('BEADS_ACTOR', '')}".strip(), needs=needs):
        return run(args)


if __name__ == "__main__":
    sys.exit(main())
