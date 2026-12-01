"""Regression fixture from the observed libwayland dynamic bind syntax."""
from pathlib import Path
import sys
import unittest
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"nested-output-lab"))
from seat_evidence import seat_identity

TRACE = """[1.000] wl_registry@2.global(4, "wl_seat", 1)
[1.001]  -> wl_registry@2.bind(4, "wl_seat", 1, new id [unknown]@7)
[1.002] wl_seat@7.capabilities(3)
[1.003]  -> wl_seat@7.get_pointer(new id wl_pointer@3)
[1.004]  -> wl_seat@7.get_keyboard(new id wl_keyboard@8)
"""

class SeatIdentityTests(unittest.TestCase):
    def test_dynamic_and_typed_bind(self):
        self.assertEqual(seat_identity(TRACE),4)
        self.assertEqual(seat_identity(TRACE.replace("[unknown]@7","wl_seat#7")),4)

    def test_mismatched_global_version_capability_and_device_seat(self):
        for changed in (TRACE.replace("bind(4,","bind(5,"),
                        TRACE.replace('bind(4, "wl_seat", 1','bind(4, "wl_seat", 2'),
                        TRACE.replace("capabilities(3)","capabilities(1)"),
                        TRACE.replace("wl_seat@7.get_keyboard","wl_seat@9.get_keyboard"),
                        TRACE.replace("[unknown]@7","wl_pointer@7"),
                        TRACE.replace("capabilities(3)","capabilities(3)\n[1.003] wl_seat@7.capabilities(3)"),
                        TRACE+TRACE):
            with self.subTest(trace=changed),self.assertRaises(ValueError):
                seat_identity(changed)

if __name__=="__main__":
    unittest.main()
