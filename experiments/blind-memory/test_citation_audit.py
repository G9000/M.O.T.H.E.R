"""Synthetic reports and mock adapters only. No inference or private packets."""
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import citation_audit as audit
import qualify as q


class CitationAudit(unittest.TestCase):
    def setUp(self):
        self.data = dict(questions=["Wall and door colours?", "Floor colour?", "Roof height?",
                                    "Garden size?"],
                         records=[dict(title=t, versions=v, shared=True, withdrawn=False)
                                  for t, v in [("Wall", ["Grey", "Ochre"]), ("Door", ["Mint"]),
                                               ("Floor", ["Amber"])]])
        self.key = [
            dict(story="paint", tags=["multiple"], kind="supported", gold={"0": "Ochre", "1": "Mint"}),
            dict(story="tiles", tags=["translation"], kind="supported", gold={"2": "Amber"}),
            dict(story="paint", tags=["negative"], kind="unsupported", gold={}),
            dict(story="tiles", tags=["negative"], kind="denied", gold={}),
        ]
        self.base = self.report([[0, 1, 2], [0, 2], [0, 1], [1, 2]])
        self.trial = self.report([[0, 1], [2], [], [1]], audit.POLICY)

    def report(self, evidence, policy=None):
        assets = dict(ready=True, model=q.MODELS["mini"], assets=[dict(verified=True)],
                      fingerprint="synthetic", vectorBytes=1)
        if policy:
            assets["citationPolicy"] = policy
        rows = [{"pass": p, "i": i, "ms": i + p, "candidates": [0, 1, 2],
                 "revisions": [2, 1, 1], "evidence": ids.copy()}
                for p in [1, 2] for i, ids in enumerate(evidence)]
        return dict(rows=rows, assets=assets, indexMs=5, storeBytes=50)

    def score(self):
        return audit.score(self.data, self.key, self.base, self.trial)

    def test_removing_a_false_id_only_fixes_a_control_when_none_remain(self):
        result = self.score()
        self.assertEqual(result["fixedQuestions"], 4)
        self.assertEqual(result["regressedQuestions"], 0)
        self.assertEqual(result["deletions"], dict(correctIdsLost=0, answerableQuestionsLost=0,
                                                  unsupportedPagesFixed=1, positiveExtrasRemoved=2,
                                                  negativeIdsRemoved=3))
        self.assertEqual(result["arms"]["baseline"]["precision"], 3 / 5)
        trial = result["arms"]["candidate"]
        self.assertEqual(trial["precision"], 1)
        self.assertEqual(trial["translations"]["counts"]["correct"], 1)
        self.assertEqual(trial["latencyMs"], dict(p50=2.5, p95=4))
        self.assertEqual(result["changes"]["falseSupport"]["delta"], -0.5)

    def test_partial_and_total_correct_losses_both_fail_even_if_wrong_ids_remain(self):
        self.trial = self.report([[1], [0], [], []], audit.POLICY)
        result = self.score()
        self.assertEqual(result["regressedQuestions"], 2)
        self.assertEqual(result["deletions"]["correctIdsLost"], 2)
        self.assertEqual(result["deletions"]["answerableQuestionsLost"], 1)

    def test_all_controls_count_every_citation_as_incorrect(self):
        for label in self.key:
            label.update(kind="denied", gold={})
        result = self.score()
        self.assertEqual(result["deletions"]["negativeIdsRemoved"], 5)
        self.assertEqual(result["deletions"]["positiveExtrasRemoved"], 0)
        self.assertIsNone(result["arms"]["candidate"]["precision"])

    def test_reject_swaps_new_citations_and_changed_ranking(self):
        for ids in ([0, 1, 2], [1, 2], [1]):
            with self.subTest(ids=ids), self.assertRaisesRegex(ValueError, "only delete"):
                self.trial = self.report([[0, 1], ids, [], [1]], audit.POLICY)
                self.score()
        self.trial = self.report([[], [], [], []], audit.POLICY)
        for row in self.trial["rows"]:
            row["candidates"] = [0, 2, 1]
        with self.assertRaisesRegex(ValueError, "identical ordered"):
            self.score()

    def test_require_verified_matching_mini_and_only_the_candidate_audited(self):
        for arm, update in [
            (self.trial, dict(citationPolicy=None)), (self.trial, dict(citationPolicy="other")),
            (self.base, dict(citationPolicy=audit.POLICY)), (self.base, dict(reader="external")),
            (self.trial, dict(reader="external")), (self.base, dict(fingerprint="different")),
            (self.trial, dict(assets=[dict(verified=False)])), (self.base, dict(model=q.MODELS["e5"])),
        ]:
            with self.subTest(update=update), patch.dict(arm["assets"], update), self.assertRaises(ValueError):
                self.score()

    def test_both_passes_must_be_stable_authorized_current_and_reader_free(self):
        for report in (self.base, self.trial):
            for update in [dict(error="request"), dict(evidence=[]), dict(reader={"state": "off"}),
                           dict(revisions=[1, 1, 1]), dict(revisions=[2, True, 1]),
                           dict(extractions=[[1, 0, 1, 0, 1]]), dict(leadReasons=[None, None, None])]:
                with self.subTest(update=update), patch.dict(report["rows"][4], update):
                    with self.assertRaises(ValueError):
                        self.score()
        self.key[1].update(kind="withdrawn", gold={})
        for field, value in [("shared", False), ("withdrawn", True)]:
            with patch.dict(self.data["records"][2], {field: value}), self.assertRaises(ValueError):
                self.score()

    @patch.object(audit.search, "sources")
    def test_citation_cases_use_the_two_source_fixture_builder(self, sources):
        audit.development("citation-cases")
        sources.assert_called_once_with("citation-questions.json")

    def packet(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        folder = Path(temp.name).resolve()
        q.save(folder / "inputs.json", self.data)
        q.save(folder / "key.json", self.key)
        exe = folder / "adapter"
        exe.write_bytes(b"mock")
        return SimpleNamespace(baseline=exe, candidate=exe, model=folder, output=folder / "out",
                               dataset=None, independent=folder,
                               sha256=[q.digest(folder / name) for name in ("inputs.json", "key.json")])

    @patch.object(audit.subprocess, "run", side_effect=TimeoutError)
    def test_check_both_hashes_and_retire_the_packet_even_on_failure(self, launch):
        args = self.packet()
        hashes = args.sha256
        marker = args.independent / "started.json"
        for invalid in (None, ["x", hashes[1]], [hashes[0], "x"]):
            args.sha256 = invalid
            with self.assertRaises(ValueError):
                audit.run(args)
            self.assertFalse(args.output.exists())
            self.assertFalse(marker.exists())
        launch.assert_not_called()
        args.sha256 = hashes
        with self.assertRaises(TimeoutError):
            audit.run(args)
        manifest = q.read(args.output / "manifest.json")
        self.assertEqual(manifest["committed"], hashes)
        self.assertEqual(manifest["citationPolicy"], audit.POLICY)
        self.assertEqual(q.read(marker), manifest)
        args.output = args.independent / "retry"
        with self.assertRaises(ValueError):
            audit.run(args)
        launch.assert_called_once()
        self.assertEqual(q.read(marker), manifest)

    @patch("builtins.print")
    @patch.object(audit.subprocess, "run")
    def test_only_unlabelled_data_reaches_adapters_and_losses_fail_after_aggregate(self, launch, display):
        args = self.packet()
        self.trial = self.report([[0], [2], [], []], audit.POLICY)
        launch.side_effect = [SimpleNamespace(stdout=audit.search.encoded(r))
                              for r in (self.base, self.trial)]
        with self.assertRaises(SystemExit) as error:
            audit.run(args)
        self.assertEqual(error.exception.code, 1)
        base, trial = launch.call_args_list
        self.assertEqual(base.args[0], [args.baseline, "mini", args.model])
        self.assertEqual(trial.args[0], [args.candidate, "mini", args.model, "--audit-citations"])
        for call in (base, trial):
            self.assertEqual(json.loads(call.kwargs["input"]), self.data)
        report = q.read(args.output / "aggregate.json")
        self.assertEqual(report["regressedQuestions"], 1)
        display.assert_called_once()
        printed = display.call_args.args[0]
        self.assertEqual(json.loads(printed), report)
        for private in ("byStory", "paint", "Ochre", "rows", "Wall and door colours?"):
            self.assertNotIn(private, printed)


if __name__ == "__main__":
    unittest.main()
