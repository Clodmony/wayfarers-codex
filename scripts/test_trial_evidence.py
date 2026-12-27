from pathlib import Path
import runpy
import unittest

audit = runpy.run_path(str(Path(__file__).with_name("trial-evidence.py")))["audit"]


class TrialEvidence(unittest.TestCase):
    def setUp(self):
        self.lines = []
        self.report = {"finished": True, "cases": []}
        for x, label in enumerate(["control-a", "edge-b", "control-c"]):
            self.lines.append(f"{label} trial={x},0,8,{x},5,3")
            samples = []
            for i in range(80):
                step = max(0, min(i - 30, 10))
                in_air = 0 < step < 10
                at = [x, step / 2, 8 - step / 2]
                body = dict(grounded=not in_air, falling=in_air, touching=not in_air,
                            standing=not in_air, sliding_surface=False, normal=[0, 0, 1])
                contact = dict(heights=[at[2]], state={"known": True}, mounted=False,
                               controller=body, frame_number=i)
                samples.append(dict(at=at, hp=100, block="m10_00_00_00", frame="A",
                                    keys=[int(i == 30), 0], camera=[0, -1], contacts=contact))
            t = {"from": [x, 0, 8], "to": [x, 5, 3], "protected": True,
                 "outcome": "crossed", "max_hp": 100, "hp_lost": 0,
                 "clamped": False, "samples": samples}
            self.report["cases"].append({"label": label, "trial": t})
        self.trial = self.report["cases"][1]["trial"]

    def test_each_scan_trial_checks_its_loaded_block(self):
        self.lines[1] += " block=m31_20_00_00 drive=only steer=align"
        self.assertFalse(audit(self.lines, self.report)["confirmed"])
        for sample in self.trial["samples"]:
            sample["block"] = "m31_20_00_00"
        self.assertEqual(audit(self.lines, self.report)["confirmed"]["edge-b"],
                         ([1, 0, 8], [1, 5, 3]))
        self.trial["samples"][-1]["block"] = "m31_17_00_00"
        self.assertFalse(audit(self.lines, self.report)["confirmed"])
        self.lines[1] += " block=m31_17_00_00"
        with self.assertRaises(ValueError):
            audit(self.lines, self.report)

    def test_controls_are_mandatory(self):
        self.assertEqual(list(audit(self.lines, self.report)["confirmed"]), ["edge-b"])
        for index in (0, 2):
            t = self.report["cases"][index]["trial"]
            t["outcome"] = "timeout"
            self.assertFalse(audit(self.lines, self.report)["confirmed"])
            t["outcome"] = "crossed"
        with self.assertRaises(ValueError):
            audit(self.lines[::-1], self.report)

    def test_rounded_centres_never_overrule_an_observed_damage_margin(self):
        self.lines[1]="edge-b trial=1,0,18,1,5,3"
        self.trial["from"][2]=18
        for sample in self.trial["samples"]:
            z = 18 - 3 * sample["at"][1]
            sample["at"][2] = z
            sample["contacts"]["heights"] = [z]
        self.assertEqual(audit(self.lines, self.report)["reasons"]["edge-b"],
                         "inside the damage margin")
        for sample in self.trial["samples"]:
            if sample["at"][2] == 18:
                sample["at"][2] = 17.7
                sample["contacts"]["heights"] = [17.7]
        self.assertIn("edge-b", audit(self.lines, self.report)["confirmed"])

    def test_multi_step_or_jump_cannot_confirm_a_direct_descent(self):
        for extra in (" then=1,5,3", " jump=1", " trial=1,0,8,1,5,3"):
            with self.assertRaises(ValueError):
                audit([self.lines[0], self.lines[1] + extra, self.lines[2]], self.report)
        self.trial["checkpoints"] = [31]
        self.assertFalse(audit(self.lines, self.report)["confirmed"])
        self.trial["checkpoints"] = []
        self.trial["legs"] = [{"from": [1, 0, 8], "to": [1, 5, 3], "jump_at": 1}]
        self.assertFalse(audit(self.lines, self.report)["confirmed"])

    def test_supported_slope_is_a_walk_without_a_drop_cue(self):
        for i, s in enumerate(self.trial["samples"]):
            step = max(0, min(i - 30, 35)) / 7
            s["at"] = [1, step, 8 - step]
            s["contacts"]["heights"] = [8 - step] * 5
            s["contacts"]["controller"].update(
                grounded=True, standing=True, touching=True, falling=False)
        result = audit(self.lines, self.report)
        self.assertEqual(list(result["slopes"]), ["edge-b"])
        self.assertFalse(result["confirmed"])
        self.trial["samples"][42]["contacts"]["heights"][1] = None
        self.assertFalse(audit(self.lines, self.report)["slopes"])

    def test_one_airborne_frame_is_not_a_descent(self):
        for i, sample in enumerate(self.trial["samples"]):
            sample["contacts"]["controller"]["falling"] = i == 31
        self.assertFalse(audit(self.lines, self.report)["confirmed"])

    def test_an_endpoint_alone_never_proves_a_crossing(self):
        for key, value in (("hp_lost", 10), ("protected", False), ("clamped", True),
                           ("from", [2, 0, 8]), ("outcome", "no movement")):
            old, self.trial[key] = self.trial[key], value
            self.assertFalse(audit(self.lines, self.report)["confirmed"])
            self.trial[key] = old
        s = self.trial["samples"]
        for i, key, value in [(30, "keys", [0, 0]), (40, "hp", 0), (40, "at", [3, 0, 0]),
                              (50, "frame", "B"), (30, "camera", None), (30, "jump", True)]:
            s[i][key], old = value, s[i].get(key)
            self.assertFalse(audit(self.lines, self.report)["confirmed"])
            s[i][key] = old
        for sample in s:
            sample["contacts"]["controller"]["falling"] = False
        self.assertFalse(audit(self.lines, self.report)["confirmed"])


if __name__ == "__main__":
    unittest.main()
