"""Offline checks for the retrieval comparison. Never launch a model."""
import json
from pathlib import Path
from types import SimpleNamespace
import tempfile
import unittest
from unittest.mock import patch

import compare_search as comparison
import qualify as q


class Comparison(unittest.TestCase):
    def test_each_named_development_set_runs_with_the_same_input_contract(self):
        for flag, (stem, _) in comparison.STORIES.items():
            with self.subTest(flag=flag):
                data, key = comparison.sources(f"{stem}-questions.json")
                self.assertEqual(set(data), {"records", "questions"})
                self.assertEqual(len(data["records"]), 84)
                self.assertEqual(len(data["questions"]), len(key))
                self.assertEqual(sum(not row["gold"] for row in key), 24)
                self.assertEqual(sum(len(row["gold"]) == 2 for row in key), 12)

    def test_compound_questions_keep_independent_sources_and_negative_controls(self):
        data, key = comparison.sources("compound-questions.json")
        self.assertEqual(set(data), {"records", "questions"})
        self.assertEqual((len(data["records"]), len(key)), (84, 72))
        self.assertTrue(set(data["questions"]).isdisjoint(comparison.sources()[0]["questions"]))
        for story in {q["story"] for q in key}:
            rows = [q for q in key if q["story"] == story]
            single = [q["gold"] for q in rows if "local" in q["tags"]]
            both, = [q["gold"] for q in rows if "multiple" in q["tags"]]
            self.assertEqual(both, single[0] | single[1])
            self.assertEqual(len(both), 2)
            self.assertEqual(sum(not q["gold"] for q in rows), 2)

    def test_translations_ask_about_the_same_sources_as_the_local_questions(self):
        data, key = comparison.sources("translated-questions.json")
        self.assertEqual((len(data["records"]), len(key)), (84, 96))
        self.assertEqual(set(data), {"questions", "records"})
        for story in {q["story"] for q in key}:
            labels = [q for q in key if q["story"] == story]
            local = [q["gold"] for q in labels if "local" in q["tags"]]
            other = [q["gold"] for q in labels if "translation" in q["tags"]]
            self.assertEqual([len(local), len(other)], [2, 3])
            self.assertTrue(all(gold in local for gold in other))
            self.assertTrue(all(gold in other for gold in local))
            self.assertEqual(sum(not q["gold"] for q in labels), 2)

    def test_translation_diagnostics_separate_rank_from_screening(self):
        rows = [dict(candidates=[1, 2], evidence=[1], leadReasons=[None, "name_only"])] * 4
        key = [dict(tags=["translation"], gold={i: "answer"}) for i in ("1", "2", "3")]
        key.append(dict(tags=["local"], gold={"1": "answer"}))
        detail = comparison.translation_breakdown(rows, key)
        self.assertEqual(detail["required"], 3)
        self.assertEqual(detail["ranks"], {"1": 1, "2": 1})
        self.assertEqual(detail["outcomes"], {"supported": 1, "name_only": 1, "outsideTopFive": 1})
        with self.assertRaises(ValueError):
            comparison.translation_breakdown([dict(rows[0], evidence=[])], key[:1])

    def test_passage_development_has_new_questions_and_separate_labels(self):
        data, key = comparison.sources("passage-questions.json")
        self.assertEqual(len(key), 72)
        self.assertEqual(sum(not row["gold"] for row in key), 24)
        self.assertEqual(sum(len(row["gold"]) == 2 for row in key), 12)
        for cases in [comparison.sources(), comparison.sources("role-questions.json"),
                      comparison.development()]:
            self.assertTrue(set(data["questions"]).isdisjoint(cases[0]["questions"]))
        self.assertEqual(set(data), {"records", "questions"})

    def test_role_development_keeps_both_facts_and_confusers_separate(self):
        data, key = comparison.sources("role-questions.json")
        self.assertEqual(len(data["questions"]), 72)
        self.assertTrue(set(data["questions"]).isdisjoint(comparison.sources()[0]["questions"]))
        for story in {label["story"] for label in key}:
            labels = [k for k in key if k["story"] == story]
            self.assertEqual(sum(not k["gold"] for k in labels), 2)
            single = [k["gold"] for k in labels if "local" in k["tags"]]
            self.assertEqual(len(single), 2)
            both, = [k["gold"] for k in labels if "multiple" in k["tags"]]
            self.assertEqual(both, single[0] | single[1])
            self.assertEqual(len(both), 2)
            for index, answer in both.items():
                self.assertEqual([i for i, r in enumerate(data["records"])
                                  if r["shared"] and not r["withdrawn"] and answer in r["versions"][-1]],
                                 [int(index)])

    def test_two_source_development_has_separate_keys_and_revision_controls(self):
        data, key = comparison.sources()
        self.assertEqual((data, key), comparison.sources())
        self.assertEqual(set(data), {"records", "questions"})
        self.assertEqual([sum(len(k["gold"]) == n for k in key) for n in range(3)], [24, 36, 12])
        for k in key:
            for index, answer in k["gold"].items():
                old, current = data["records"][int(index)]["versions"]
                self.assertNotIn(answer, old)
                for shared, withdrawn in ((False, False), (True, True)):
                    self.assertTrue(any(r["versions"] == [current] and r["shared"] == shared
                                        and r["withdrawn"] == withdrawn for r in data["records"]))

    def test_development_keeps_labels_out_of_the_adapter_input(self):
        data, key = comparison.development()
        self.assertEqual((data, key), comparison.development())
        self.assertEqual(set(data), {"questions", "records"})
        self.assertEqual(len(data["records"]), 160)
        for record in data["records"]:
            self.assertEqual(set(record), {"title", "versions", "shared", "withdrawn"})
        stories = {}
        for label in key:
            stories.setdefault(label["story"], {})[label["tags"][0]] = label["gold"]
        self.assertEqual(len(stories), 40)
        for labels in stories.values():
            self.assertEqual(labels["negative"], {})
            self.assertEqual(labels["local"], labels["translation"])
            (source, answer), = labels["local"].items()
            record = data["records"][int(source)]
            old, current = record["versions"]
            self.assertTrue(record["shared"] and not record["withdrawn"])
            self.assertIn(answer, current)
            self.assertNotIn(answer, old)
            for flag, value in (("shared", False), ("withdrawn", True)):
                self.assertIn(record | {"versions": [current], flag: value}, data["records"])

    def test_hidden_controls_only_change_visibility_and_expected_evidence(self):
        before, labels = comparison.development()
        hidden, key = comparison.development(hide_answers=True)
        self.assertEqual(before["questions"], hidden["questions"])
        self.assertEqual(sum(row["kind"] == "denied" for row in key), 80)
        self.assertFalse(any(row["gold"] for row in key))
        positive = {int(i) for label in labels for i in label["gold"]}
        for i, record in enumerate(before["records"]):
            expected = record | {"shared": False} if i in positive else record
            self.assertEqual(hidden["records"][i], expected)

    def packet(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        folder = Path(tmp.name)
        data = {"questions": ["Which colour?", "Which day?"], "records": [
            {"title": "Paint", "versions": ["Ochre"], "shared": True, "withdrawn": False}]}
        key = [{"story": "wall", "kind": "supported", "tags": [], "gold": {"0": "Ochre"}},
               {"story": "calendar", "kind": "unsupported", "tags": [], "gold": {}}]
        inputs, labels = folder / "inputs.json", folder / "key.json"
        q.save(inputs, data)
        q.save(labels, key)
        args = SimpleNamespace(independent=folder, hide_answers=False, output=folder / "out", model=folder,
                               reader=None,
                               baseline=folder / "before", candidate=folder / "after",
                               sha256=[q.digest(inputs), q.digest(labels)])
        for path in (args.baseline, args.candidate):
            path.write_text(path.name, encoding="utf-8")
        return args, data

    @patch.object(comparison.subprocess, "run")
    def test_both_packet_hashes_are_required_before_reading(self, launch):
        args, _ = self.packet()
        for hashes in (None, ["bad", args.sha256[1]], [args.sha256[0], "bad"]):
            args.sha256 = hashes
            with self.subTest(hashes=hashes), patch.object(q, "read") as read:
                with self.assertRaises(ValueError):
                    comparison.run(args)
                read.assert_not_called()
                launch.assert_not_called()
                self.assertFalse((args.independent / "started.json").exists())

    @patch.object(comparison.subprocess, "run", side_effect=TimeoutError)
    def test_a_failed_launch_consumes_the_packet_even_with_a_new_output(self, launch):
        args, data = self.packet()
        with self.assertRaises(TimeoutError):
            comparison.run(args)
        self.assertEqual(json.loads(launch.call_args.kwargs["input"]), data)
        marker = args.independent / "started.json"
        manifest = q.read(args.output / "manifest.json")
        self.assertEqual(manifest["committed"], args.sha256)
        self.assertEqual(q.read(marker), manifest)
        args.output = args.independent / "retry"
        with self.assertRaises(FileExistsError):
            comparison.run(args)
        launch.assert_called_once()
        self.assertEqual(q.read(marker), manifest)

    @patch("builtins.print")
    @patch.object(comparison.subprocess, "run")
    def test_a_loss_counts_once_and_only_totals_are_printed(self, launch, display):
        args, _ = self.packet()

        def result(hit):
            assets = dict(ready=True, model=q.MODELS["mini"], assets=[dict(verified=True)],
                          fingerprint="synthetic", vectorBytes=1)
            rows = [{"pass": p, "ms": 1, "i": i, "candidates": [0], "revisions": [1],
                     "evidence": [0] if hit and i == 0 else []}
                    for p in [1, 2] for i in [0, 1]]
            return SimpleNamespace(stdout=comparison.encoded(
                dict(rows=rows, assets=assets, indexMs=1, storeBytes=1)))

        launch.side_effect = [result(True), result(False)]
        with self.assertRaises(SystemExit) as error:
            comparison.run(args)
        self.assertEqual(error.exception.code, 1)
        report = q.read(args.output / "aggregate.json")
        self.assertEqual(json.loads(display.call_args.args[0]), report)
        self.assertEqual(report["regressedQuestions"], 1)
        self.assertEqual(report["changes"]["evidence_recall"]["delta"], -1)
        for change in report["changes"].values():
            self.assertNotIn("byStory", change)


if __name__ == "__main__":
    unittest.main()
