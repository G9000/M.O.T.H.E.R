"""Synthetic adapter reports only. No local inference or independent packets."""
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import fixed_candidates as fixed
import qualify as q


class FixedCandidates(unittest.TestCase):
    def setUp(self):
        self.data = dict(questions=["Floor colour?", "Door material?", "Window count?", "Size?"],
                         records=[dict(title=title, versions=versions, shared=True, withdrawn=False)
                                  for title, versions in [("Floor", ["Grey", "Ochre"]),
                                                          ("Door", ["Oak"]), ("Window", ["Two"])]])
        self.key = [dict(story=story, tags=["translation"], kind="supported", gold={str(i): answer})
                    for i, (story, answer) in enumerate([("floor", "Ochre"), ("door", "Oak"),
                                                         ("window", "Two")])]
        self.key.append(dict(story="window", tags=["negative"], kind="unsupported", gold={}))
        self.base = self.report([[], [], [], []])
        self.trial = self.report([[0], [], [], []], fixed.PROFILE)

    def report(self, evidence, reader=None):
        assets = dict(ready=True, model=q.MODELS["mini"], assets=[dict(verified=True)],
                      fingerprint="synthetic", vectorBytes=1, reader=reader)
        rows = [{"pass": p, "i": i, "ms": i + 1, "candidates": [0, 1], "revisions": [2, 1],
                 "evidence": selected.copy()} for p in [1, 2] for i, selected in enumerate(evidence)]
        if reader:
            for row in rows:
                old = self.base["rows"][row["i"]]["evidence"]
                row["extractions"] = [[j, 0, 1, 0, 1] for j in row["evidence"] if j not in old]
                for span in row["extractions"]:
                    span[2] = span[4] = len(self.data["records"][span[0]]["versions"][-1].encode())
        return dict(rows=rows, assets=assets, indexMs=5, storeBytes=30)

    def score(self):
        return fixed.score(self.data, self.key, self.base, self.trial)

    def test_gain_and_misses_are_counted_once_and_separated_by_rank(self):
        report = self.score()
        self.assertEqual(report["fixedQuestions"], 4)
        self.assertEqual(report["translated"], dict(questions=3, gainedSources=1, lostSources=0,
                                                  outsideTopFive=1, retrievedButUncited=1,
                                                  regressedQuestions=0))
        trial = report["arms"]["candidate"]
        self.assertEqual(trial["translations"]["precision"], 1)
        self.assertEqual(trial["translations"]["outcomes"],
                         {"supported": 1, "outsideTopFive": 1, "unspecified": 1})
        self.assertEqual(trial["latencyMs"], {"p50": 2.5, "p95": 4})

    def test_correct_source_with_unrelated_span_is_a_regression(self):
        self.data["records"][0]["versions"][-1] = "Door café. Floor Ochre."
        for i in (0, 4):
            self.trial["rows"][i]["extractions"] = [[0, 0, 24, 5, 10]]
        report = self.score()
        self.assertEqual(report["regressedQuestions"], 1)
        self.assertEqual(report["extractions"]["spanOverlapsAnswer"], 0)
        self.assertEqual(report["extractions"]["sentenceContainsAnswer"], 1)
        self.trial["rows"][4]["extractions"] = []
        with self.assertRaises(ValueError):
            self.score()

    def test_exact_order_required_even_if_evidence_is_equal(self):
        for row in self.trial["rows"]:
            row["candidates"].reverse()
            row["revisions"].reverse()
        with self.assertRaisesRegex(ValueError, "identical ordered"):
            self.score()

    def test_both_passes_must_have_current_granted_revisions_and_stable_evidence(self):
        for update in [dict(revisions=[1, 1]), dict(revisions=[2, True]),
                       dict(evidence=[]), dict(error="request")]:
            with self.subTest(update=update), self.assertRaises(ValueError):
                self.trial = self.report([[0], [], [], []], fixed.PROFILE)
                self.trial["rows"][4].update(update)
                self.score()
        self.trial = self.report([[0], [], [], []], fixed.PROFILE)
        self.key[1].update(kind="denied", gold={})
        for shared, withdrawn in [(False, False), (True, True)]:
            self.data["records"][1].update(shared=shared, withdrawn=withdrawn)
            with self.assertRaises(ValueError):
                self.score()

    def test_reject_wrong_model_or_reader(self):
        for update in [dict(reader=None), dict(reader="wrong"), dict(fingerprint="different"),
                       dict(ready=False), dict(assets=[dict(verified=False)])]:
            with self.subTest(update=update), self.assertRaises(ValueError):
                self.trial = self.report([[0], [], [], []], fixed.PROFILE)
                self.trial["assets"].update(update)
                self.score()
        self.base = self.report([[], [], [], []], fixed.PROFILE)
        self.trial = self.report([[0], [], [], []], fixed.PROFILE)
        with self.assertRaises(ValueError):
            self.score()

    def test_no_answerable_questions_and_extra_false_support(self):
        for label in self.key:
            label.update(kind="denied", gold={})
        self.base = self.report([[0], [], [], []])
        self.trial = self.report([[0, 1], [], [], [1]], fixed.PROFILE)
        report = self.score()
        self.assertEqual(report["translated"]["questions"], 0)
        self.assertEqual(report["regressedQuestions"], 2)
        self.assertEqual(report["arms"]["candidate"]["counts"]["unsupportedSelected"], 3)
        self.assertIsNone(report["arms"]["candidate"]["precision"])

    @patch.object(fixed.subprocess, "run")
    def test_fresh_trial_rejects_a_changed_packet_or_previous_attempt_before_launch(self, launch):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp).resolve()
            q.save(folder / "inputs.json", self.data)
            q.save(folder / "key.json", self.key)
            exe = folder / "adapter"
            exe.write_bytes(b"mock")
            args = SimpleNamespace(baseline=exe, candidate=exe, model=folder, output=folder / "out",
                                   reader=folder, dataset=None, independent=folder, sha256=["x", "y"])
            with self.assertRaises(ValueError):
                fixed.run(args)
            args.sha256 = [q.digest(folder / name) for name in ("inputs.json", "key.json")]
            q.save(folder / "started.json", {})
            with self.assertRaises(ValueError):
                fixed.run(args)
            launch.assert_not_called()
            self.assertFalse(args.output.exists())

    @patch("builtins.print")
    @patch.object(fixed.subprocess, "run")
    def test_same_build_stdin_is_unlabelled_and_regressions_fail_after_reporting(self, launch, display):
        self.base = self.report([[0], [1], [], []])
        self.trial = self.report([[0], [], [], []], fixed.PROFILE)
        launch.side_effect = [SimpleNamespace(stdout=fixed.search.encoded(report))
                              for report in (self.base, self.trial)]
        with tempfile.TemporaryDirectory() as tmp, patch.object(fixed, "development",
                                                               return_value=(self.data, self.key)):
            folder = Path(tmp).resolve()
            exe = folder / "adapter"
            exe.write_bytes(b"mock")
            args = SimpleNamespace(baseline=exe, candidate=exe, model=folder, output=folder / "out",
                                   reader=folder, dataset="translated", independent=None, sha256=None)
            with self.assertRaises(SystemExit) as error:
                fixed.run(args)
            self.assertEqual(error.exception.code, 1)
            base, trial = launch.call_args_list
            self.assertEqual(base.args[0], [exe, "mini", folder])
            self.assertEqual(trial.args[0], base.args[0] + ["--fixed-reader", folder])
            for call in (base, trial):
                self.assertEqual(json.loads(call.kwargs["input"]), self.data)
            report = q.read(args.output / "aggregate.json")
            self.assertEqual(report, json.loads(display.call_args.args[0]))
            self.assertEqual(report["regressedQuestions"], 1)
            self.assertEqual(report["translated"]["lostSources"], 1)
            self.assertEqual(report["translated"]["regressedQuestions"], 1)
            self.assertNotIn("byStory", report["changes"]["evidence_recall"])


if __name__ == "__main__":
    unittest.main()
