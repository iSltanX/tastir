"""The simulation report is generated from the simulation's own output, and says it is simulation."""
import json
import unittest
from pathlib import Path

from r1 import simreport

R1 = Path(__file__).resolve().parents[1]


@unittest.skipUnless(simreport.SRC.exists(), "no simulation output yet (python -m r1.simulate)")
class SimulationReport(unittest.TestCase):
    def test_report_is_current(self):
        d = json.loads(simreport.SRC.read_text(encoding="utf-8"))
        self.assertEqual(simreport.OUT.read_text(encoding="utf-8"), simreport.text(d))

    def test_labelled_simulation(self):
        d = json.loads(simreport.SRC.read_text(encoding="utf-8"))
        self.assertIs(d["simulation"], True)
        self.assertIn("SIMULATION", d["label"])
        self.assertIn("محاكاة بمراقبين اصطناعيين، لا بيانات بشرية", simreport.OUT.read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
