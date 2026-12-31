#!/usr/bin/env python3
"""Test release planning and catalog isolation against a disposable actual Git repository."""
import json
import tempfile
import unittest
from pathlib import Path

import extensions as ext


class PlanningTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="filelane-release-plan-")
        self.previous = (ext.ROOT, ext.EXTENSIONS, ext.DIST)
        ext.ROOT = Path(self.temp.name)
        ext.EXTENSIONS = ext.ROOT / "extensions"
        ext.DIST = ext.ROOT / "dist"
        ext.run("git", "init", "-b", "main", capture=True)
        ext.run("git", "config", "user.name", "Fixture")
        ext.run("git", "config", "user.email", "fixture@invalid.example")
        self.m("alpha", "1.0.0"); self.m("beta", "1.0.0")
        self.first = self.commit()

    def tearDown(self):
        ext.ROOT, ext.EXTENSIONS, ext.DIST = self.previous
        self.temp.cleanup()

    def m(self, slug, version, id=None):
        directory = ext.EXTENSIONS / slug
        directory.mkdir(parents=True, exist_ok=True)
        ext.write_json(directory / "manifest.json", {"schemaVersion":1, "id":id or "io.filelane." + slug, "name":slug,
            "version":version, "worker":{"entry":"bin/worker.exe"}, "capabilities":[{"kind":"thumbnail","extensions":[slug]}]})
        (directory/"Cargo.toml").write_text(f'[package]\nname = "{slug}"\nversion = "{version}"\n', encoding="utf-8")

    def commit(self):
        ext.run("git", "add", "-A")
        ext.run("git", "commit", "-m", "fixture", capture=True)
        return ext.run("git", "rev-parse", "HEAD", capture=True).stdout.strip()

    def test_initial_and_manual(self):
        self.assertEqual([item["slug"] for item in ext.plan("0"*40,self.first)["include"]], ["alpha","beta"])
        self.assertEqual(ext.plan("",self.first,manual=True,chosen="beta")["include"],
                         [{"slug":"beta","version":"1.0.0","publish":True}])

    def test_changed_nonversion_and_one_version(self):
        (ext.EXTENSIONS/"alpha"/"中文样本.ppm").write_text("sample")
        second = self.commit()
        self.assertEqual(ext.plan(self.first,second)["include"], [{"slug":"alpha","version":"1.0.0","publish":False}])
        self.m("alpha","1.1.0")
        third = self.commit()
        self.assertEqual(ext.plan(second,third)["include"], [{"slug":"alpha","version":"1.1.0","publish":True}])

    def test_shared_and_docs(self):
        (ext.ROOT/"sdk").mkdir()
        (ext.ROOT/"sdk"/"contract.md").write_text("shared")
        second = self.commit()
        self.assertEqual(ext.plan(self.first,second)["include"], [
            {"slug":"alpha","version":"1.0.0","publish":False},{"slug":"beta","version":"1.0.0","publish":False}])
        (ext.ROOT/"README.md").write_text("docs")
        third = self.commit()
        self.assertEqual(ext.plan(second,third)["include"], [])

    def test_unknown_base_never_guesses_release(self):
        self.assertEqual(ext.plan("0a"*20,self.first)["include"], [
            {"slug":"alpha","version":"1.0.0","publish":False},{"slug":"beta","version":"1.0.0","publish":False}])

    def test_version_regression_and_duplicate_id(self):
        self.m("alpha","0.9.0")
        second = self.commit()
        with self.assertRaisesRegex(ValueError,"decrease"):
            ext.plan(self.first,second)
        self.m("alpha","1.0.0","io.filelane.beta")
        third = self.commit()
        with self.assertRaisesRegex(ValueError,"Duplicate"):
            ext.plan(second,third)

    def test_reconcile_unpublished_and_verify_only(self):
        catalog = ext.ROOT / "catalog.json"
        ext.write_json(catalog, {"schemaVersion": 1, "extensions": [{"id":"io.filelane.alpha","version":"1.0.0"}]})
        # No changed file in the immediate diff: an earlier publish was skipped.
        self.assertEqual(ext.plan(self.first,self.first,reconcile=True)["include"],
                         [{"slug":"beta","version":"1.0.0","publish":True}])
        self.assertFalse(any(x["publish"] for x in ext.plan("",self.first,manual=True,verify_only=True)["include"]))
        self.m("alpha","1.1.0")
        second = self.commit()
        self.assertEqual([x["slug"] for x in ext.plan(second,second,reconcile=True)["include"]], ["alpha","beta"])

    def test_v2_capabilities_and_legacy_manifest(self):
        path = ext.EXTENSIONS/"alpha"/"manifest.json"
        prior = ext.read_json(path)
        assert ext.manifest("alpha")[0] == prior
        prior["worker"]["protocolVersion"] = 2
        prior["capabilities"] = [
            {"kind":"tool","id":"hash-data","label":"Hash","extensions":[]},
            {"kind":"tool","id":"compare-data","label":"Compare","extensions":["txt"]},
            {"kind":"inspector","id":"field-read","label":"Fields","extensions":[]},
            {"kind":"background","id":"snapshot","label":"Snapshot","extensions":["json"]},
            {"kind":"preview","extensions":["png"]},
        ]
        ext.write_json(path,prior)
        self.assertEqual(ext.manifest("alpha")[0],prior)
        prior["capabilities"].append(prior["capabilities"][0])
        ext.write_json(path,prior)
        with self.assertRaisesRegex(ValueError,"Duplicate capability"):
            ext.manifest("alpha")
    def test_v3_model_preview(self):
        p = ext.EXTENSIONS/"alpha"/"manifest.json"
        d = ext.read_json(p)
        d["capabilities"][0]={"kind":"preview","previewMode":"mesh","extensions":["obj"]}
        ext.write_json(p,d)
        with self.assertRaisesRegex(ValueError,"V3"):
            ext.manifest("alpha")
        for version in (3,4):
            d["worker"]["protocolVersion"]=version
            ext.write_json(p,d)
            self.assertEqual(ext.manifest("alpha")[0],d)
        d["capabilities"][0]["kind"]="thumbnail"
        ext.write_json(p,d)
        with self.assertRaisesRegex(ValueError,"V3"):
            ext.manifest("alpha")

    def test_release_catalog_version_and_other_entries(self):
        catalog = ext.ROOT/"catalog.json"
        def entry(slug, version, token, published=False):
            return {"id":"io.filelane."+slug,"version":version,"platform":ext.PLATFORM,
                    "sha256":token*64,"url":("https://github.com/example/project/releases/" if published else "dist/")+slug}
        beta = entry("beta","1.0.0","c",True)
        ext.merge_entries(catalog,[entry("alpha","1.0.0","a"),beta])
        published = entry("alpha","1.0.0","a",True)
        ext.merge_entries(catalog,[published])
        ext.merge_entries(catalog,[entry("alpha","1.0.0","b")])  # never replace remote URL or digest with local build
        ext.merge_entries(catalog,[entry("alpha","0.9.0","d",True)])
        self.assertEqual(ext.read_json(catalog)["extensions"], [published,beta])
        with self.assertRaisesRegex(ValueError,"cannot change digest"):
            ext.merge_entries(catalog,[entry("alpha","1.0.0","b",True)])
        newer = entry("alpha","1.1.0","e",True)
        ext.merge_entries(catalog,[newer])
        self.assertEqual(ext.read_json(catalog)["extensions"], [newer,beta])


if __name__ == "__main__":
    unittest.main(verbosity=2)
