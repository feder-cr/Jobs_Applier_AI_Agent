"""Makes the fonts beside this file from the originals: python make.py <folder with the original .ttf files>

Needs fonttools. Each keeps the letters a resume needs in Latin, Cyrillic and Greek, and loses kerning and ligatures:
some programs that read resumes take a wide kern for a space and a ligature for a strange letter.
The license reserves the originals' names, so a changed file carries another one.
"""

import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

LETTERS = (
    "U+20-7E,U+A0-24F,U+300-36F,U+370-3FF,U+400-45F,U+490-4FF,U+1E00-1EFF,U+2010-2015,U+2018-201E,U+2020-2022,"
    "U+2026,U+2030,U+2032,U+2033,U+2039,U+203A,U+2044,U+2070-209F,U+20A0-20BF,U+2116,U+2122,U+2150-215E,"
    "U+2190-2193,U+2212,U+2248,U+2260,U+2264,U+2265"
)
FONTS = {
    "serif-400": ("SourceSerif4-Regular", "Resume Serif", "Regular"),
    "serif-400-italic": ("SourceSerif4-It", "Resume Serif", "Italic"),
    "serif-600": ("SourceSerif4-Semibold", "Resume Serif", "SemiBold"),
    "sans-400": ("Inter-Regular", "Resume Sans", "Regular"),
    "sans-600": ("Inter-SemiBold", "Resume Sans", "SemiBold"),
    "narrow-400": ("Carlito-Regular", "Resume Narrow", "Regular"),
    "narrow-700": ("Carlito-Bold", "Resume Narrow", "Bold"),
    "grid-400": ("IBMPlexSans-Regular", "Resume Grid", "Regular"),
    "grid-600": ("IBMPlexSans-SemiBold", "Resume Grid", "SemiBold"),
}

options = subset.Options(
    layout_features=["ccmp", "locl", "mark", "mkmk"],
    hinting=False,
    name_IDs=[0, 13, 14],
    notdef_outline=True,
    drop_tables=[*subset.Options._drop_tables_default, "DSIG", "meta", "kern"],
)
here = Path(__file__).parent
for file, (original, family, style) in FONTS.items():
    font = TTFont(Path(sys.argv[1]) / f"{original}.ttf")
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=subset.parse_unicodes(LETTERS))
    subsetter.subset(font)
    postscript = f"{family.replace(' ', '')}-{style}"
    names = {1: family, 2: style, 3: postscript, 4: f"{family} {style}", 6: postscript}
    for name_id, value in names.items():
        font["name"].setName(value, name_id, 3, 1, 0x409)
    font.save(here / f"{file}.ttf")
