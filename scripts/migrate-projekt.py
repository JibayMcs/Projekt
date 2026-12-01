#!/usr/bin/env python3
"""Migrate .projekt (and .projekt-comp) files from the French format to the English one.

The renames come from docs/dev/rename-map.json (old name -> new name): node kinds, parameters,
ports (and the links that use them), modulation bindings and their channels, JSON field names and
typed values (`Couleur` -> `Color`, `Texte` -> `Text`), the text values that are data (the audio
device of audio.analysis: `sortie système` -> `system output`, `sortie : ` -> `output: `, see
`data_values` in the table). Contents are otherwise never touched: parameter values, node and
comment texts, shader code (unless --rename-shader-api), user-defined channel names and component
port names stay exactly as they are.

Usage:
  scripts/migrate-projekt.py --check FILE...             say what would change, write nothing
  scripts/migrate-projekt.py --in-place FILE...          rewrite the files
  scripts/migrate-projekt.py FILE -o OUT                 write the migrated copy of one file to OUT
  scripts/migrate-projekt.py FILE... --output-dir DIR    write the migrated copies in DIR

Options:
  --map PATH             rename table (default: docs/dev/rename-map.json next to this script)
  --rename-shader-api    also rewrite the shader names (`echantillon` -> `sample_texture`,
                         `materiau` -> `material`, `effet` -> `effect`) in the shader code of
                         texture.shader / texture.glsl (`code`) and geometry.material (`shader`)
  --quiet                only print unknown names and errors

Exit status: 0 when every name was known, 2 when some names are not in the table (the file is
still migrated, those names are left as they are), 1 on read or write errors.
Already migrated files are accepted: migrating twice changes nothing.
"""

import argparse
import json
import os
import re
import sys
from collections import Counter, OrderedDict

DEFAULT_MAP = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "docs", "dev", "rename-map.json")


class Num:
    """A JSON number kept as its original text, so that rewriting does not reformat it."""

    __slots__ = ("text",)

    def __init__(self, text):
        self.text = text


def load_json(text):
    return json.loads(text, parse_float=Num, parse_int=lambda s: int(s) if len(s) < 16 else Num(s))


def dump_json(value, indent=0):
    """Pretty-printer with the layout of serde_json (2 spaces, one item per line)."""
    pad = "  " * (indent + 1)
    end = "  " * indent
    if isinstance(value, dict):
        if not value:
            return "{}"
        items = [f"{pad}{json.dumps(k, ensure_ascii=False)}: {dump_json(v, indent + 1)}" for k, v in value.items()]
        return "{\n" + ",\n".join(items) + "\n" + end + "}"
    if isinstance(value, list):
        if not value:
            return "[]"
        return "[\n" + ",\n".join(pad + dump_json(v, indent + 1) for v in value) + "\n" + end + "]"
    if isinstance(value, Num):
        return value.text
    return json.dumps(value, ensure_ascii=False)


class Report:
    def __init__(self):
        self.changes = Counter()  # (category, old, new) -> count
        self.unknown = Counter()  # (category, name, where) -> count
        self.warnings = []

    def changed(self, category, old, new):
        if old != new:
            self.changes[(category, old, new)] += 1

    def unknown_name(self, category, name, where):
        self.unknown[(category, name, where)] += 1

    def merge(self, other):
        self.changes.update(other.changes)
        self.unknown.update(other.unknown)
        self.warnings.extend(other.warnings)


class Table:
    """One old -> new mapping that also accepts names that are already new."""

    def __init__(self, mapping):
        self.map = dict(mapping)
        self.new = set(self.map.values())

    def get(self, name):
        if name in self.map:
            return self.map[name]
        if name in self.new:
            return name
        return None

    def __contains__(self, name):
        return name in self.map or name in self.new


# Shader code of the parameters that hold user shader code: the old kind -> the parameter name.
SHADER_PARAMS = {"texture.shader": "code", "texture.glsl": "code", "geometrie.materiau": "shader"}


class Migrator:
    def __init__(self, rename_map, shader_api=False):
        m = rename_map
        self.m = m
        self.shader_api = shader_api
        self.kinds = Table(m["node_kinds"])
        self.old_of_new_kind = {v: k for k, v in m["node_kinds"].items()}
        self.params = {k: Table(v) for k, v in m["params"].items()}
        self.inputs = {k: Table(v["inputs"]) for k, v in m["ports"].items()}
        self.outputs = {k: Table(v["outputs"]) for k, v in m["ports"].items()}
        self.channels = {k: Table(v) for k, v in m["channels"].items()}
        pj = m["projekt_json_fields"]
        self.f = {k: Table(v) for k, v in pj.items()}
        self.dynamic_channels = set(m["dynamic"]["channels_dynamic"])
        self.dynamic_ports = set(m["dynamic"]["ports_dynamic"])
        self.shader_old = list(m["shader_api"])
        self.shader_map = m["shader_api"]
        # Text values that are data (saved in the files): `kind.param` -> {"exact": {...}, "prefix": {...}}
        self.data_values = {k: v for k, v in m.get("data_values", {}).items() if not k.startswith("_")}

    # ---- helpers -------------------------------------------------------------------------

    def field(self, table, name, rep, category, where):
        """Rename a JSON field name with the named field table."""
        new = self.f[table].get(name)
        if new is None:
            rep.unknown_name("json field", name, where)
            return name
        rep.changed("json field", name, new)
        return new

    def rename_keys(self, obj, table, rep, where, content=None):
        """Rename the fields of a JSON object; `content(old_key, value)` migrates each value."""
        out = OrderedDict()
        for k, v in obj.items():
            nk = self.field(table, k, rep, "json field", where)
            out[nk] = content(k, v) if content else v
        return out

    def old_kind(self, kind):
        if kind in self.kinds.map:
            return kind
        return self.old_of_new_kind.get(kind)

    # ---- document ------------------------------------------------------------------------

    def migrate(self, doc):
        rep = Report()
        if not isinstance(doc, dict):
            rep.warnings.append("not a JSON object")
            return doc, rep
        if "noeuds" in doc or "liens" in doc:
            return self.component_file(doc, rep), rep
        return self.project(doc, rep), rep

    def component_file(self, doc, rep):
        nodes = doc.get("noeuds", doc.get("nodes", []))
        links = doc.get("liens", doc.get("links", []))
        kinds = {}
        for n in nodes:
            kinds[n.get("id")] = self.old_kind(n.get("kind"))
        ctx = self.context(nodes, links)

        def content(k, v):
            if k in ("noeuds", "nodes"):
                return [self.node(n, ctx, rep) for n in v]
            if k in ("liens", "links"):
                return [self.link(l, ctx, rep) for l in v]
            if k == "format":
                new = self.m["projekt_json_fields"]["component_file_format_value"].get(v, v)
                rep.changed("json value", v, new)
                return new
            return v

        return self.rename_keys(doc, "component_file", rep, "component file", content)

    def project(self, doc, rep):
        nodes_obj = doc.get("nodes", {})
        nodes = list(nodes_obj.values()) if isinstance(nodes_obj, dict) else []
        links = doc.get("links", [])
        ctx = self.context(nodes, links)

        def content(k, v):
            if k == "nodes":
                out = OrderedDict()
                for nid, n in v.items():
                    out[nid] = self.node(n, ctx, rep)
                return out
            if k == "links":
                return [self.link(l, ctx, rep) for l in v]
            if k in ("commentaires", "comments"):
                return {cid: self.comment(c, rep) for cid, c in v.items()}
            if k == "ableton":
                return self.rename_keys(v, "ableton", rep, "ableton")
            return v

        return self.rename_keys(doc, "top_level", rep, "project", content)

    def context(self, nodes, links):
        by_id = {}
        for n in nodes:
            by_id[n.get("id")] = n
        incoming = {}
        for l in links:
            to, frm = l.get("to", {}), l.get("from", {})
            incoming.setdefault(to.get("node"), []).append((to.get("port"), frm.get("node"), frm.get("port")))
        return {"nodes": by_id, "incoming": incoming}

    # ---- nodes ---------------------------------------------------------------------------

    def node(self, n, ctx, rep):
        kind = n.get("kind")
        old = self.old_kind(kind)
        if old is None:
            rep.unknown_name("node kind", str(kind), f"node {n.get('id')}")
        else:
            rep.changed("node kind", kind, self.m["node_kinds"][old])
        where = f"node {n.get('id')} ({kind})"

        def content(k, v):
            if k == "kind":
                return self.m["node_kinds"][old] if old else v
            if k == "params":
                return self.params_of(old, v, rep, where, n, ctx)
            if k in ("liaisons", "bindings"):
                return self.bindings(old, v, rep, where, ctx)
            if k in ("exposes", "exposed"):
                return self.exposed(v, rep, where, ctx)
            return v

        return self.rename_keys(n, "node", rep, where, content)

    def params_of(self, old, params, rep, where, node, ctx):
        table = self.params.get(old) if old else None
        out = {}
        for name, val in params.items():
            if old is None:
                new = name
            else:
                new = table.get(name) if table is not None else None
                if new is None:
                    rep.unknown_name("param", name, where)
                    new = name
                else:
                    rep.changed("param", name, new)
            out[new] = self.typed_value(val, rep, where, old, name, node, ctx)
        return OrderedDict(sorted(out.items()))

    def typed_value(self, val, rep, where, old, pname, node, ctx):
        if not isinstance(val, dict) or len(val) != 1:
            rep.unknown_name("typed value", json.dumps(val, default=lambda x: x.text)[:40], where)
            return val
        (variant, payload), = val.items()
        new = self.f["typed_values"].get(variant)
        if new is None:
            rep.unknown_name("typed value", variant, where)
            new = variant
        else:
            rep.changed("typed value", variant, new)
        if old == "canaux.declencheur" and pname in ("canal", "channel") and isinstance(payload, str):
            payload = self.trigger_channel(payload, node, ctx, rep)
        if self.shader_api and SHADER_PARAMS.get(old) == pname and isinstance(payload, str):
            for a, b in self.shader_map.items():
                if re.search(rf"\b{re.escape(a)}\b", payload):
                    rep.changed("shader api", a, b)
                    payload = re.sub(rf"\b{re.escape(a)}\b", b, payload)
        values = self.data_values.get(f"{old}.{pname}")
        if values and new == "Text" and isinstance(payload, str):
            payload = self.data_value(payload, values, rep)
        return OrderedDict([(new, payload)])

    def data_value(self, text, values, rep):
        """Renames a text value that is data: a whole value (`exact`) or the start of it (`prefix`)."""
        for old, new in values.get("exact", {}).items():
            if text == old:
                rep.changed("data value", old, new)
                return new
        for old, new in values.get("prefix", {}).items():
            if text.startswith(old):
                rep.changed("data value", old, new)
                return new + text[len(old):]
        return text

    def trigger_channel(self, name, node, ctx, rep):
        """The `canal` parameter of a trigger names a channel of its input."""
        merged = {}
        for port, src, _ in ctx["incoming"].get(node.get("id"), []):
            if port in ("entree", "input"):
                merged.update(self.upstream_channels(src, ctx, {node.get("id")}).map)
        if name in merged:
            rep.changed("channel", name, merged[name])
            return merged[name]
        return name

    # ---- channels ------------------------------------------------------------------------

    def upstream_channels(self, node_id, ctx, seen):
        """Channel table (old -> new) of the channels produced by a node."""
        node = ctx["nodes"].get(node_id)
        if node is None or node_id in seen:
            return Table({})
        seen = seen | {node_id}
        old = self.old_kind(node.get("kind"))
        if old in ("canaux.lissage", "canaux.maths"):
            merged = {}
            for port, src, _ in ctx["incoming"].get(node_id, []):
                if port in ("entree", "input", "a", "b"):
                    merged.update(self.upstream_channels(src, ctx, seen).map)
            return Table(merged)
        if old in self.channels:
            return self.channels[old]
        return Table({})

    def bindings(self, old, bindings, rep, where, ctx):
        table = self.params.get(old) if old else None
        out = {}
        for pname, b in bindings.items():
            new = table.get(pname) if table is not None else None
            if new is None:
                if old is not None:
                    rep.unknown_name("param", pname, where + " (binding)")
                new = pname
            else:
                rep.changed("param", pname, new)
            out[new] = self.binding(b, rep, where + f" binding {pname}", ctx)
        return OrderedDict(sorted(out.items()))

    def binding(self, b, rep, where, ctx):
        src = b.get("source")
        src_node = ctx["nodes"].get(src)
        src_old = self.old_kind(src_node.get("kind")) if src_node else None
        if src_node is None:
            rep.warnings.append(f"{where}: source node {src} not found")
        eff = self.upstream_channels(src, ctx, set())

        def content(k, v):
            if k in ("canal", "channel") and isinstance(v, str):
                new = eff.get(v)
                if new is None:
                    if src_old in self.dynamic_channels or src_old is None:
                        return v  # user-defined (or forwarded) channel name: content, left alone
                    rep.unknown_name("channel", v, where)
                    return v
                rep.changed("channel", v, new)
                return new
            return v

        return self.rename_keys(b, "binding", rep, where, content)

    def exposed(self, exposed, rep, where, ctx):
        out = OrderedDict()
        for name, e in exposed.items():  # keys are display names chosen by the user
            def content(k, v, e=e):
                if k == "param" and isinstance(v, str):
                    target = ctx["nodes"].get(e.get("node"))
                    old = self.old_kind(target.get("kind")) if target else None
                    table = self.params.get(old) if old else None
                    new = table.get(v) if table is not None else None
                    if new is None:
                        if old is not None:
                            rep.unknown_name("param", v, where + " (exposed)")
                        return v
                    rep.changed("param", v, new)
                    return new
                return v

            out[name] = self.rename_keys(e, "exposed_param", rep, where, content)
        return out

    # ---- links, comments -----------------------------------------------------------------

    def link(self, l, ctx, rep):
        out = OrderedDict()
        for k, v in l.items():
            nk = self.field("link", k, rep, "json field", "link")
            if k in ("from", "to") and isinstance(v, dict):
                tables = self.outputs if k == "from" else self.inputs

                def content(kk, vv, v=v, tables=tables, k=k):
                    if kk == "port" and isinstance(vv, str):
                        return self.port_name(v.get("node"), vv, tables, ctx, rep, k)
                    return vv

                out[nk] = self.rename_keys(v, "port_ref", rep, f"link {k}", content)
            else:
                out[nk] = v
        return out

    def port_name(self, node_id, port, tables, ctx, rep, side="from"):
        node = ctx["nodes"].get(node_id)
        if node is None:
            rep.warnings.append(f"link: node {node_id} not found")
            return port
        old = self.old_kind(node.get("kind"))
        if old is None:
            return port  # the unknown kind is already reported
        if old in self.dynamic_ports:
            return port  # component ports are named by the user
        table = tables.get(old)
        new = table.get(port) if table is not None else None
        if new is None:
            rep.unknown_name("port", port, f"node {node_id} ({node.get('kind')}) {side}")
            return port
        rep.changed("port", port, new)
        return new

    def comment(self, c, rep):
        def content(k, v):
            if k == "genre" and isinstance(v, str):
                new = self.m["projekt_json_fields"]["comment_kind_values"].get(v, v)
                rep.changed("json value", v, new)
                return new
            return v

        return self.rename_keys(c, "comment", rep, "comment", content)


# ---- command line -------------------------------------------------------------------------


def describe(rep, name, quiet):
    lines = []
    if not quiet:
        by_cat = {}
        for (cat, old, new), n in sorted(rep.changes.items()):
            by_cat.setdefault(cat, []).append(f"    {old} -> {new}" + (f" (x{n})" if n > 1 else ""))
        total = sum(rep.changes.values())
        lines.append(f"{name}: {total} rename(s)" if total else f"{name}: nothing to change")
        for cat, items in by_cat.items():
            lines.append(f"  {cat}:")
            lines.extend(items)
    for w in rep.warnings:
        lines.append(f"{name}: warning: {w}")
    if rep.unknown:
        lines.append(f"{name}: UNKNOWN NAMES (not in the rename table, left unchanged):")
        for (cat, nm, where), n in sorted(rep.unknown.items()):
            lines.append(f"    {cat} {nm!r} at {where}" + (f" (x{n})" if n > 1 else ""))
    return lines


def main(argv=None):
    ap = argparse.ArgumentParser(description="Migrate .projekt files from the French format to the English one.")
    ap.add_argument("files", nargs="+", help=".projekt or .projekt-comp files")
    ap.add_argument("--check", action="store_true", help="report what would change, write nothing")
    ap.add_argument("--in-place", action="store_true", help="rewrite the files")
    ap.add_argument("-o", "--output", help="output path (one input file); `-` for stdout")
    ap.add_argument("--output-dir", help="directory for the migrated copies (same file names)")
    ap.add_argument("--map", default=DEFAULT_MAP, help="rename table (rename-map.json)")
    ap.add_argument("--rename-shader-api", action="store_true", help="also rename shader helpers in shader code")
    ap.add_argument("--quiet", action="store_true", help="only print unknown names and errors")
    args = ap.parse_args(argv)

    modes = [bool(args.check), bool(args.in_place), bool(args.output), bool(args.output_dir)]
    if sum(modes) != 1:
        ap.error("choose exactly one of --check, --in-place, --output, --output-dir")
    if args.output and len(args.files) != 1:
        ap.error("--output takes exactly one input file (use --output-dir for several)")

    try:
        with open(args.map, encoding="utf-8") as f:
            rename_map = json.load(f)
    except (OSError, ValueError) as e:
        print(f"error: cannot read the rename table {args.map}: {e}", file=sys.stderr)
        return 1
    migrator = Migrator(rename_map, shader_api=args.rename_shader_api)

    status = 0
    for path in args.files:
        try:
            with open(path, encoding="utf-8") as f:
                raw = f.read()
            doc = load_json(raw)
        except (OSError, ValueError) as e:
            print(f"{path}: error: {e}", file=sys.stderr)
            status = 1
            continue
        new_doc, rep = migrator.migrate(doc)
        for line in describe(rep, path, args.quiet):
            print(line)
        if rep.unknown and status == 0:
            status = 2
        if args.check:
            continue
        text = dump_json(new_doc) + ("\n" if raw.endswith("\n") else "")
        try:
            if args.in_place:
                target = path
            elif args.output_dir:
                os.makedirs(args.output_dir, exist_ok=True)
                target = os.path.join(args.output_dir, os.path.basename(path))
            else:
                target = args.output
            if target == "-":
                sys.stdout.write(text)
            else:
                with open(target, "w", encoding="utf-8") as f:
                    f.write(text)
        except OSError as e:
            print(f"{path}: error: {e}", file=sys.stderr)
            status = 1
    return status


if __name__ == "__main__":
    sys.exit(main())
