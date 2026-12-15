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

    def test_report_clusters(self):
        f = rc.census(self.d)
        rep = rc.build_report(f, {"ffxi_10000001", "ffxi_10000002"}, {"ffxi_10000005"})
        self.assertEqual(rep["unexecuted"], 4)
        sizes = sorted(c["size"] for c in rep["clusters"])
        self.assertEqual(sizes, [1, 3])
        big = [c for c in rep["clusters"] if c["size"] == 3][0]
        self.assertTrue(big["dead_candidate"] is True)
        self.assertEqual(big["uncalled_roots"], ["ffxi_10000006"])
        self.assertEqual(big["census_linked_count"], 1)
        live = [c for c in rep["clusters"] if c["size"] == 1][0]
        self.assertFalse(live["dead_candidate"])
        self.assertEqual(live["reached_from_hit"], ["ffxi_10000002"])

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
