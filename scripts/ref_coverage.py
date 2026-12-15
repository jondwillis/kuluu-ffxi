#!/usr/bin/env python3
"""Function-level coverage of the pinned reference build (bead kuluu-next-f6s0.69).

Subcommands:
  prepare   write the Kuluu-owned runtime header and allowlist into build/coverage/ (outside Git)
  recipe    print (or --run) the instrumented build of a CLONE of the reference tree
  census    list the generated f_<addr> (FFXiMain.dll) and ffxi_<addr> (FFXi.dll) functions
  merge     OR hit dumps into one accumulated hit set
  report    unexecuted functions, clustered by direct-call edges, ranked

The reference submodule is never modified: the coverage build runs in a clone of the tree
(build/coverage/tree) with XI_CFLAGS naming a force-included header and a sanitizer-coverage
allowlist. Generated C is read only to list function names and direct call edges.
"""
import argparse
import collections
import datetime
import glob
import json
import os
import re
import shlex
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import checkout_root  # noqa: E402

MAIN = str(checkout_root.main_checkout(ROOT))
# untracked trees live in the main checkout, so a worktree run shares one coverage build
COV = os.environ.get("XI_COV_DIR") or os.path.join(MAIN, "build", "coverage")


def default_ref():
    """The baseline reference root (reference/baseline.json), else the submodule."""
    try:
        with open(os.path.join(ROOT, "reference", "baseline.json")) as f:
            rel = json.load(f).get("reference_root")
    except (OSError, ValueError):
        rel = None
    if rel and os.path.isdir(os.path.join(MAIN, rel)):
        return os.path.join(MAIN, rel)
    return os.path.join(MAIN, "reference", "xi-on-anything")


REF = default_ref()
# generated/all holds FFXiMain.dll as f_<addr>; generated/ffxi holds FFXi.dll as ffxi_<addr>.
# Patched and split variants carry a suffix (f_<addr>_body, _sel, _p_<addon>).
MODULES = ("all", "ffxi")
NAME = r"(?:f|ffxi)_[0-9a-f]{8}\w*"
DEF_RE = re.compile(r"^void (%s)\(Guest\* ?g\)\s*$" % NAME)
CALL_RE = re.compile(r"\b(%s)\(g\)" % NAME)
GEN_NAME_RE = re.compile(r"(?:f|ffxi)_[0-9a-f]{8}")

RUNTIME_HEADER = r'''/* Kuluu-owned coverage runtime. Force-included with -include; every definition is weak so
 * translation units that include it link together. Function-level: each guard is cleared on
 * its first hit and the hit function is named through dladdr.
 * It includes no system header: a force-included declaration such as unistd.h's dup() collides
 * with a source's own static function of that name. Libc calls go through asm-labelled names. */
#ifndef KULUU_COV_RT_H
#define KULUU_COV_RT_H
#ifdef __cplusplus
extern "C" {
#endif
#ifdef __APPLE__
#define XI_COV_SYM(n) "_" n
#define XI_COV_SIGUSR1 30
#else
#define XI_COV_SYM(n) n
#define XI_COV_SIGUSR1 10
#endif
#define XI_COV_SIGINT 2
#define XI_COV_SIGTERM 15
#define XI_COV_MAX 262144u
#define XI_COV_WEAK __attribute__((weak, no_sanitize("coverage")))
#define XI_COV_WEAK_DATA __attribute__((weak))
typedef __UINT32_TYPE__ xi_cov_u32;
typedef __UINTPTR_TYPE__ xi_cov_uptr;
typedef void (*xi_cov_handler)(int);
typedef struct { const char* fname; void* fbase; const char* sname; void* saddr; } xi_cov_dl_info;
extern char* xi_cov_c_getenv(const char*) __asm__(XI_COV_SYM("getenv"));
extern int xi_cov_c_creat(const char*, unsigned short) __asm__(XI_COV_SYM("creat"));
extern long xi_cov_c_write(int, const void*, unsigned long) __asm__(XI_COV_SYM("write"));
extern int xi_cov_c_close(int) __asm__(XI_COV_SYM("close"));
extern int xi_cov_c_atexit(void (*)(void)) __asm__(XI_COV_SYM("atexit"));
extern xi_cov_handler xi_cov_c_signal_set(int, xi_cov_handler) __asm__(XI_COV_SYM("signal"));
extern int xi_cov_c_raise(int) __asm__(XI_COV_SYM("raise"));
extern int xi_cov_c_dladdr(const void*, xi_cov_dl_info*) __asm__(XI_COV_SYM("dladdr"));

XI_COV_WEAK_DATA volatile xi_cov_u32 xi_cov_next_guard;
XI_COV_WEAK_DATA volatile xi_cov_u32 xi_cov_count;
XI_COV_WEAK_DATA volatile xi_cov_u32 xi_cov_armed;
XI_COV_WEAK_DATA const char* xi_cov_name[XI_COV_MAX];
XI_COV_WEAK_DATA xi_cov_uptr xi_cov_off[XI_COV_MAX];

XI_COV_WEAK int xi_cov_put(int fd, const char* s) {
    unsigned long n = 0;
    while (s[n]) n++;
    return xi_cov_c_write(fd, s, n) == (long)n;
}
/* f_<8 hex> (FFXiMain.dll) or ffxi_<8 hex> (FFXi.dll), with any suffix */
XI_COV_WEAK int xi_cov_generated(const char* s) {
    if (s[0] == 'f' && s[1] == 'f' && s[2] == 'x' && s[3] == 'i' && s[4] == '_') s += 5;
    else if (s[0] == 'f' && s[1] == '_') s += 2;
    else return 0;
    for (int i = 0; i < 8; i++)
        if (!((s[i] >= '0' && s[i] <= '9') || (s[i] >= 'a' && s[i] <= 'f'))) return 0;
    return 1;
}
XI_COV_WEAK void xi_cov_dump(void) {
    const char* path = xi_cov_c_getenv("XI_COV_OUT");
    if (!path || !*path) return;
    int fd = xi_cov_c_creat(path, 0644);
    if (fd < 0) return;
    const char* build = xi_cov_c_getenv("XI_COV_BUILD");
    if (!xi_cov_put(fd, "# build ") || !xi_cov_put(fd, build ? build : "unknown") || !xi_cov_put(fd, "\n")) {
        xi_cov_c_close(fd);
        return;
    }
    xi_cov_u32 count = xi_cov_count;
    if (count > XI_COV_MAX) count = XI_COV_MAX;
    for (xi_cov_u32 i = 0; i < count; i++) {
        int ok;
        if (xi_cov_name[i]) {
            ok = xi_cov_put(fd, xi_cov_name[i]) && xi_cov_put(fd, "\n");
        } else {
            char hex[24] = "@0x";
            int n = 3, shift = 60;
            xi_cov_uptr v = xi_cov_off[i];
            while (shift > 0 && !((v >> shift) & 15)) shift -= 4;
            for (; shift >= 0; shift -= 4) hex[n++] = "0123456789abcdef"[(v >> shift) & 15];
            hex[n++] = '\n';
            hex[n] = 0;
            ok = xi_cov_put(fd, hex);
        }
        if (!ok) break;
    }
    xi_cov_c_close(fd);
}
/* SIGUSR1 dumps and runs on. SIGTERM and SIGINT dump, then end the process as before. */
XI_COV_WEAK void xi_cov_signal(int sig) {
    xi_cov_dump();
    if (sig == XI_COV_SIGUSR1) return;
    xi_cov_c_signal_set(sig, (xi_cov_handler)0);
    xi_cov_c_raise(sig);
}
/* Armed before main: the host's SDL then leaves SIGTERM and SIGINT to these handlers. SDL's own
 * handlers end in _Exit, which skips atexit and so the dump. */
XI_COV_WEAK __attribute__((constructor)) void xi_cov_arm(void) {
    if (__sync_lock_test_and_set(&xi_cov_armed, 1)) return;
    xi_cov_c_atexit(xi_cov_dump);
    xi_cov_c_signal_set(XI_COV_SIGUSR1, xi_cov_signal);
    xi_cov_c_signal_set(XI_COV_SIGTERM, xi_cov_signal);
    xi_cov_c_signal_set(XI_COV_SIGINT, xi_cov_signal);
}
XI_COV_WEAK void __sanitizer_cov_trace_pc_guard_init(xi_cov_u32* start, xi_cov_u32* stop) {
    if (start == stop || *start) return;
    for (xi_cov_u32* p = start; p < stop; p++) *p = __sync_add_and_fetch(&xi_cov_next_guard, 1);
}
XI_COV_WEAK void __sanitizer_cov_trace_pc_guard(xi_cov_u32* guard) {
    if (!*guard) return;
    *guard = 0;
    xi_cov_dl_info info;
    void* pc = __builtin_return_address(0);
    const char* name = 0;
    xi_cov_uptr off = (xi_cov_uptr)pc;
    if (xi_cov_c_dladdr(pc, &info)) {
        const char* s = info.sname;
        while (s && *s == '_') s++;
        if (s && !xi_cov_generated(s)) return; /* a named non-generated function */
        name = s;
        off = (xi_cov_uptr)pc - (xi_cov_uptr)info.fbase;
    }
    xi_cov_u32 i = __sync_fetch_and_add(&xi_cov_count, 1);
    if (i >= XI_COV_MAX) return;
    xi_cov_name[i] = name;
    xi_cov_off[i] = off;
}
#ifdef __cplusplus
}
#endif
#endif
'''

# relative paths (generated/all/funcs_000.c) and absolute ones both match; fun:* is needed for
# src: to enable anything
ALLOWLIST = "src:*generated/all/*\nsrc:*generated/ffxi/*\nfun:*\n"


def census(ref=REF):
    """Map function name -> set of direct callees, from generated/{all,ffxi}/funcs_*.c."""
    funcs = {}
    paths = []
    for module in MODULES:
        paths += sorted(glob.glob(os.path.join(ref, "generated", module, "funcs_*.c")))
    for path in paths:
        cur = None
        with open(path, errors="replace") as f:
            for line in f:
                m = DEF_RE.match(line.rstrip("\n"))
                if m:
                    cur = m.group(1)
                    funcs[cur] = set()
                    continue
                if cur:
                    for c in CALL_RE.findall(line):
                        if c != cur:
                            funcs[cur].add(c)
    return funcs


def cmd_prepare(a):
    os.makedirs(COV, exist_ok=True)
    with open(os.path.join(COV, "cov_rt.h"), "w") as f:
        f.write(RUNTIME_HEADER)
    with open(os.path.join(COV, "allowlist.txt"), "w") as f:
        f.write(ALLOWLIST)
    print(COV)


def recipe_cflags():
    return " ".join([
        "-fsanitize-coverage=func,trace-pc-guard",
        "-fsanitize-coverage-allowlist=" + os.path.join(COV, "allowlist.txt"),
        "-include", os.path.join(COV, "cov_rt.h"),
    ])


def cmd_recipe(a):
    tree = os.path.join(COV, "tree")
    ref = os.path.abspath(a.ref)
    # the build reuses the source tree's third-party archives; its other build/ output is not copied
    clone = ["rsync", "-a", "--delete", "--exclude", ".git",
             "--include", "/build/", "--include", "/build/third_party/***",
             "--include", "/build/milestone-evidence/", "--include", "/build/milestone-evidence/cache/***",
             "--exclude", "/build/*", ref + "/", tree + "/"]
    env_note = {"XI_CFLAGS": recipe_cflags()}
    target = "app" if sys.platform == "darwin" else "host64"
    # recomp.py needs capstone and pefile
    build = ["nice", "-n", "10", a.python, "tools/build_posix.py", target, "--game", os.path.abspath(a.game)]
    print("# 1. clone %s (the source tree stays untouched)" % ref)
    print(shlex.join(clone))
    print("# 2. build there (XI_TP_CFLAGS, not XI_CFLAGS, reaches the third-party archives)")
    print("cd %s && %s %s" % (shlex.quote(tree),
                              " ".join("%s=%s" % (k, shlex.quote(v)) for k, v in env_note.items()),
                              shlex.join(build)))
    print("# 3. run it with XI_COV_OUT=build/coverage/<build-id>/<trial-id>.txt and XI_COV_BUILD=<id>;")
    print("#    send SIGUSR1 to dump while running (also dumps at exit)")
    if a.run:
        cmd_prepare(argparse.Namespace())
        os.makedirs(tree, exist_ok=True)
        subprocess.run(clone, check=True)
        env = dict(os.environ, **env_note)
        subprocess.run(build, cwd=tree, env=env, check=True)


def cmd_census(a):
    funcs = census(a.ref)
    for n in sorted(funcs):
        print(n)
    print("# %d functions" % len(funcs), file=sys.stderr)


def read_dump(path):
    build, names, offs = None, set(), set()
    with open(path) as f:
        for line in f:
            line = line.strip()
            if line.startswith("# build "):
                build = line[8:]
            elif GEN_NAME_RE.match(line):
                names.add(line)
            elif line.startswith("@0x"):
                offs.add(line)
    return build, names, offs


def resolve_offsets(offs, symfile):
    """Resolve @0xoff lines with `nm -n` output (address name); the nearest preceding symbol wins."""
    syms = []
    with open(symfile) as f:
        for line in f:
            p = line.split()
            if len(p) >= 3 and re.fullmatch(r"[0-9a-fA-F]+", p[0]):
                syms.append((int(p[0], 16), p[2].lstrip("_")))
    syms.sort()
    import bisect
    keys = [s[0] for s in syms]
    out = set()
    for o in offs:
        i = bisect.bisect_right(keys, int(o[1:], 16)) - 1
        if i >= 0 and GEN_NAME_RE.match(syms[i][1]):
            out.add(syms[i][1])
    return out


def cmd_merge(a):
    hits, builds, trials = set(), set(), {}
    for p in a.dumps:
        b, names, offs = read_dump(p)
        if a.symbols:
            names |= resolve_offsets(offs, a.symbols)
        builds.add(b)
        hits |= names
        trials[os.path.basename(p)] = sorted(names)
    if len(builds) > 1 and not a.allow_mixed:
        sys.exit("refusing to merge dumps from different builds: %s" % sorted(map(str, builds)))
    with open(a.out, "w") as f:
        json.dump({"build": sorted(map(str, builds)), "hit": sorted(hits), "trials": trials}, f, indent=1)
    print("%d functions hit across %d dumps" % (len(hits), len(a.dumps)), file=sys.stderr)


def load_set(path):
    """Names or bare hex addresses, one per line or a JSON list."""
    with open(path) as f:
        text = f.read()
    try:
        items = json.loads(text)
    except ValueError:
        items = [l.strip() for l in text.splitlines() if l.strip() and not l.startswith("#")]
    out = set()
    for i in items:
        i = str(i).lower().removeprefix("0x")
        out.add(i if i.startswith("ffxi_") else "ffxi_" + i)
    return out


def components(nodes, edges):
    adj = collections.defaultdict(set)
    for a, bs in edges.items():
        for b in bs:
            if a in nodes and b in nodes:
                adj[a].add(b)
                adj[b].add(a)
    seen, comps = set(), []
    for n in sorted(nodes):
        if n in seen:
            continue
        stack, comp = [n], []
        seen.add(n)
        while stack:
            x = stack.pop()
            comp.append(x)
            for y in adj[x]:
                if y not in seen:
                    seen.add(y)
                    stack.append(y)
        comps.append(sorted(comp))
    return comps


def build_report(funcs, hit, linked=None, trials=None):
    hit = hit & set(funcs)
    miss = set(funcs) - hit
    inbound = collections.defaultdict(set)
    for a, bs in funcs.items():
        for b in bs:
            inbound[b].add(a)
    clusters = []
    for comp in components(miss, funcs):
        cs = set(comp)
        entries = [f for f in comp if inbound[f] - cs]
        from_hit = sorted({c for f in comp for c in inbound[f] if c in hit})
        roots = [f for f in comp if not inbound[f]]
        c = {
            "size": len(comp),
            "reached_from_hit": from_hit[:20],
            "reach": len(from_hit),
            "entry_points": entries[:20],
            "dead_candidate": not entries and not from_hit,
            "functions": comp[:50],
            "uncalled_roots": roots[:20],
        }
        if linked is not None:
            c["census_linked"] = sorted(cs & linked)[:50]
            c["census_linked_count"] = len(cs & linked)
        if trials:
            near = {t for t, names in trials.items() if set(names) & set(from_hit)}
            c["neighbour_trials"] = sorted(near)[:20]
        clusters.append(c)
    # live clusters first (called from something that ran), then by size
    clusters.sort(key=lambda c: (c["dead_candidate"], -c["reach"], -c["size"]))
    rep = {
        "date": datetime.date.today().isoformat(),
        "total": len(funcs), "hit": len(hit), "unexecuted": len(miss),
        "clusters": clusters,
        "note": "direct calls only; calls through the dispatch table are not edges, so a "
                "dead_candidate may be reached indirectly",
    }
    if linked is not None:
        rep["census_linked_total"] = len(linked & set(funcs))
        rep["census_linked_unexecuted"] = len((linked & set(funcs)) & miss)
    return rep


def cmd_report(a):
    funcs = census(a.ref)
    with open(a.hits) as f:
        data = json.load(f)
    linked = load_set(a.linked) if a.linked else None
    rep = build_report(funcs, set(data["hit"]), linked, data.get("trials"))
    rep["build"] = data.get("build")
    rep["dumps"] = sorted(data.get("trials") or [])
    rep["clusters_total"] = len(rep["clusters"])
    written = dict(rep, clusters=rep["clusters"][:a.clusters] if a.clusters else rep["clusters"])
    text = json.dumps(written, indent=1)
    if a.out:
        with open(a.out, "w") as f:
            f.write(text + "\n")
    print("total %d hit %d unexecuted %d clusters %d" %
          (rep["total"], rep["hit"], rep["unexecuted"], len(rep["clusters"])))
    for c in rep["clusters"][:a.top]:
        print("  size %-5d reach %-3d %s %s" % (c["size"], c["reach"],
              "dead?" if c["dead_candidate"] else "live", " ".join(c["functions"][:3])))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("prepare").set_defaults(fn=cmd_prepare)
    r = sub.add_parser("recipe")
    r.add_argument("--game", required=True)
    r.add_argument("--run", action="store_true")
    r.add_argument("--ref", default=REF, help="reference tree to clone (default: the baseline root)")
    r.add_argument("--python", default=os.environ.get("XI_PY", sys.executable),
                   help="Python with capstone and pefile for recomp.py (default: XI_PY, else this one)")
    r.set_defaults(fn=cmd_recipe)
    c = sub.add_parser("census")
    c.add_argument("--ref", default=REF)
    c.set_defaults(fn=cmd_census)
    m = sub.add_parser("merge")
    m.add_argument("dumps", nargs="+")
    m.add_argument("--out", required=True)
    m.add_argument("--symbols", help="nm -n output of the coverage binary, to resolve @0x lines")
    m.add_argument("--allow-mixed", action="store_true")
    m.set_defaults(fn=cmd_merge)
    p = sub.add_parser("report")
    p.add_argument("hits")
    p.add_argument("--ref", default=REF)
    p.add_argument("--linked", help="census-linked functions: JSON list or one name/address per line")
    p.add_argument("--out", help="e.g. docs/reference-coverage-<date>.json")
    p.add_argument("--top", type=int, default=15)
    p.add_argument("--clusters", type=int, default=0, help="write only the first N ranked clusters (default: all)")
    p.set_defaults(fn=cmd_report)
    a = ap.parse_args()
    a.fn(a)


if __name__ == "__main__":
    main()
