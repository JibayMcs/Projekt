"""Tests of scripts/migrate-projekt.py on small made-up .projekt files."""

import glob
import importlib.util
import json
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "..", "migrate-projekt.py")
ROOT = os.path.join(HERE, "..", "..")

spec = importlib.util.spec_from_file_location("migrate_projekt", SCRIPT)
mp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mp)

with open(mp.DEFAULT_MAP, encoding="utf-8") as f:
    RENAME_MAP = json.load(f)


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def node(nid, kind, nom="n", params=None, **extra):
    d = {"id": nid, "kind": kind, "nom": nom, "position": [0.0, 0.0], "params": params or {}}
    d.update(extra)
    return d


def project(nodes, links=(), **extra):
    doc = {"version": 1, "next_id": len(nodes) + 1, "nodes": {str(n["id"]): n for n in nodes}, "links": list(links)}
    doc.update(extra)
    return doc


def link(a, pa, b, pb):
    return {"from": {"node": a, "port": pa}, "to": {"node": b, "port": pb}}


def migrate(doc, **kw):
    text = mp.dump_json(doc) if not isinstance(doc, str) else doc
    out, rep = mp.Migrator(RENAME_MAP, **kw).migrate(mp.load_json(text))
    return json.loads(mp.dump_json(out)), rep


class MigrateTest(unittest.TestCase):
    def test_kinds_params_ports_and_links(self):
        doc = project(
            [
                node(1, "texture.bruit", params={"echelle": {"Float": 5.0}, "graine": {"Int": 0}}),
                node(2, "texture.flou", params={"rayon": {"Float": 3.0}, "tex_largeur": {"Int": 64}}),
                node(3, "sortie.ecran"),
            ],
            [link(1, "sortie", 2, "entree"), link(2, "sortie", 3, "entree")],
        )
        out, rep = migrate(doc)
        self.assertEqual(out["nodes"]["1"]["kind"], "texture.noise")
        self.assertEqual(out["nodes"]["2"]["kind"], "texture.blur")
        self.assertEqual(out["nodes"]["3"]["kind"], "output.screen")
        self.assertEqual(set(out["nodes"]["1"]["params"]), {"scale", "seed"})
        self.assertEqual(set(out["nodes"]["2"]["params"]), {"radius", "tex_width"})
        self.assertEqual(out["nodes"]["1"]["name"], "n")
        self.assertNotIn("nom", out["nodes"]["1"])
        self.assertEqual(out["links"][0], {"from": {"node": 1, "port": "output"}, "to": {"node": 2, "port": "input"}})
        self.assertFalse(rep.unknown)

    def test_typed_values_are_renamed_and_contents_kept(self):
        code = "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {\n  let n = echantillon(a, uv);\n  return n; }\n"
        doc = project(
            [
                node(1, "texture.couleur", params={"couleur": {"Couleur": [1.0, 0.5, 0.25, 1.0]}}),
                node(2, "texture.shader", params={"code": {"Texte": code}, "p1": {"Float": 0.5}}),
            ]
        )
        out, _ = migrate(doc)
        self.assertEqual(out["nodes"]["1"]["params"]["color"], {"Color": [1.0, 0.5, 0.25, 1.0]})
        self.assertEqual(out["nodes"]["2"]["params"]["code"], {"Text": code})

    def test_shader_api_rename_is_opt_in(self):
        code = "let n = echantillon(a, uv); // echantillonnage\n"
        doc = project([node(1, "texture.shader", params={"code": {"Texte": code}})])
        out, _ = migrate(doc)
        self.assertEqual(out["nodes"]["1"]["params"]["code"]["Text"], code)
        out, _ = migrate(doc, shader_api=True)
        self.assertEqual(out["nodes"]["1"]["params"]["code"]["Text"], "let n = sample_texture(a, uv); // echantillonnage\n")

    def test_numbers_are_written_back_unchanged(self):
        text = (
            '{"version": 1, "next_id": 2, "nodes": {"1": {"id": 1, "kind": "texture.mix", "nom": "m", "position": [1e-05, 2.50],'
            ' "params": {"facteur": {"Float": 1e-05}}}}, "links": []}'
        )
        out = mp.Migrator(RENAME_MAP).migrate(mp.load_json(text))[0]
        dumped = mp.dump_json(out)
        self.assertIn("1e-05", dumped)
        self.assertIn("2.50", dumped)

    def test_modulation_bindings_and_channels(self):
        doc = project(
            [
                node(1, "audio.analyse"),
                node(2, "texture.flou"),
                node(
                    3,
                    "texture.niveaux",
                    liaisons={
                        "luminosite": {"source": 1, "canal": "basses", "echelle": 2.0, "decalage": 0.1, "plage": [0.0, 1.0]},
                        "opacite": {"source": 1, "canal": "attaque_aigus", "echelle": 1.0, "decalage": 0.0},
                    },
                ),
            ]
        )
        out, rep = migrate(doc)
        b = out["nodes"]["3"]["bindings"]
        self.assertEqual(set(b), {"brightness", "opacity"})
        self.assertEqual(b["brightness"], {"source": 1, "channel": "bass", "scale": 2.0, "offset": 0.1, "range": [0.0, 1.0]})
        self.assertEqual(b["opacity"]["channel"], "treble_attack")
        self.assertNotIn("liaisons", out["nodes"]["3"])
        self.assertFalse(rep.unknown)

    def test_user_defined_channels_are_left_alone(self):
        doc = project(
            [
                node(1, "canaux.constante", params={"canaux": {"Texte": "valeur = 1"}}),
                node(2, "texture.mix", liaisons={"facteur": {"source": 1, "canal": "valeur", "echelle": 1.0, "decalage": 0.0}}),
            ]
        )
        out, rep = migrate(doc)
        self.assertEqual(out["nodes"]["2"]["bindings"]["factor"]["channel"], "valeur")
        self.assertEqual(out["nodes"]["1"]["params"]["channels"], {"Text": "valeur = 1"})
        self.assertFalse(rep.unknown)

    def test_channels_forwarded_by_smoothing_follow_their_source(self):
        doc = project(
            [
                node(1, "audio.analyse"),
                node(2, "canaux.lissage"),
                node(3, "texture.mix", liaisons={"facteur": {"source": 2, "canal": "mediums", "echelle": 1.0, "decalage": 0.0}}),
            ],
            [link(1, "sortie", 2, "entree")],
        )
        out, rep = migrate(doc)
        self.assertEqual(out["nodes"]["3"]["bindings"]["factor"]["channel"], "mids")
        self.assertFalse(rep.unknown)

    def test_trigger_channel_param_follows_its_input(self):
        doc = project(
            [node(1, "audio.analyse"), node(2, "canaux.declencheur", params={"canal": {"Texte": "basses"}})],
            [link(1, "sortie", 2, "entree")],
        )
        out, _ = migrate(doc)
        self.assertEqual(out["nodes"]["2"]["kind"], "channels.trigger")
        self.assertEqual(out["nodes"]["2"]["params"]["channel"], {"Text": "bass"})

    def test_components_keep_user_port_names_and_rename_inner_ones(self):
        doc = project(
            [
                node(1, "texture.bruit"),
                node(2, "composant", "Mon composant", exposes={"Echelle": {"node": 4, "param": "echelle"}}),
                node(3, "composant.entree", "entree", parent=2, params={"type": {"Int": 0}}),
                node(4, "texture.bruit", parent=2),
                node(5, "composant.sortie", "sortie", parent=2, params={"type": {"Int": 0}}),
                node(6, "sortie.ecran"),
            ],
            [link(1, "sortie", 2, "entree"), link(4, "sortie", 5, "entree"), link(2, "sortie", 6, "entree")],
        )
        out, rep = migrate(doc)
        self.assertEqual(out["nodes"]["2"]["kind"], "component")
        self.assertEqual(out["nodes"]["3"]["kind"], "component.input")
        self.assertEqual(out["nodes"]["2"]["exposed"], {"Echelle": {"node": 4, "param": "scale"}})
        self.assertEqual(out["links"][0]["to"]["port"], "entree")  # port of the component: user name
        self.assertEqual(out["links"][0]["from"]["port"], "output")
        self.assertEqual(out["links"][1]["to"]["port"], "input")  # input of composant.sortie
        self.assertEqual(out["links"][2]["from"]["port"], "sortie")
        self.assertEqual(out["links"][2]["to"]["port"], "input")
        self.assertFalse(rep.unknown)

    def test_comments_ableton_and_top_level_fields(self):
        doc = project(
            [node(1, "texture.mix")],
            resolution=[1280, 720],
            commentaires={"1": {"id": 1, "genre": "cadre", "titre": "T", "texte": "x", "position": [0.0, 0.0], "taille": [10.0, 10.0], "couleur": [1, 2, 3, 4]}},
            next_comment=2,
            ableton={"scenes": ["a.projekt"], "noms_slots": {"1": "Kick"}},
        )
        out, rep = migrate(doc)
        c = out["comments"]["1"]
        self.assertEqual(c["kind"], "frame")
        self.assertEqual((c["title"], c["text"], c["size"], c["color"]), ("T", "x", [10.0, 10.0], [1, 2, 3, 4]))
        self.assertEqual(out["ableton"], {"scenes": ["a.projekt"], "slot_names": {"1": "Kick"}})
        self.assertNotIn("commentaires", out)
        self.assertFalse(rep.unknown)

    def test_component_file(self):
        doc = {
            "format": "projekt.composant",
            "version": 1,
            "noeuds": [node(1, "composant"), node(2, "texture.flou", parent=1)],
            "liens": [],
        }
        out, rep = migrate(doc)
        self.assertEqual(out["format"], "projekt.component")
        self.assertEqual(out["nodes"][1]["kind"], "texture.blur")
        self.assertIn("links", out)
        self.assertFalse(rep.unknown)

    def test_unknown_names_are_reported_and_left_alone(self):
        doc = project(
            [node(1, "texture.inconnu", params={"x": {"Float": 1.0}}), node(2, "texture.flou", params={"zzz": {"Float": 1.0}})],
            [link(1, "sortie", 2, "entree"), link(2, "bidon", 2, "entree")],
            extra_field=1,
        )
        out, rep = migrate(doc)
        names = {(c, n) for (c, n, _w) in rep.unknown}
        self.assertIn(("node kind", "texture.inconnu"), names)
        self.assertIn(("param", "zzz"), names)
        self.assertIn(("port", "bidon"), names)
        self.assertIn(("json field", "extra_field"), names)
        self.assertEqual(out["nodes"]["1"]["kind"], "texture.inconnu")
        self.assertEqual(out["nodes"]["2"]["params"]["zzz"], {"Float": 1.0})

    def test_migration_is_idempotent(self):
        doc = project(
            [node(1, "texture.bruit", params={"echelle": {"Float": 5.0}}), node(2, "texture.flou", liaisons={})],
            [link(1, "sortie", 2, "entree")],
        )
        once, _ = migrate(doc)
        twice, rep = migrate(once)
        self.assertEqual(once, twice)
        self.assertFalse(rep.unknown)
        self.assertFalse(rep.changes)


class CommandLineTest(unittest.TestCase):
    def run_cli(self, *args):
        return subprocess.run([sys.executable, SCRIPT, *args], capture_output=True, text=True)

    def test_check_in_place_and_output(self):
        doc = project([node(1, "texture.flou", params={"rayon": {"Float": 3.0}})])
        with tempfile.TemporaryDirectory() as d:
            src = os.path.join(d, "a.projekt")
            with open(src, "w") as f:
                f.write(mp.dump_json(doc))
            before = read(src)
            r = self.run_cli("--check", src)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertIn("texture.flou -> texture.blur", r.stdout)
            self.assertEqual(read(src), before)  # --check writes nothing
            out = os.path.join(d, "b.projekt")
            self.assertEqual(self.run_cli(src, "-o", out).returncode, 0)
            self.assertEqual(json.loads(read(out))["nodes"]["1"]["kind"], "texture.blur")
            self.assertEqual(read(src), before)  # the source is untouched
            self.assertEqual(self.run_cli("--in-place", src).returncode, 0)
            self.assertEqual(json.loads(read(src))["nodes"]["1"]["params"], {"radius": {"Float": 3.0}})
            self.assertEqual(self.run_cli("--check", src).returncode, 0)

    def test_unknown_name_gives_status_2(self):
        doc = project([node(1, "texture.inconnu")])
        with tempfile.TemporaryDirectory() as d:
            src = os.path.join(d, "a.projekt")
            with open(src, "w") as f:
                f.write(mp.dump_json(doc))
            r = self.run_cli("--check", src)
            self.assertEqual(r.returncode, 2)
            self.assertIn("UNKNOWN", r.stdout)

    def test_missing_mode_is_an_error(self):
        self.assertNotEqual(self.run_cli("x.projekt").returncode, 0)


class ExamplesTest(unittest.TestCase):
    """Every name found in examples/v3 is in the rename table."""

    def test_examples_have_no_unknown_name(self):
        files = sorted(glob.glob(os.path.join(ROOT, "examples", "v3", "*.projekt")))
        self.assertTrue(files)
        for path in files:
            with open(path, encoding="utf-8") as f:
                out, rep = mp.Migrator(RENAME_MAP).migrate(mp.load_json(f.read()))
            self.assertFalse(rep.unknown, f"{path}: {dict(rep.unknown)}")
            again, rep2 = mp.Migrator(RENAME_MAP).migrate(json.loads(mp.dump_json(out)))
            self.assertFalse(rep2.changes, f"{path}: second pass still renames {dict(rep2.changes)}")


class RenameMapTest(unittest.TestCase):
    def test_every_catalogue_kind_is_covered(self):
        m = RENAME_MAP
        for kind in m["node_kinds"]:
            self.assertIn(kind, m["params"])
            self.assertIn(kind, m["ports"])
        for table in ("params", "ports", "channels"):
            self.assertLessEqual(set(m[table]), set(m["node_kinds"]))

    def test_new_names_are_ascii_snake_case_english_looking(self):
        import re

        def walk(o):
            if isinstance(o, dict):
                for v in o.values():
                    yield from walk(v)
            elif isinstance(o, str):
                yield o

        for name in set(RENAME_MAP["node_kinds"].values()) | {v for p in RENAME_MAP["params"].values() for v in p.values()}:
            self.assertRegex(name, r"^[a-z][a-z0-9_.]*$")

    def test_no_dash_characters(self):
        text = read(mp.DEFAULT_MAP)
        self.assertNotIn("\u2014", text)
        self.assertNotIn("\u2013", text)


if __name__ == "__main__":
    unittest.main()
