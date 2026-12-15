import json, os, shutil, subprocess, sys, tempfile, unittest
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ref_coverage as rc

GEN = """void ffxi_10000001(Guest* g)
{
    ffxi_10000002(g);
}
void ffxi_10000002(Guest* g)
{
    ffxi_10000003(g);
}
void ffxi_10000003(Guest* g)
{
}
void ffxi_10000004(Guest* g)
{
    ffxi_10000005(g);
}
void ffxi_10000005(Guest* g)
{
}
void ffxi_10000006(Guest* g)
{
    ffxi_10000004(g);
}
"""


class T(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        os.makedirs(os.path.join(self.d, "generated", "ffxi"))
        with open(os.path.join(self.d, "generated", "ffxi", "funcs_000.c"), "w") as f:
            f.write(GEN)

    def tearDown(self):
        shutil.rmtree(self.d)

    def test_census_edges(self):
        f = rc.census(self.d)
        self.assertEqual(len(f), 6)
        self.assertEqual(f["ffxi_10000001"], {"ffxi_10000002"})

    def test_census_main_module(self):
        """FFXiMain.dll is generated/all as f_<addr>, with suffixed variants."""
        os.makedirs(os.path.join(self.d, "generated", "all"))
        with open(os.path.join(self.d, "generated", "all", "funcs_000.c"), "w") as f:
            f.write("void f_20000001(Guest* g)\n{\n    REGS_STORE; f_20000002_body(g); REGS_LOAD;\n}\n"
                    "void f_20000002_body(Guest* g)\n{\n    ffxi_10000001(g);\n}\n")
        f = rc.census(self.d)
        self.assertEqual(len(f), 8)
        self.assertEqual(f["f_20000001"], {"f_20000002_body"})
        self.assertEqual(f["f_20000002_body"], {"ffxi_10000001"})

    def test_report_split_by_nearest_hit_caller(self):
        f = {
            "f_10000001": {"f_10000003", "f_10000005"},  # hit
            "f_10000002": {"f_10000003"},                # hit; ties go to the lower address
            "f_10000003": {"f_10000004"},
            "f_10000004": set(),
            "f_10000005": {"f_10000006"},
            "f_10000006": {"f_10000007"},
            "f_10000008": {"f_10000007"},                # hit; nearer to 7 than 1 is
            "f_10000007": set(),
            "f_10000009": {"f_1000000a"},                # uncalled root
            "f_1000000a": set(),
            "f_1000000b": {"f_1000000c"},                # a cycle no root reaches
            "f_1000000c": {"f_1000000b"},
            "f_1000000d": set(),                         # reached only by a ref edge
        }
        hit = {"f_10000001", "f_10000002", "f_10000008"}
        rep = rc.build_report(f, hit, {"f_10000004"}, extra={"f_10000002": {"f_1000000d"}})
        self.assertEqual(rep["unexecuted"], 10)
        live = {c["root"]: c for c in rep["live_subtrees"]}
        self.assertEqual(live["f_10000001"]["functions"], ["f_10000003", "f_10000004", "f_10000005", "f_10000006"])
        self.assertEqual(live["f_10000001"]["entries"], ["f_10000003", "f_10000005"])
        self.assertEqual(live["f_10000001"]["depth"], 2)
        self.assertEqual(live["f_10000001"]["census_linked"], ["f_10000004"])
        self.assertEqual(live["f_10000008"]["functions"], ["f_10000007"])
        self.assertEqual(live["f_10000002"]["functions"], ["f_1000000d"])
        self.assertEqual(rep["live_subtrees"][0]["root"], "f_10000001")
        self.assertEqual([(c["root"], c["size"]) for c in rep["uncalled_subtrees"]], [("f_10000009", 2)])
        self.assertEqual(rep["unreached_cycles"], ["f_1000000b", "f_1000000c"])
        self.assertEqual(rep["edges"], {"call": 10, "ref": 1})

    def test_ref_edges_from_constants_and_tables(self):
        """A stored table address reaches every slot up to the first non-slot; an entry is a callback."""
        gen = os.path.join(self.d, "generated")
        os.makedirs(os.path.join(gen, "all"))
        with open(os.path.join(gen, "all", "funcs_000.c"), "w") as f:
            f.write("void f_10000100(Guest* g)\n{\n    wr32(A, (uint32_t)((0x10001000u + RD)));\n}\n"
                    "void f_10000200(Guest* g)\n{\n    { uint32_t v = (0x10005020u + RD); }\n}\n"
                    + "".join("void f_%08x(Guest* g)\n{\n}\n" % a for a in (0x10005000, 0x10005010, 0x10005020)))
        with open(os.path.join(gen, "build.json"), "w") as f:
            json.dump({"build": "b1"}, f)
        os.makedirs(os.path.join(self.d, "meta"))
        with open(os.path.join(self.d, "meta", "FFXiMain.b1.meta.json"), "w") as f:
            json.dump({"functions": [{"entry": a} for a in (0x10000100, 0x10000200, 0x10005000, 0x10005010, 0x10005020)]}, f)
        with open(os.path.join(gen, "FFXiMain.unpacked.dll"), "wb") as f:
            f.write(tiny_pe([0x10005000, 0x10005010, 0x12345678, 0x10005020], relocated=[0, 4, 8, 12]))
        refs = {}
        funcs = rc.census(self.d, refs)
        edges = rc.ref_edges(self.d, funcs, refs)
        self.assertEqual(edges["f_10000100"], {"f_10005000", "f_10005010"})
        self.assertEqual(edges["f_10000200"], {"f_10005020"})


def tiny_pe(dwords, relocated):
    """A PE32 image with one data section at RVA 0x1000 and its base relocations at RVA 0x2000."""
    import struct
    img = bytearray(0x600)
    struct.pack_into("<I", img, 0x3C, 0x40)
    img[0x40:0x44] = b"PE\0\0"
    struct.pack_into("<HH", img, 0x44, 0x14C, 2)  # machine, sections
    struct.pack_into("<H", img, 0x54, 224)       # optional header size
    opt = 0x58
    struct.pack_into("<I", img, opt + 28, 0x10000000)
    block = struct.pack("<II", 0x1000, 8 + 2 * len(relocated)) + b"".join(
        struct.pack("<H", 0x3000 | o) for o in relocated)
    struct.pack_into("<II", img, opt + 96 + 5 * 8, 0x2000, len(block))
    for i, (name, va, raw) in enumerate(((b".data", 0x1000, 0x200), (b".reloc", 0x2000, 0x400))):
        o = opt + 224 + 40 * i
        img[o:o + 8] = name.ljust(8, b"\0")
        struct.pack_into("<IIII", img, o + 8, 0x200, va, 0x200, raw)
    for i, v in enumerate(dwords):
        struct.pack_into("<I", img, 0x200 + 4 * i, v)
    img[0x400:0x400 + len(block)] = block
    return bytes(img)


class Probe(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()

    def tearDown(self):
        shutil.rmtree(self.d)

    def compile_probe(self, main):
        """Compile a small instrumented program with the real header; returns the executable."""
        src = os.path.join(self.d, "p.c")
        with open(src, "w") as f:
            f.write("#include <stdio.h>\n#include <signal.h>\n#include <stdlib.h>\n"
                    "__attribute__((noinline)) void ffxi_aaaa0001(void){puts(\"a\");}\n"
                    "__attribute__((noinline)) void ffxi_aaaa0002(void){puts(\"b\");}\n"
                    "__attribute__((noinline)) void f_bbbb0001_body(void){puts(\"c\");}\n"
                    "__attribute__((noinline)) void f_helper(void){puts(\"d\");}\n"
                    + main)
        hdr = os.path.join(self.d, "cov_rt.h")
        with open(hdr, "w") as f:
            f.write(rc.RUNTIME_HEADER)
        al = os.path.join(self.d, "al.txt")
        with open(al, "w") as f:
            f.write("src:*/p.c\nfun:*\n")
        exe = os.path.join(self.d, "p")
        r = subprocess.run(["clang", "-O0", "-fsanitize-coverage=func,trace-pc-guard",
                            "-fsanitize-coverage-allowlist=" + al, "-include", hdr, src, "-o", exe],
                           capture_output=True, text=True)
        if r.returncode:
            self.skipTest("clang unavailable: " + r.stderr[:200])
        return exe

    def run_probe(self, exe):
        out = os.path.join(self.d, "dump.txt")
        r = subprocess.run([exe], env=dict(os.environ, XI_COV_OUT=out, XI_COV_BUILD="t1"), capture_output=True)
        return r.returncode, rc.read_dump(out)

    def test_runtime_header_dump(self):
        exe = self.compile_probe("int main(void){ffxi_aaaa0001();ffxi_aaaa0001();f_bbbb0001_body();f_helper();"
                                 "return 0;}\n")
        code, (build, names, _) = self.run_probe(exe)
        self.assertEqual(code, 0)
        self.assertEqual(build, "t1")
        self.assertEqual(names, {"ffxi_aaaa0001", "f_bbbb0001_body"})

    def test_runtime_header_declares_no_libc_names(self):
        """A source's own static dup() (runtime/portable/vfs.c) still compiles with the header."""
        src = os.path.join(self.d, "v.c")
        with open(src, "w") as f:
            f.write("static char* dup(const char* s){return (char*)s;}\nchar* use(void){return dup(\"x\");}\n")
        hdr = os.path.join(self.d, "cov_rt.h")
        with open(hdr, "w") as f:
            f.write(rc.RUNTIME_HEADER)
        r = subprocess.run(["clang", "-c", "-include", hdr, src, "-o", os.path.join(self.d, "v.o")],
                           capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr[:400])

    def test_runtime_header_dump_on_sigterm(self):
        """SIGTERM dumps, then still ends the process by the signal; _Exit afterwards is not reached."""
        exe = self.compile_probe("int main(void){ffxi_aaaa0002();raise(SIGTERM);_Exit(0);}\n")
        code, (build, names, _) = self.run_probe(exe)
        self.assertEqual(code, -15)
        self.assertEqual(names, {"ffxi_aaaa0002"})


if __name__ == "__main__":
    unittest.main()
