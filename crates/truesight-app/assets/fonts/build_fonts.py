#!/usr/bin/env python3
"""Builds the theme fonts embedded in the app from their upstream Google Fonts files.

Usage: build_fonts.py <dir with the upstream .ttf files> <output dir>   (needs fonttools)

Every output is a static subset that shares the vertical metrics of egui's default font, so a theme
never changes the height of a row. `scale` evens out the apparent size. Figures are lining and, when
the font has them, tabular, because egui cannot switch OpenType features on and the columns must
align. The family is renamed, as the OFL asks of modified versions with a Reserved Font Name.
"""
import os
import sys

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

# output: (upstream file, variation axes, scale)
FONTS = {
    "gem-title": ("Marcellus-Regular.ttf", {}, 1.0),
    "gem-text": ("AlegreyaSans.ttf", {}, 1.08),
    "bloodstone-title": ("Grenze.ttf", {"wght": 600}, 1.12),
    "bloodstone-text": ("BarlowSemiCondensed.ttf", {}, 1.03),
    "octarine-title": ("Philosopher-Regular.ttf", {}, 1.05),
    "octarine-text": ("Signika.ttf", {"wght": 400, "GRAD": 0}, 1.03),
    "aghanim-title": ("Cinzel.ttf", {"wght": 600}, 0.86),
    "aghanim-text": ("Mukta.ttf", {}, 1.06),
    "ethereal-title": ("Almendra-Regular.ttf", {}, 1.05),
    "ethereal-text": ("Asap.ttf", {"wght": 450, "wdth": 100}, 0.98),
    "aether-title": ("Oxanium.ttf", {"wght": 500}, 0.97),
    "aether-text": ("Exo2.ttf", {"wght": 450}, 0.97),
}
# Line metrics of Ubuntu Light, egui's default proportional font, in em.
ASCENT, DESCENT, LINE_GAP = 0.932, -0.189, 0.028
CHARS = (
    list(range(0x20, 0x7F))
    + list(range(0xA0, 0x180))
    + list(range(0x400, 0x460))
    + [0x2009, 0x2013, 0x2014, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2026, 0x2192, 0x2212, 0x2264, 0x2265]
)


def bake_figures(font):
    """Points the plain characters at their lining and tabular alternates."""
    if "GSUB" not in font:
        return
    gsub = font["GSUB"].table
    for tag in ("lnum", "tnum"):
        lookups = {i for r in gsub.FeatureList.FeatureRecord if r.FeatureTag == tag for i in r.Feature.LookupListIndex}
        mapping = {}
        for index in lookups:
            for table in gsub.LookupList.Lookup[index].SubTable:
                mapping.update(getattr(getattr(table, "ExtSubTable", table), "mapping", {}))
        for cmap in font["cmap"].tables:
            if cmap.isUnicode():
                for code in range(0x30, 0x3A):
                    name = cmap.cmap.get(code)
                    if name in mapping:
                        cmap.cmap[code] = mapping[name]


def drop_figures(font):
    """Leaves the figures to the text font: old-style ones look uneven in a score
    and the 1 of Marcellus reads as an I."""
    for cmap in font["cmap"].tables:
        for code in range(0x30, 0x3A):
            cmap.cmap.pop(code, None)


def build(source, axes, scale, family, target):
    font = TTFont(source)
    if axes:
        font = instancer.instantiateVariableFont(font, axes)
    bake_figures(font)
    if "Almendra" in source or "Marcellus" in source:
        drop_figures(font)
    options = subset.Options(layout_features=["kern", "mark", "mkmk", "ccmp", "locl"], hinting=False)
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=CHARS)
    subsetter.subset(font)
    em = round(font["head"].unitsPerEm / scale)
    font["head"].unitsPerEm = em
    hhea, os2 = font["hhea"], font["OS/2"]
    hhea.ascent, hhea.descent, hhea.lineGap = round(ASCENT * em), round(DESCENT * em), round(LINE_GAP * em)
    os2.sTypoAscender, os2.sTypoDescender, os2.sTypoLineGap = hhea.ascent, hhea.descent, hhea.lineGap
    os2.usWinAscent, os2.usWinDescent = hhea.ascent, -hhea.descent
    names = font["name"]
    names.names = [n for n in names.names if n.nameID in (0, 13, 14)]
    for name_id, value in ((1, family), (2, "Regular"), (4, family), (6, family.replace(" ", ""))):
        names.setName(value, name_id, 3, 1, 0x409)
    font.save(target)


for name, (file, axes, scale) in FONTS.items():
    theme, role = name.split("-")
    family = f"TS {theme.title()} {role.title()}"
    out = os.path.join(sys.argv[2], f"{name}.ttf")
    build(os.path.join(sys.argv[1], file), axes, scale, family, out)
    print(name, os.path.getsize(out))
