"""Build the bundled Noto subsets with fonttools. Pass a local Google Fonts ofl directory."""
from pathlib import Path
import json
import sys

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

source = Path(sys.argv[1])
assets = Path(__file__).resolve().parents[1] / "assets"
text = "简体中文日本語한국어العربيةעברית"
for path in (assets / "i18n").glob("*.json"):
    text += "".join(json.loads(path.read_text(encoding="utf8")).values())

licenses = []
for script in ["SC", "JP", "KR", "Arabic", "Hebrew"]:
    family = "NotoSans" + script
    directory = source / family.lower()
    licenses.append((directory / "OFL.txt").read_text(encoding="utf8").strip())
    font = TTFont(next(directory.glob(family + "*.ttf")), recalcTimestamp=False)
    chars = set(map(ord, text))
    # Include the full alphabets and vowel marks for right-to-left scripts.
    chars.update(range(0x0590, 0x0700))
    chars.update(range(0xFB1D, 0xFF00))
    chars.update(range(0x3000, 0x3100))
    chars.update(range(0x0400, 0x0500))
    if script == "KR":
        chars.update(range(0xAC00, 0xD7A4))
    options = subset.Options()
    options.hinting = False
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=chars)
    subsetter.subset(font)
    axes = {axis.axisTag: axis.defaultValue for axis in font["fvar"].axes}
    axes["wght"] = 400
    instantiateVariableFont(font, axes, inplace=True)
    font.save(assets / "fonts" / (family + ".ttf"))

notices = list(dict.fromkeys(license.splitlines()[0] for license in licenses))
terms = "\n".join(line.rstrip() for line in licenses[0].splitlines()[1:])
(assets / "fonts" / "OFL.txt").write_text(
    "Noto Sans SC, JP, KR, Arabic and Hebrew (subsets)\n"
    + "\n".join(notices) + "\n" + terms + "\n", encoding="utf8"
)
