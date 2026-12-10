#!/usr/bin/env python3
"""Build the speakable vocabulary for the radio voice banks.

Scans the Rust sources of the game for everything that can be said on the
radio and writes

    vocab.txt    unique lowercase tokens (letters/digits/apostrophe), highest
                 priority first: hand-curated core words, then everything found
                 in the sources ordered by frequency.
    phrases.txt  multi-word phrases, one per line, highest priority first.
    vocab_freq.tsv  token<TAB>source-count<TAB>tier  (for inspection only)

Usage:  python3 extract_vocab.py [--src ../../src] [--out .]
"""
import argparse
import collections
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent

# ---------------------------------------------------------------- hand lists
DIGITS = "zero one two three tree four fower five fife six seven eight nine niner".split()
NUMBER_WORDS = ("ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen "
                "twenty thirty forty fifty sixty seventy eighty ninety hundred thousand "
                "point decimal").split()
NATO = ("alpha bravo charlie delta echo foxtrot golf hotel india juliett kilo lima mike november "
        "oscar papa quebec romeo sierra tango uniform victor whiskey xray yankee zulu").split()
ATC_CORE = """
runway left right center centre heavy super cleared land landing takeoff take off line up and wait
hold short of position taxi via to the gate stand apron ramp ground tower approach departure
clearance delivery contact good day evening morning afternoon night wind calm gusting knots degrees
roger wilco affirmative negative say again unable standby stand by traffic sight in out over copy
go around missed approach climb descend maintain heading turn expedite immediately vacate
cross continue pushback push start engine request ready disregard report
altimeter qnh information atis squawk ident radar contact established final mile miles
visibility runway visual range overcast clouds broken scattered few clear sky rain snow fog mist
thunderstorm thunderstorms windshear shear microburst turbulence icing ice deice de-icing glycol
mayday pan emergency fire gear landing priority medical passenger ill
flight level feet thousand altitude speed reduce increase slow maintain until further advised
frequency monitor switch change advise intentions vectors direct expect ils visual
cleared immediate holding point hold clear cancel stop brakes parking park
emergency services trucks foam bird strike engine failure hydraulic leak unsafe nose
light gun green red flash signal lost radio comms transmission blocked break
""".split()
COMMON = """
no one only just please thanks thank you sir ma'am welcome see ya next
what is are was were be been it its it's i'm we're we'll we've you're that's there's don't can't won't isn't
my our your their his her we they he she me us them this that these those here there
with for from on off at by as of or but if so than then too very more most less much many some any all each
yes okay ok well hey whoa oh ah hmm what where when why how who which
up down left right back front over under above below ahead behind near far
north south east west northeast northwest southeast southwest
twenty-four minute minutes second seconds hour hours
a an do does did have has had will would should could can may might must shall not
""".split()
CONTROLLER_CALLS = "ground tower approach departure ramp clearance delivery center control radar apron ops operations ".split()
SWEARS = "shit damn hell crap dumbass goddamn damned ass bloody bastard".split()
MISC_PHON = ("ils vfr ifr arff atis fod nordo toga medevac papi tcas ops vhf runway taxiway "
             "taxiways gate stand hangar terminal fuel truck tug baggage cart crew apron "
             "kilometres meters metres feet pounds").split()

# priority hand phrases ------------------------------------------------------
HAND_PHRASES = """
cleared to land
cleared for takeoff
cleared for immediate takeoff
line up and wait
into position and hold
hold short of
holding short of
hold position
taxi via
taxi to
taxi to the gate
taxi to the runway
cleared to cross
cross runway
continue taxi
contact tower
contact ground
contact approach
contact departure
switch to tower
good day
good morning
good afternoon
good evening
wind calm
wind
go around
going around
missed approach
roger
roger that
wilco
say again
unable
affirmative
negative
standby
stand by
traffic in sight
looking for traffic
request pushback
request taxi
ready for departure
ready to push
information
with information
altimeter
squawk
runway
runway heading
climb and maintain
descend and maintain
reduce speed
expedite
vacate left
vacate right
on the ground
cleared ILS approach
established on the localizer
how do you hear me
loud and clear
radio check
thanks for the climb
see you next time
break break
mayday mayday mayday
pan pan pan pan
say heading
cleared direct
turn left heading
turn right heading
cleared to the gate
follow the yellow line
no traffic
number one
number two
number three
visibility
ceiling
gusting
knots
at
one two zero decimal fife
one one eight decimal tree
one two one decimal niner
one two six decimal fife
one one niner decimal one
one two four decimal tree
one three three decimal seven
""".strip().splitlines()

NUMBER_PHRASES = []  # runway designators 01..36: generated below


def runway_phrases():
    names = {0: "zero", 1: "one", 2: "two", 3: "three", 4: "fower", 5: "fife", 6: "six",
             7: "seven", 8: "eight", 9: "niner"}
    nm = dict(names)
    nm[3] = "tree"
    out = []
    for n in range(1, 37):
        a, b = divmod(n, 10)
        out.append(f"{nm[a]} {nm[b]}")
    return out


# ---------------------------------------------------------------- scanning
STR_RE = re.compile(r'"((?:[^"\\]|\\.)*)"')
PLACEHOLDER_RE = re.compile(r"\{[^{}]*\}")
SKIP_LINE = re.compile(r"Err\(|println|eprintln|expect\(|unwrap|assert|panic|log::|debug!|info!|warn!|"
                       r"\.get\(|#\[|include_|\.glb|\.json|\.png|path|shader|wgsl|label:")
WORD_RE = re.compile(r"[A-Za-z][A-Za-z']*")

SCAN_FILES = [
    "state/chat_engine.rs", "state/captions.rs", "state/story.rs", "sim/mod.rs", "state/mod.rs",
]


def strip_tests(text: str) -> str:
    i = text.find("#[cfg(test)]")
    return text if i < 0 else text[:i]


def literals(path: Path):
    text = strip_tests(path.read_text(encoding="utf-8", errors="replace"))
    for line in text.splitlines():
        s = line.strip()
        if s.startswith("//") or SKIP_LINE.search(line):
            continue
        for m in STR_RE.finditer(line):
            yield m.group(1)


def is_speech(lit: str) -> bool:
    if "_" in lit or "::" in lit or "/" in lit or "%" in lit:
        return False
    words = WORD_RE.findall(PLACEHOLDER_RE.sub(" ", lit))
    return len(words) >= 2


def tokens_of(text: str):
    text = PLACEHOLDER_RE.sub(" , ", text)
    text = text.replace("\\n", " ").replace("\\\"", "")
    text = re.sub(r"(?<=[a-z])-(?=[a-z])", " ", text, flags=re.I)  # de-icing -> de icing
    for w in WORD_RE.findall(text):
        w = w.lower().strip("'")
        if w:
            yield w


def fragments(lit: str):
    """Comma/punctuation separated word runs (candidate phrases)."""
    lit = PLACEHOLDER_RE.sub(" | ", lit)
    for frag in re.split(r"[|,.;:!?—–()\"]+", lit.replace(" - ", "|")):
        ws = [w.lower().strip("'") for w in WORD_RE.findall(frag)]
        ws = [w for w in ws if w]
        if 2 <= len(ws) <= 6:
            yield " ".join(ws)


def airline_names(src: Path):
    txt = (src / "data/airlines.rs").read_text(encoding="utf-8")
    cs = re.findall(r'callsign:\s*"([^"]+)"', txt)
    return cs


def city_names(src: Path):
    out = []
    for p in list((src / "data/airports").glob("*.rs")) + list((src / "data/real").glob("*.rs")):
        out += re.findall(r'\bcity:\s*"([^"]+)"', p.read_text(encoding="utf-8", errors="replace"))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--src", default=str(HERE / ".." / ".." / "src"))
    ap.add_argument("--out", default=str(HERE))
    a = ap.parse_args()
    src = Path(a.src).resolve()
    out = Path(a.out)

    tier = {}      # token -> tier label (first assignment wins)
    order = []     # priority order

    def add(tokens, label):
        for t in tokens:
            t = re.sub(r"[^a-z0-9']", "", t.lower())
            if t and t not in tier:
                tier[t] = label
                order.append(t)

    # scanned strings (needed up-front so they can be interleaved by frequency)
    counts = collections.Counter()
    frag_counts = collections.Counter()
    for rel in SCAN_FILES:
        p = src / rel
        if not p.exists():
            continue
        for lit in literals(p):
            if not is_speech(lit):
                continue
            counts.update(tokens_of(lit))
            frag_counts.update(fragments(lit))
    cities = [w for c in city_names(src) for w in tokens_of(c)]
    counts.update(cities)
    scan_ranked = [t for t, _ in counts.most_common()]

    air = airline_names(src)
    air_tokens = [w for c in air for w in tokens_of(c)]

    add(DIGITS, "digits")
    add(NUMBER_WORDS[:-2], "numbers")
    add(["point", "decimal"], "numbers")
    add(NATO, "nato")
    add(CONTROLLER_CALLS, "calls")
    add("runway left right center heavy cleared land takeoff taxi hold short wind calm roger wilco "
        "unable affirmative standby contact tower good day".split(), "core")
    add(air_tokens, "airline")
    add(ATC_CORE, "atc")
    add(SWEARS, "swear")
    add(MISC_PHON, "misc")
    add(scan_ranked[:260], "scan")      # most frequent words of the game's own templates
    add(COMMON, "common")
    add(scan_ranked, "scan")

    # drop single-letter junk ("s", "t" fragments from contractions, etc.)
    keep = [t for t in order if len(t) > 1 or t in ("a", "i")]
    (out / "vocab.txt").write_text("\n".join(keep) + "\n", encoding="utf-8")
    with open(out / "vocab_freq.tsv", "w", encoding="utf-8") as f:
        for t in keep:
            f.write(f"{t}\t{counts.get(t, 0)}\t{tier[t]}\n")

    # phrases
    phrases = []
    seen = set()

    def addp(p):
        p = " ".join(re.sub(r"[^a-z0-9' ]", " ", p.lower()).split())
        if p and " " in p and p not in seen:
            seen.add(p)
            phrases.append(p)

    for p in HAND_PHRASES:
        addp(p)
    for p in runway_phrases():
        addp(p)
    for c in air:
        addp(c)
    for c in sorted({" ".join(tokens_of(re.split(r"[,/]", c)[0])) for c in city_names(src)}):
        addp(c + " tower")
    for frag, n in frag_counts.most_common(120):
        if "not found" in frag:
            continue
        addp(frag)
    (out / "phrases.txt").write_text("\n".join(phrases) + "\n", encoding="utf-8")

    print(f"vocab.txt: {len(keep)} tokens ({sum(1 for t in keep if tier[t] != 'scan')} curated, "
          f"{sum(1 for t in keep if tier[t] == 'scan')} scanned)")
    print(f"phrases.txt: {len(phrases)} phrases")


if __name__ == "__main__":
    main()
