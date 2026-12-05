#!/usr/bin/env python3
"""Function-level coverage of the pinned reference build (bead kuluu-next-f6s0.69).

Subcommands:
  prepare   write the Kuluu-owned runtime header and allowlist into build/coverage/ (outside Git)
  recipe    print (or --run) the instrumented build of a CLONE of the reference tree
  census    list the generated ffxi_<addr> functions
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
REF = os.path.join(ROOT, "reference", "xi-on-anything")
COV = os.path.join(ROOT, "build", "coverage")
DEF_RE = re.compile(r"^void (ffxi_[0-9a-f]{8})\(Guest\* ?g\)\s*$")
CALL_RE = re.compile(r"\b(ffxi_[0-9a-f]{8})\(g\)")

RUNTIME_HEADER = r'''/* Kuluu-owned coverage runtime. Force-included with -include; every definition is weak so
 * translation units that include it link together. Function-level: each guard is cleared on
 * its first hit and the hit function is named through dladdr. */
#ifndef KULUU_COV_RT_H
#define KULUU_COV_RT_H
#include <dlfcn.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <fcntl.h>
#include <unistd.h>
#ifdef __cplusplus
extern "C" {
#endif
#define XI_COV_MAX 262144u
#define XI_WEAK __attribute__((weak))
XI_WEAK volatile uint32_t xi_cov_next_guard;
XI_WEAK volatile uint32_t xi_cov_count;
XI_WEAK volatile uint32_t xi_cov_armed;
XI_WEAK const char* xi_cov_name[XI_COV_MAX];
XI_WEAK uintptr_t xi_cov_off[XI_COV_MAX];

XI_WEAK void xi_cov_dump(void) {
    const char* path = getenv("XI_COV_OUT");
    if (!path || !*path) return;
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0) return;
    char line[256];
    const char* build = getenv("XI_COV_BUILD");
    int n = snprintf(line, sizeof line, "# build %s\n", build ? build : "unknown");
    if (write(fd, line, (size_t)n) < 0) { close(fd); return; }
    uint32_t count = xi_cov_count;
    if (count > XI_COV_MAX) count = XI_COV_MAX;
    for (uint32_t i = 0; i < count; i++) {
        if (xi_cov_name[i]) n = snprintf(line, sizeof line, "%s\n", xi_cov_name[i]);
        else n = snprintf(line, sizeof line, "@0x%llx\n", (unsigned long long)xi_cov_off[i]);
        if (write(fd, line, (size_t)n) < 0) break;
    }
    close(fd);
}
XI_WEAK void xi_cov_signal(int sig) { (void)sig; xi_cov_dump(); }
XI_WEAK void xi_cov_arm(void) {
    if (__sync_lock_test_and_set(&xi_cov_armed, 1)) return;
    atexit(xi_cov_dump);
    signal(SIGUSR1, xi_cov_signal);
}
XI_WEAK void __sanitizer_cov_trace_pc_guard_init(uint32_t* start, uint32_t* stop) {
    if (start == stop || *start) return;
    for (uint32_t* p = start; p < stop; p++) *p = __sync_add_and_fetch(&xi_cov_next_guard, 1);
}
XI_WEAK void __sanitizer_cov_trace_pc_guard(uint32_t* guard) {
    if (!*guard) return;
    *guard = 0;
    xi_cov_arm();
    Dl_info info;
    void* pc = __builtin_return_address(0);
    const char* name = 0;
    uintptr_t off = (uintptr_t)pc;
    if (dladdr(pc, &info)) {
        const char* s = info.dli_sname;
        while (s && *s == '_') s++;
        if (s && strncmp(s, "ffxi_", 5)) return; /* a named non-generated function */
        name = s;
        off = (uintptr_t)pc - (uintptr_t)info.dli_fbase;
    }
    uint32_t i = __sync_fetch_and_add(&xi_cov_count, 1);
    if (i >= XI_COV_MAX) return;
    xi_cov_name[i] = name;
    xi_cov_off[i] = off;
}
#ifdef __cplusplus
}
#endif
#endif
'''

ALLOWLIST = "src:*/generated/ffxi/*\nfun:*\n"  # fun:* is needed for src: to enable anything


def census(ref=REF):
    """Map function name -> set of direct callees, from generated/ffxi/funcs_*.c."""
    funcs = {}
    for path in sorted(glob.glob(os.path.join(ref, "generated", "ffxi", "funcs_*.c"))):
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
    clone = ["rsync", "-a", "--delete", "--exclude", "/build/", "--exclude", ".git",
             REF + "/", tree + "/"]
    env_note = {"XI_CFLAGS": recipe_cflags(),
                "XI_TP_DIR": os.path.join(REF, "build", "third_party")}
    build = [sys.executable, "tools/build_posix.py", "host64", "--game", a.game]
    print("# 1. clone the tree (the submodule stays untouched)")
    print(shlex.join(clone))
    print("# 2. build there; third-party archives are reused (XI_TP_CFLAGS is separate from XI_CFLAGS)")
    print("cd %s && %s %s" % (shlex.quote(tree),
                              " ".join("%s=%s" % (k, shlex.quote(v)) for k, v in env_note.items()),
                              shlex.join(build)))
    print("# 3. run the binary with XI_COV_OUT=build/coverage/<build-id>/<trial-id>.txt and XI_COV_BUILD=<id>;")
    print("#    send SIGUSR1 to dump while running (also dumps at exit)")
    if a.run:
        prep = argparse.Namespace()
        cmd_prepare(prep)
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
            elif line.startswith("ffxi_"):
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
        if i >= 0 and syms[i][1].startswith("ffxi_"):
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
    text = json.dumps(rep, indent=1)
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
    p.set_defaults(fn=cmd_report)
    a = ap.parse_args()
    a.fn(a)


if __name__ == "__main__":
    main()
