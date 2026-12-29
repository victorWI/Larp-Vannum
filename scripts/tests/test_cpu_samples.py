"""cpu_samples.py on a synthetic measure log and link map. Run from the checkout with unittest."""

import io
from pathlib import Path
import sys
import tempfile
import unittest
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import cpu_samples

# As crates/larp-gpu/src/cpusamples/tally.rs writes them (its test `report_shares_and_blocks`).
LOG = """\
2026-12-29T10:00:00.000000Z  INFO larp_gpu::cpusamples: cpu samples: image vodka.exe at 0x7ff600000000, size 0x2000000, timestamp 6770abcd, pdb 123456789ABCDEF001020304050607083 vodka.pdb; 1000 samples a second (LARP_CPU_SAMPLES)
2026-12-29T10:00:05.000000Z  INFO larp_gpu::cpusamples: cpu samples of "larp-list-#" (Mcycles): total=6.00; modules vodka.exe=4.00 amdxc64.dll=2.00
2026-12-29T10:00:05.000000Z  INFO larp_gpu::cpusamples: cpu samples of "unnamed (title, driver)" (Mcycles): total=14.00; modules ntdll.dll[syscall]=10.00 larp-image-0123456789abcdef.dll=3.50 vodka.exe=0.50
2026-12-29T10:00:30.000000Z  INFO larp_gpu::cpusamples: cpu samples since the start of "larp-list-#" (Mcycles): total=6.00; vodka.exe=4.00; blocks 0x1230=3.00 0x2010=1.00
2026-12-29T10:00:30.000000Z  INFO larp_gpu::cpusamples: cpu samples since the start of "unnamed (title, driver)" (Mcycles): total=14.00; vodka.exe=0.50; blocks 0x1240=0.50
2026-12-29T10:03:00.000000Z  INFO larp_gpu::cpusamples: cpu samples of "larp-list-#" (Mcycles): total=10.00; modules vodka.exe=10.00
2026-12-29T10:03:30.000000Z  INFO larp_gpu::cpusamples: cpu samples since the start of "larp-list-#" (Mcycles): total=16.00; vodka.exe=14.00; blocks 0x2000=10.00 0x1230=3.00 0x2010=1.00
2026-12-29T10:03:30.000000Z  INFO larp_gpu::cpusamples: cpu samples since the start of "unnamed (title, driver)" (Mcycles): total=14.00; vodka.exe=0.50; blocks 0x1240=0.50
"""

MAP = """\
 vodka

 Timestamp is 6770abcd (Tue Dec 29 10:00:00 2026)

 Preferred load address is 0000000140000000

 Start         Length     Name                   Class
 0001:00000000 00100000H .text$mn                CODE
 0002:00000000 00010000H .rdata                  DATA

  Address         Publics by Value              Rva+Base               Lib:Object

 0000:00000000       __guard_flags              0000000000000000     <absolute>
 0001:00000200       _ZN8larp_gpu4list9translate17h0123456789abcdefE 0000000140001200 f   vodka.o
 0001:00001000       _ZN8larp_gpu4host21_$LT$impl$u20$Foo$GT$4send17hfedcba9876543210E 0000000140002000 f   vodka.o
 0002:00000000       _ZN4data17h0000000000000000E 0000000140101000     vodka.o

 entry point at        0001:00000000

 Static symbols

 0001:00001008       _ZN8larp_gpu4host5inner17h1111111111111111E 0000000140002008 f   vodka.o
"""


class CpuSamples(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.log = Path(self.dir.name) / "vannum-measure.log"
        self.log.write_text(LOG, encoding="utf-8")
        self.zip = Path(self.dir.name) / "vodka-symbols.zip"
        with zipfile.ZipFile(self.zip, "w") as z:
            z.writestr("vodka.map", MAP)

    def tearDown(self):
        self.dir.cleanup()

    def test_sums_the_kind_lines(self):
        kinds, image, intervals = cpu_samples.read_log(self.log)
        self.assertEqual(intervals, 3)
        self.assertEqual(image["timestamp"], "6770abcd")
        self.assertAlmostEqual(kinds["larp-list-#"]["total"], 16.0)
        self.assertAlmostEqual(kinds["larp-list-#"]["since"], 16.0)
        self.assertAlmostEqual(kinds["larp-list-#"]["own"], 14.0)
        self.assertAlmostEqual(kinds["larp-list-#"]["blocks"][0x2000], 10.0)
        self.assertAlmostEqual(kinds["unnamed (title, driver)"]["modules"]["ntdll.dll[syscall]"], 10.0)
        kinds, _, intervals = cpu_samples.read_log(self.log, end_min=1)
        self.assertEqual(intervals, 2)
        self.assertAlmostEqual(kinds["larp-list-#"]["total"], 6.0)
        self.assertAlmostEqual(kinds["larp-list-#"]["since"], 6.0)
        self.assertNotIn(0x2000, kinds["larp-list-#"]["blocks"])
        # From minute 1: the blocks since the start less those said before it.
        kinds, _, intervals = cpu_samples.read_log(self.log, start_min=1)
        self.assertEqual(intervals, 1)
        self.assertEqual(dict(kinds["larp-list-#"]["blocks"]), {0x2000: 10.0})
        self.assertAlmostEqual(kinds["larp-list-#"]["since"], 10.0)
        self.assertAlmostEqual(kinds["unnamed (title, driver)"]["since"], 0.0)

    def test_map_and_names(self):
        rvas, names, stamp = cpu_samples.read_map(cpu_samples.map_text(str(self.zip)))
        self.assertEqual(stamp, "6770abcd")
        self.assertEqual(rvas, [0x1200, 0x2000, 0x2008])  # not the absolute or the data symbol
        self.assertEqual(cpu_samples.function_of(rvas, names, 0x1230), names[0])
        self.assertEqual(cpu_samples.function_of(rvas, names, 0x2004), names[1])
        self.assertIsNone(cpu_samples.function_of(rvas, names, 0x100))
        self.assertEqual(cpu_samples.demangle_legacy(names[0]), "larp_gpu::list::translate")
        self.assertEqual(cpu_samples.demangle_legacy(names[1]), "larp_gpu::host::<impl Foo>::send")
        self.assertEqual(cpu_samples.demangle_legacy("?foo@@YAXXZ"), "?foo@@YAXXZ")

    def test_report_names_functions_by_kind(self):
        kinds, _, _ = cpu_samples.read_log(self.log)
        out = io.StringIO()
        cpu_samples.report(kinds, cpu_samples.read_map(cpu_samples.map_text(str(self.zip))), out=out)
        text = out.getvalue()
        self.assertIn("== all thread kinds: 100.0% of the sampled cycles", text)
        self.assertIn("== larp-list-#: 53.3% of the sampled cycles", text)
        self.assertIn("modules: vodka.exe 87.5%, amdxc64.dll 12.5%", text)
        # 0x2010 is in the static `inner` (from 0x2008), 0x2000 in `send`.
        self.assertIn(" 62.50%  33.33%  larp_gpu::host::<impl Foo>::send", text)
        self.assertIn(" 18.75%  10.00%  larp_gpu::list::translate", text)
        self.assertIn("  6.25%   3.33%  larp_gpu::host::inner", text)
        self.assertIn("== unnamed (title, driver): 46.7%", text)
        self.assertIn("modules: ntdll.dll[syscall] 71.4%, larp-image-0123456789abcdef.dll 25.0%, vodka.exe 3.6%", text)
        self.assertIn("busy code (29% of its samples, system calls left out): larp-image-0123456789abcdef.dll 87.5%, vodka.exe 12.5%",
                      text)
        self.assertIn("vodka.exe 87.5% of the kind; its functions (share of the kind, of all; the blocks listed hold 100% of it)", text)
        out = io.StringIO()
        cpu_samples.report(kinds, None, out=out)
        self.assertIn("vodka.exe+0x2000", out.getvalue())

    def test_main_runs(self):
        out = io.StringIO()
        from contextlib import redirect_stdout
        with redirect_stdout(out):
            cpu_samples.main([str(self.log), "--symbols", str(self.zip), "--kind", "larp-list"])
        self.assertIn("vodka.exe at 0x7ff600000000, timestamp 6770abcd; 3 kind lines summed", out.getvalue())
        self.assertIn("== larp-list-#", out.getvalue())
        self.assertNotIn("== unnamed", out.getvalue())


if __name__ == "__main__":
    unittest.main()
