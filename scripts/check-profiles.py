# Checks the monitor profiles against real monitors: how many capability strings the app can read, how often its
# names agree with what people found on the same model, and what it suggests.
#
#   git clone https://github.com/ddccontrol/ddccontrol-db   (GPL 2: only read here, nothing from it is copied or shipped)
#   python -I scripts/check-profiles.py <path to ddccontrol-db>/db/monitor
#
# Add --list to see every disagreement.
import collections
import json
import pathlib
import re
import subprocess
import sys
import xml.etree.ElementTree as ET

ROOT = pathlib.Path(__file__).resolve().parent.parent
# Old lists shared by a whole brand, not findings about one model.
SHARED = re.compile(r"(LCD|CRT)$|^VESA$|^GSM770X$|^SAMCP10$|^SAMG9$|^SAMMB6$")
KINDS = [("usbc", r"usb-?c|type-?c|thunder"), ("hdmi", "hdmi"), ("dp", "dp|displayport"), ("dvi", "dvi|digital"),
         ("vga", r"vga|analog|sub"), ("tv", "composite|component|s-?video")]
# The other spelling of the same thing, as the regular expression the app's name for the code must match.
SAME = {
    "energysaving": "energy", "ecomode": "energy|eco", "ratio": "aspect", "responsetime": "response|overdrive",
    "uniformitycompensation": "uniformity", "coloruniformity": "uniformity", "samsung_lighting": "lighting",
    "lgmode": "picture", "dvmode": "picture", "magicbright": "picture", "superbright": "picture", "variableod": "over ?drive",
    "freesync": "sync", "scenario": "picture", "samsung_lighting_effect": "effect", "customkey": "key",
}


def kind(text):
    return next((k for k, p in KINDS if re.search(p, text.lower())), text.lower())


def number(text):
    return int(text, 16) if text.lower().startswith("0x") else int(text)


def main():
    folder = pathlib.Path(sys.argv[1])
    files = {p.stem.upper(): ET.parse(p).getroot() for p in folder.glob("*.xml")}

    def found(model, seen=()):
        """{id: (code, {value: name})} for one model, shared lists left out."""
        if model not in files or model in seen or SHARED.search(model):
            return {}
        out = {}
        for include in files[model].iter("include"):
            out.update(found(include.get("file").upper(), (*seen, model)))
        for c in files[model].iter("control"):
            if c.get("address"):
                values = {number(v.get("value")): v.get("id") for v in c.findall("value") if v.get("value")}
                out[c.get("id")] = (number(c.get("address")), values)
        return out

    lines, truth = [], {}
    for model in sorted(files):
        raw = next((c.get("add") for c in files[model].iter("caps") if "vcp(" in (c.get("add") or "")), None)
        if re.fullmatch("[A-Z]{3}[0-9A-F]{4}", model) and raw:
            truth[model] = found(model)
            lines.append("\t".join([model, files[model].get("name", ""), " ".join(raw.split())]))
    run = subprocess.run(["cargo", "run", "-q", "-p", "tvc-core", "--example", "profiles"], cwd=ROOT, check=True,
                         input="\n".join(lines), capture_output=True, encoding="utf-8")
    seen = [json.loads(line) for line in run.stdout.splitlines()]

    errors = [m for m in seen if "error" in m]
    print(f"capability strings: {len(seen)}, unreadable: {len(errors)}")
    score, wrong = collections.defaultdict(collections.Counter), []
    for m in seen:
        if "error" in m:
            wrong.append((m["id"], "unreadable", m["error"]))
            continue
        brand, by_code = m["id"][:3], {c["code"]: c for c in m["controls"]}
        inputs = [(v & 0xFF, n) for code, values in truth[m["id"]].values() if code == 0x60 for v, n in values.items()]
        have = by_code.get(0x60, {"labels": {}, "listed": []})
        inputs = [(v, n) for v, n in inputs if v in (have["listed"] or [])]
        if inputs:
            bad = [(hex(v), n, have["labels"].get(str(v))) for v, n in inputs if kind(have["labels"].get(str(v), "?")) != kind(n)]
            score[brand]["inputs"] += 1
            score[brand]["inputs right"] += not bad
            wrong += [(m["id"], "input", *b) for b in bad]
        for c in m["controls"]:
            if c["safety"] != "Suggested":
                continue
            names = [i for i, (code, _) in truth[m["id"]].items() if code == c["code"]]
            if not names:
                score[brand]["suggested, nothing to compare"] += 1
            elif any(re.search(SAME.get(n.lower(), re.sub("[^a-z]", ".?", n.lower())), c["name"].lower()) for n in names):
                score[brand]["suggested, right"] += 1
            else:
                score[brand]["suggested, wrong"] += 1
                wrong.append((m["id"], "suggested", hex(c["code"]), names, c["name"]))
    total = sum(score.values(), collections.Counter())
    for brand, s in [("ALL", total), *sorted(score.items(), key=lambda b: -b[1]["inputs"])[:14]]:
        print(f"{brand}: inputs named right on {s['inputs right']} of {s['inputs']}", end="")
        print("".join(f"; {k} {v}" for k, v in sorted(s.items()) if k.startswith("suggested")))
    if "--list" in sys.argv:
        print(*wrong, sep="\n")


main()
