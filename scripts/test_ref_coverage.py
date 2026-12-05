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

    def test_runtime_header_dump(self):
        """Compile a small instrumented program with the real header and check the dump."""
        src = os.path.join(self.d, "p.c")
        with open(src, "w") as f:
            f.write("#include <stdio.h>\n"
                    "__attribute__((noinline)) void ffxi_aaaa0001(void){puts(\"a\");}\n"
                    "__attribute__((noinline)) void ffxi_aaaa0002(void){puts(\"b\");}\n"
                    "int main(void){ffxi_aaaa0001();ffxi_aaaa0001();return 0;}\n")
        hdr = os.path.join(self.d, "cov_rt.h")
        with open(hdr, "w") as f:
            f.write(rc.RUNTIME_HEADER)
        al = os.path.join(self.d, "al.txt")
        with open(al, "w") as f:
            f.write(rc.ALLOWLIST.replace("*/generated/ffxi/*", "*/p.c"))
        exe = os.path.join(self.d, "p")
        r = subprocess.run(["clang", "-O0", "-fsanitize-coverage=func,trace-pc-guard",
                            "-fsanitize-coverage-allowlist=" + al, "-include", hdr, src, "-o", exe],
                           capture_output=True, text=True)
        if r.returncode:
            self.skipTest("clang unavailable: " + r.stderr[:200])
        out = os.path.join(self.d, "dump.txt")
        subprocess.run([exe], env=dict(os.environ, XI_COV_OUT=out, XI_COV_BUILD="t1"),
                       capture_output=True, check=True)
        build, names, _ = rc.read_dump(out)
        self.assertEqual(build, "t1")
        self.assertEqual(names, {"ffxi_aaaa0001"})


if __name__ == "__main__":
    unittest.main()
