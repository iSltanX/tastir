"""The planting tool on browser-free fixtures (tests/fixtures, from tests/pages/cards-{ar,la}.html).

Arabic acceptance: every property is checked on the Arabic RTL page and on its Latin LTR mirror.
"""

import copy
import os
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

from tastir_v0 import plant as P  # noqa: E402
from tastir_v0.common import RULE_TYPES, SceneIndex, read_json  # noqa: E402

PAGES = ("ar", "la")


def context(k: str, template: str = "cards") -> P.Context:
    return P.Context(
        template=template,
        html=HERE / "pages" / f"cards-{k}.html",
        scene=read_json(HERE / "fixtures" / f"cards-{k}.scene.json"),
        fragment=read_json(HERE / "fixtures" / f"cards-{k}.fragment.json"),
        findings=read_json(HERE / "fixtures" / f"cards-{k}.findings.json"),
        contract=read_json(HERE / "pages" / f"cards-{k}.contract.json"),
        contract_path=str(HERE / "pages" / f"cards-{k}.contract.json"),
    )


def all_plants(ctx: P.Context, seed: str = "test") -> list[dict]:
    out = []
    for rt in RULE_TYPES:
        for i, site in enumerate(P.ordered_sites(ctx, rt, seed)):
            level = "single" if rt == "font-identity" else P.LEVELS[i % 3]
            pl = P.build(ctx, site, level, seed, f"{rt}-{i}")
            if pl is not None:
                out.append(pl)
    return out


class Sites(unittest.TestCase):
    def test_every_rule_type_has_sites_on_both_pages(self):
        for k in PAGES:
            ctx = context(k)
            for rt in RULE_TYPES:
                self.assertTrue(P.sites(ctx, rt), f"{k}: no {rt} site")

    def test_sites_are_pass_findings_only(self):
        for k in PAGES:
            ctx = context(k)
            bad = {(f["rule"], tuple(f["elements"])) for f in ctx.findings["findings"]
                   if f["outcome"]["status"] != "pass"}
            for rt in RULE_TYPES:
                for s in P.sites(ctx, rt):
                    self.assertNotIn((s["finding"]["key"][0], tuple(s["finding"]["key"][1])), bad)

    def test_arabic_sites_not_fewer_than_latin(self):
        ar = sum(1 for rt in RULE_TYPES for s in P.sites(context("ar"), rt) if s["script"] == "arabic")
        la = sum(1 for rt in RULE_TYPES for s in P.sites(context("la"), rt) if s["script"] == "latin")
        self.assertGreaterEqual(ar, la - 3)  # the Arabic labels' own ink violations are not sites

    def test_scripts(self):
        ctx = context("ar")
        self.assertEqual(ctx.idx.script("#c1-title"), "arabic")
        self.assertEqual(ctx.idx.script("#c1"), "arabic")
        self.assertEqual(context("la").idx.script("#c1-title"), "latin")


class Build(unittest.TestCase):
    def test_deterministic(self):
        for k in PAGES:
            self.assertEqual(all_plants(context(k)), all_plants(context(k)))

    def test_seed_changes_the_order(self):
        ctx = context("ar")
        a = [s["id"] for s in P.ordered_sites(ctx, "size-in-tokens", "one")]
        b = [s["id"] for s in P.ordered_sites(ctx, "size-in-tokens", "two")]
        self.assertEqual(sorted(a), sorted(b))
        self.assertNotEqual(a, b)

    def test_mirror_pages_get_the_same_plants(self):
        """Same seed and template name: the RTL page and its LTR mirror get the same operator,
        level and magnitude on the same subject, for every site both pages share."""
        ar = {(p["rule"], p["subject"], p["level"]): p for p in all_plants(context("ar"))}
        la = {(p["rule"], p["subject"], p["level"]): p for p in all_plants(context("la"))}
        shared = set(ar) & set(la)
        self.assertGreater(len(shared), 20)
        for key in shared:
            a, b = ar[key], la[key]
            self.assertEqual(a["operator"], b["operator"], key)
            if "magnitude_px" in a and a["operator"] != "font-size":
                self.assertAlmostEqual(a["magnitude_px"], b["magnitude_px"], msg=str(key))

    def test_css_is_one_important_rule_on_the_subject(self):
        for k in PAGES:
            for p in all_plants(context(k)):
                rule = p["css"].splitlines()[-1]
                self.assertTrue(rule.startswith(p["subject"] + " {"), rule)
                decls = [d.strip() for d in rule[rule.index("{") + 1: rule.rindex("}")].split(";") if d.strip()]
                self.assertTrue(decls)
                self.assertTrue(all(d.endswith("!important") for d in decls), rule)

    def test_magnitudes_follow_the_tolerance(self):
        self.assertEqual(P.shift_magnitude("L1", 0.5), 1.0)
        self.assertEqual(P.shift_magnitude("L2", 0.5), 2.0)
        self.assertEqual(P.shift_magnitude("L3", 0.5), 4.0)
        self.assertEqual(P.shift_magnitude("L2", 0.75), 3.0)
        self.assertEqual(P.shift_magnitude("L3", 0.75), 6.0)

    def test_size_plants_are_off_token(self):
        for k in PAGES:
            allowed = {14, 16, 20, 24, 40}
            for p in all_plants(context(k)):
                if p["operator"] == "font-size":
                    self.assertNotIn(p["expect"]["to_px"], allowed)
                    self.assertTrue(all(abs(p["expect"]["to_px"] - a) > 0.5 for a in allowed))

    def test_font_plants_use_a_face_outside_the_rule_in_the_subject_script(self):
        for k, fam, script in (("ar", "IBM Plex Sans Arabic", "arabic"), ("la", "IBM Plex Sans", "latin")):
            fp = [p for p in all_plants(context(k)) if p["operator"] == "font-family"]
            self.assertTrue(fp)
            for p in fp:
                self.assertNotEqual(p["new_value"].lower(), fam.lower())
                self.assertIn(p["new_value"], [f for f, _ in P.SUBSTITUTES[script]])

    def test_self_centring_has_a_plant_on_the_latin_mirror(self):
        # The Arabic labels violate their ink rule naturally (not sites); the Latin ones pass, and
        # their fixed-height border-box buttons take the centred-grow method.
        ps = [p for p in all_plants(context("la")) if p["operator"] == "padding-shift"]
        self.assertTrue(ps)
        self.assertTrue(all(p["method"] == "centred-grow" for p in ps))

    def test_padding_shift_keeps_the_box(self):
        ctx = context("la")
        for p in all_plants(ctx):
            if p["operator"] == "padding-shift" and p["method"] == "transfer":
                pa = P.px(ctx.computed(p["subject"], "padding-top"))
                pb = P.px(ctx.computed(p["subject"], "padding-bottom"))
                vals = [float(x.split(":")[1].replace("px !important", "").strip())
                        for x in p["css"].split("{")[1].split(";") if "padding" in x]
                self.assertAlmostEqual(sum(vals), pa + pb)


class BreaksByConstruction(unittest.TestCase):
    """Review findings: a plant must break its rule by construction, or the site is ineligible."""

    def test_spacing_plants_land_off_every_allowed_gap(self):
        for k in PAGES:
            ctx = context(k)
            for p in all_plants(ctx):
                if p["operator"] != "margin":
                    continue
                gap = p["site"]["measured"]["value"]
                allowed = P._allowed_values(p["site"]["expected"])
                tol = P.tolerance_px(ctx.rules[p["rule"]])
                self.assertTrue(all(abs(gap + p["delta_px"] - a) > tol for a in allowed), (p["id"], gap, p["delta_px"]))

    def test_spacing_plant_that_would_land_on_an_allowed_gap_is_refused(self):
        ctx = context("la")
        site = next(s for s in P.sites(ctx, "spacing") if s["finding"]["axis"] == "block")
        site = copy.deepcopy(site)
        gap = site["finding"]["measured"]["value"]
        # allow every gap a plant of any level could produce
        site["finding"]["expected"] = {"kind": "one-of", "values": [gap + d for d in
                                       (-8, -4, -2, -1, 0, 1, 2, 4, 8)], "unit": "css-px"}
        for level in P.LEVELS:
            self.assertIsNone(P.build(ctx, site, level, "t", "x"))

    def test_align_plants_are_off_every_line_both_ways(self):
        for k in PAGES:
            ctx = context(k)
            for p in all_plants(ctx):
                if p["rule_type"] == "align-edge" and p["site"]["expected"].get("kind") == "one-of":
                    m = p["site"]["measured"]["value"]
                    allowed = P._allowed_values(p["site"]["expected"])
                    tol = P.tolerance_px(ctx.rules[p["rule"]])
                    for v in (m + p["magnitude_px"], m - p["magnitude_px"]):
                        self.assertTrue(all(abs(v - a) > tol for a in allowed))

    def test_shared_edge_needs_three_measured_members(self):
        ctx = context("ar")
        self.assertTrue([s for s in P.sites(ctx, "align-edge") if s["rule"] == "align.head"])
        fewer = copy.deepcopy(ctx.findings)
        fewer["findings"] = [f for f in fewer["findings"] if not (f["rule"] == "align.head" and f["elements"][0] == "#c1")]
        ctx2 = P.Context(template="cards", html=ctx.html, scene=ctx.scene, fragment=ctx.fragment, findings=fewer,
                         contract=ctx.contract, contract_path=ctx.contract_path)
        self.assertFalse([s for s in P.sites(ctx2, "align-edge") if s["rule"] == "align.head"])


class Mutant(unittest.TestCase):
    def test_base_goes_after_the_charset(self):
        path = HERE / "pages" / "cards-ar.html"
        src = '<html><head><title>t</title><meta charset="utf-8"><link href="a.css"></head><body></body></html>'
        out = P.mutant_html(src, path, "p{}", "x")
        self.assertLess(out.index("charset"), out.index("<base"))
        self.assertLess(out.index("<base"), out.index("<link"))

    def test_body_untouched_and_base_added(self):
        for k in PAGES:
            path = HERE / "pages" / f"cards-{k}.html"
            src = path.read_text(encoding="utf-8")
            out = P.mutant_html(src, path, "#c1 { left: 2px !important; }", "x")
            body = src[src.index("<body"):]
            self.assertTrue(out.endswith(body))
            self.assertIn('<base href="' + path.resolve().parent.as_uri() + '/">', out)
            self.assertLess(out.index("<base"), out.index("<style>"))
            self.assertLess(out.index('data-tastir-v0-plant="x"'), out.index("</head>"))

    def test_existing_relative_base_is_made_absolute(self):
        path = HERE / "pages" / "cards-ar.html"
        src = '<html><head><base href="assets/"><link rel="stylesheet" href="a.css"></head><body></body></html>'
        out = P.mutant_html(src, path, "p{}", "x")
        self.assertIn((path.resolve().parent / "assets").as_uri() + "/", out)
        self.assertEqual(out.count("<base"), 1)


class Verify(unittest.TestCase):
    def _shifted(self, ctx, el, dx=0.0, dy=0.0):
        scene = copy.deepcopy(ctx.scene)
        moved = {el} | ctx.idx.descendants(el)
        for e in scene["elements"]:
            if e["id"] in moved:
                r = e["geometry"]["layout"]["rect"]
                r.update(x0=r["x0"] + dx, x1=r["x1"] + dx, y0=r["y0"] + dy, y1=r["y1"] + dy)
        return SceneIndex(scene)

    def test_displacement(self):
        for k in PAGES:
            ctx = context(k)
            p = next(p for p in all_plants(ctx) if p["operator"] == "shift" and p["axis"] == "inline")
            ok = P.verify(p, ctx.idx, self._shifted(ctx, p["subject"], dx=p["delta_px"]))
            self.assertTrue(ok["valid"], ok)
            none = P.verify(p, ctx.idx, ctx.idx)
            self.assertFalse(none["valid"])
            self.assertEqual(none["reason"], "not-realised")
            other = "#foot" if p["subject"] != "#foot" else "#title"
            after = self._shifted(ctx, p["subject"], dx=p["delta_px"])
            r = after.by_id[other]["geometry"]["layout"]["rect"]
            r["x0"] += 3
            bad = P.verify(p, ctx.idx, after)
            self.assertFalse(bad["valid"])
            self.assertEqual(bad["reason"], "others-moved")


class Detection(unittest.TestCase):
    def test_outcomes(self):
        ctx = context("ar")
        p = next(p for p in all_plants(ctx) if p["rule_type"] == "align-edge")
        f = copy.deepcopy(next(f for f in ctx.findings["findings"]
                               if [f["rule"], f["elements"]] == [p["site"]["key"][0], p["site"]["key"][1]]))
        self.assertEqual(P.detection(p, {"findings": [f]})["outcome"], "missed")
        f["outcome"] = {"status": "violation", "measured": {"value": 1, "unit": "css-px"},
                        "expected": {"kind": "value", "value": 0, "unit": "css-px"},
                        "delta": {"value": 2, "unit": "css-px"}}
        d = P.detection(p, {"findings": [f]})
        self.assertEqual(d["outcome"], "detected")
        self.assertTrue(d["any_rule_of_type"])
        f["outcome"] = {"status": "abstain", "reason": "geometry-unknown"}
        self.assertEqual(P.detection(p, {"findings": [f]})["reason"], "geometry-unknown")
        self.assertEqual(P.detection(p, {"findings": []})["outcome"], "absent")


if __name__ == "__main__":
    unittest.main()
