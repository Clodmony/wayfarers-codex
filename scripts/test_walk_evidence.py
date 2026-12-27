import json
from pathlib import Path
import runpy
import tempfile
import unittest

audit = runpy.run_path(str(Path(__file__).with_name("walk-evidence.py")))


class Evidence(unittest.TestCase):
    def setUp(self):
        self.at = [31.3, 20.5, 88.1]
        self.point = dict(held=False, passed=True, at=self.at, found=self.at)
        self.sample = dict(index=0, frames=89, frame="b", block="b", retry=False,
                           uncertain=False, actual=self.at, hp_lost=None,
                           contacts=dict(mounted=False, heights=[88.1] * 5,
                                         state=dict(known=True), frame_number=95))

    def test_original_observation_is_required(self):
        classify = audit["classify"]
        self.assertEqual(classify(self.point, [], 0.18), "no first observation")
        self.assertEqual(classify(self.point, [self.sample], 0.18), "contact")
        retry = self.sample | {"retry": True}
        self.assertEqual(classify(self.point, [self.sample, retry], 0.18), "retried")
        for override in (dict(uncertain=True), dict(hp_lost=1), dict(frames=1),
                         dict(actual=[31.3, 20.5, 78.1])):
            self.assertNotEqual(classify(self.point, [self.sample | override], 0.18), "contact")
        for override in (dict(mounted=True), dict(state=dict(known=False)),
                         dict(heights=[88.1] * 4 + [None]), dict(heights=[99.] * 5)):
            probe = self.sample | {"contacts": self.sample["contacts"] | override}
            self.assertNotEqual(classify(self.point, [probe], 0.18), "contact")

    def test_controller_evidence_needs_two_consistent_grounded_frames(self):
        status = audit["controller_status"]
        self.assertEqual(status([self.sample], 0.18), "rays only")
        body = dict(hit_material=20, material_param=5, standing=True, touching=True,
                    grounded=True, falling=False, sliding_surface=False,
                    no_fall_damage=False, normal=[0, 0, 1], hit=[0.25, 1.8])
        def frame(n, **changes):
            obs = self.sample["contacts"] | dict(frame_number=n, controller=body | changes)
            return self.sample | dict(frames=n, contacts=obs, chunk=[0., 0., 0.])
        first, last = frame(75), frame(89)
        self.assertEqual(status([last], 0.18), "no settled pair")
        self.assertEqual(status([last, last], 0.18), "repeated frame")
        self.assertEqual(status([first, last], 0.18), "settled")
        for change in (dict(hit_material=7), dict(no_fall_damage=True), dict(falling=True),
                       dict(standing=False), dict(sliding_surface=True), dict(hit=[0., 0.]),
                       dict(normal=[0., 0., -1.]), dict(normal=[None, 0., 1.])):
            self.assertNotEqual(status([first, frame(89, **change)], 0.18), "settled")
        for change in (dict(frame="other"), dict(uncertain=True), dict(actual=[0.,0.,0.])):
            self.assertNotEqual(status([first, last | change], 0.18), "settled")

    def test_two_faces_of_one_body_cannot_choose_a_material(self):
        import struct
        row = dict(actual=self.at, block="b", outcome="contact", heights=[88.1]*5,
                   controller_status="settled", controller=dict(
                       hit_material=4, material_param=6, normal=[0., 0., 1.]))
        face = dict(member="a", body=1, part="floor", up=1., material=4, height=88.1)
        stack = [face, face | dict(material=6, up=.9)]
        points = audit["footprint"](row)
        data = {("b", struct.pack("<3f", *p)): {"Low": stack} for p in points}
        audit["compare"](row, data, .02)
        self.assertEqual(row["comparison"], "multiple")
        a,b = row["matches"]["Low"]
        self.assertTrue(a["material_matches_hit"])
        self.assertFalse(a["material_matches_param"])
        self.assertAlmostEqual(b["up_error"], .1)
        self.assertTrue(b["material_matches_param"])
        self.assertNotIn("up_error", face)
        data[("b", struct.pack("<3f", *points[1]))] = {"Low": [face | dict(body=8)]}
        audit["compare"](row, data, .02)
        self.assertEqual(row["comparison"], "no agreement")

    def test_layer_and_frame_ambiguity_survives_serialization(self):
        case = dict(label="example", points=[self.point], probes=[self.sample])
        row, = audit["observations"](dict(cases=[case]), 0.18)
        # serde_json::Value prints promoted f32 coordinates.
        entry = dict(block="b", point=[31.299999237060547,20.5,88.0999984741211],
                     hits=[dict(up=1., height=88.15, member="a", body=1, part="floor"),
                           dict(up=-1., height=88.1)])
        with tempfile.TemporaryDirectory() as tmp:
            log = Path(tmp) / "pilot.log"
            log.write_text("".join("CONTACT " + json.dumps(entry | dict(layer=layer, point=point)) + "\n"
                                   for layer in ["nav", "High", "AssetLow"]
                                   for point in audit["footprint"](row)))
            data = audit["columns"](log)
        audit["compare"](row, data, 0.18)
        self.assertEqual(row["comparison"], "multiple")
        self.assertEqual(set(row["matches"]), {"High", "AssetLow"})
        list(data.values())[-1]["High"][0]["body"] = 2
        audit["compare"](row, data, 0.18)
        self.assertEqual(row["comparison"], "single")
        self.assertEqual(set(row["matches"]), {"AssetLow"})
        audit["compare"](row, data, 0.01)
        self.assertEqual(row["comparison"], "no agreement")
        row["block"] = "other"
        audit["compare"](row, data, 0.18)
        self.assertEqual(row["comparison"], "outside pilot")


if __name__ == "__main__":
    unittest.main()
