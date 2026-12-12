"""Disposable protocol controls. These deliberately artificial values are public."""
import tempfile
import unittest
from pathlib import Path

import qualify as q


class Controls(unittest.TestCase):
    def setUp(self):
        self.data = {"questions":["Q1","Q2"],"records":[
            {"versions":["discard","a"],"shared":True,"withdrawn":False},
            {"versions":["b"],"shared":True,"withdrawn":False}]}
        self.labels = [
            {"story":"s","gold":{"0":"a"},"kind":"supported","tags":[]},
            {"story":"t","gold":{},"kind":"unsupported","tags":[]}]
        self.key = {"x":{"i":0,"ids":[0,1],"failed":False},
                    "y":{"i":1,"ids":[1],"failed":False}}
        self.rows = [{"pass":p,"ms":1,"i":i,"candidates":[1,0],"evidence":[0],
                      "revisions":[1,2]} for p in [1,2] for i in range(2)]

    def grade(self, answers):
        return q.grade(answers,self.key,self.labels,self.data)

    def test_citations_and_abstentions(self):
        a,b = self.grade({"x":[[0,"a"]],"y":[]})
        self.assertEqual([a["answer"],b["answer"]],[1,1])
        a,b = self.grade({"x":[[1,"a"]],"y":[[0,"b"]]})
        self.assertEqual((a["citationError"],b["unsupportedClaim"]),(1,1))
        for bad in ([[0,"discard"]],[[1,"b"]],[[0,"a"],[0,"a"]],[]):
            self.assertEqual(self.grade({"x":bad})[0]["answer"],0)
        self.labels[0]["gold"]["1"] = "b"
        self.assertEqual(self.grade({"x":[[0,"a"]]})[0]["answer"],0)
        self.assertEqual(self.grade({"x":[[1,"b"],[0,"a"]]})[0]["answer"],1)

    def test_malformed_and_missing(self):
        for bad in [None,True,[[4,"b"]],[[False,"a"]],["bad"]]:
            self.assertEqual(self.grade({"x":bad})[0]["failed"],1)
        self.assertEqual(self.grade({})[1]["answer"],0)
        self.key["y"]["failed"] = True
        self.assertEqual(self.grade({"y":[]})[1]["failed"],1)
        with self.assertRaisesRegex(ValueError,"^Blind qualification precondition failed$"):
            self.grade({"private-marker":"private-marker"})

    def test_invalid_labels(self):
        q.validate(self.data,self.labels)
        record = self.data["records"][0]
        for key in ("withdrawn","shared"):
            record[key] = not record[key]
            with self.assertRaises(ValueError):
                q.validate(self.data,self.labels)
            record[key] = not record[key]
        self.labels[0]["gold"] = {"0":"discard"}
        with self.assertRaises(ValueError):
            q.validate(self.data,self.labels)

    def test_ranking_and_failed_trials(self):
        rows = q.checked_rows({"rows":self.rows},self.data)
        self.assertFalse(q.consistency(rows))
        rows[-1] = {"i":1,"pass":2,"ms":1,"error":"request"}
        self.assertEqual(q.consistency(rows),[1])
        base, _ = q.compare(rows[:2],self.labels)
        self.assertEqual(base["candidate_mrr"],0.5)
        self.assertEqual(base["evidence_mrr"],1)
        self.assertEqual(base["counts"]["unsupportedSelected"],1)
        after, _ = q.compare(rows[2:],self.labels)
        self.assertEqual((after["errors"],after["attempted"]),(1,2))
        self.assertIsNone(after.get("falseSupport"))

    def test_invalid_observations(self):
        for change in ({"revisions":[1,1]},{"evidence":[0,1]},{"evidence":[4]},
                       {"i":1},{"candidates":[1,1]},{"ms":-1}):
            bad = [self.rows[0] | change,*self.rows[1:]]
            with self.assertRaises(ValueError):
                q.checked_rows({"rows":bad},self.data)
        with self.assertRaises(ValueError):
            q.checked_rows({"rows":self.rows[:-1]},self.data)
        with self.assertRaises(ValueError):
            q.check_profile({"assets":{"ready":True,"model":q.MODELS["mini"]}},"e5")

    def test_retirement_and_immutable_freeze(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            files = ["key.json","inputs.json","control.exe"]
            for file in files:
                q.save(folder/file,[])
            revision = "a"*40
            q.save(folder/"review.json",{"approved":True,"reviewer":"control","revision":revision,
                    "approvedSha256":{name:q.digest(folder/name) for name in files}})
            exe = folder/files[-1]
            q.freeze_manifest(folder,exe,revision)
            with self.assertRaises(ValueError):
                q.freeze_manifest(folder,exe,"short")
            q.save(folder/"retired.json",{})
            with self.assertRaises(FileExistsError):
                q.save(folder/"retired.json",{})
            with self.assertRaises(ValueError):
                q.freeze_manifest(folder,exe,revision)

    def test_story_clusters(self):
        a = [{"story":s,"answer":1} for s in ["1","1","2"]]
        b = [a[0], a[1] | {"answer":0}, a[2]]
        result = q.paired(a,b)
        self.assertEqual(result["regressions"],[[1,"answer"]])
        self.assertEqual(result["paired"]["answer"]["stories"],2)
        self.assertEqual(result["paired"]["answer"]["ci95"],[-0.5,0])


if __name__ == "__main__":
    unittest.main()
