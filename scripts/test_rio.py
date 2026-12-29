"""Compare every shipped offline trace field and native register with the canonical simulator."""
import json
from pathlib import Path
import sys
import tomllib
import unittest

PROJECT = Path(__file__).resolve().parents[1]/"examples/projects/rio-claro"
sys.path.insert(0, str(PROJECT))
import rio_claro_sim as sim


class Replay(unittest.TestCase):
    def test_all_samples(self):
        playback = json.loads((PROJECT/"traces.json").read_text())
        for case in sim.CASES:
            for second in range(181):
                values = {key: playback[case][key][second] if key in playback[case] else value
                          for key, value in sim.INIT.items()}
                expected = sim.frame(case, second)
                self.assertEqual(values, expected)
                self.assertEqual(sim.encode(values), sim.encode(expected))

    def test_all_mappings(self):
        tags = tomllib.loads((PROJECT/"project.toml").read_text())["tags"]
        self.assertEqual(len(tags),139)
        for tag,point in zip(tags,sim.REMOTE,strict=True):
            self.assertEqual(tag["address"],f"1/holding/{point['offset']}:u16")
            self.assertEqual(tag["path"],"rio/"+point["id"].replace(".","_"))
            self.assertEqual(point["access"],"read")


if __name__=="__main__":
    unittest.main()
