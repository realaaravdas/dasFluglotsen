#!/usr/bin/env python3
"""Sanity checks for generated banks.

    python verify_banks.py                 # numeric checks on every bank in assets/audio
    python verify_banks.py --asr           # + transcribe stitched sentences with faster-whisper
                                           #   (needs `pip install faster-whisper`; downloads base.en)

Numeric checks: index consistency (no overlap, inside the file), per-clip RMS (target -20 dBFS),
clipping, silence ratio, duration outliers, DC offset, edge energy (truncated starts/ends).
"""
import argparse
import json
import re
import sys
from pathlib import Path

import numpy as np

from stitch import Bank, render, spoken_tokens

HERE = Path(__file__).resolve().parent

SENTENCES = [
    "United four five six niner, runway two eight left, cleared to land, wind two seven zero at one one",
    "Speedbird two seven tree heavy, hold short of runway two seven right",
    "Delta one two niner, line up and wait runway one eight",
    "Southwest eight eight fife, cleared for takeoff runway tree six center, wind calm",
    "Lufthansa four fower niner, contact tower one one eight decimal tree, good day",
    "American two zero seven, taxi via alpha bravo, hold short of runway two eight right",
    "Emirates one zero one heavy, go around, climb and maintain tree thousand",
    "Cathay five two tree, runway two five left, cleared to land",
    "Ryanair one two tree four, roger, wilco",
    "JetBlue seven seven six, say again, unable",
    "Alaska two niner fife, contact ground, good day",
    "Swiss six eight niner, traffic in sight, cleared to land runway one four",
]


def rms_db(x):
    return 20 * np.log10(np.sqrt((x ** 2).mean()) + 1e-9)


def numeric(audio: Path, vid: str):
    b = Bank(audio, vid)
    n = len(b.pcm)
    entries = [(o, l, "w:" + k) for k, (o, l) in b.words.items()] + [(o, l, "p:" + k) for k, (o, l) in b.phrases.items()]
    entries.sort()
    issues = []
    prev_end = 0
    for o, l, k in entries:
        if o < prev_end:
            issues.append(f"overlap at {k}")
        prev_end = o + l
    if prev_end > n:
        issues.append("index beyond file")
    durs, rms, peaks, sil, edge = [], [], [], [], []
    for o, l, k in entries:
        x = b.pcm[o:o + l].astype(np.float32) / 32768
        durs.append((l / 16000, k))
        rms.append(rms_db(x))
        peaks.append(np.abs(x).max())
        fr = 160
        m = len(x) // fr
        e = 20 * np.log10(np.sqrt((x[:m * fr].reshape(m, fr) ** 2).mean(1)) + 1e-9)
        sil.append((e < -50).mean())
        # energy in the first/last 15 ms vs clip peak (a hard-cut word starts/ends loud)
        a, z = x[:240], x[-240:]
        edge.append((rms_db(a) - e.max(), rms_db(z) - e.max(), k))
        if abs(x.mean()) > 0.01:
            issues.append(f"dc offset {k}")
    d = np.array([x for x, _ in durs])
    print(f"== {vid}: {len(b.words)} words, {len(b.phrases)} phrases, {n*2/1e6:.2f} MB ({n/16000:.0f} s)")
    print(f"   rms dBFS min/med/max {min(rms):.1f}/{np.median(rms):.1f}/{max(rms):.1f}; peak max {max(peaks):.3f}; "
          f"clipped(>=0.999) {sum(p >= 0.999 for p in peaks)}; silence(<-50dB) mean {np.mean(sil)*100:.1f}% max {max(sil)*100:.0f}%")
    wd = [x for x, k in durs if k.startswith("w:")]
    print(f"   word dur median {np.median(wd):.2f}s p95 {np.percentile(wd, 95):.2f}s max {max(wd):.2f}s min {min(wd):.2f}s")
    longw = sorted([(x, k) for x, k in durs if k.startswith("w:")], reverse=True)[:4]
    shortw = sorted([(x, k) for x, k in durs if k.startswith("w:")])[:4]
    print("   longest:", ", ".join(f"{k[2:]} {x:.2f}" for x, k in longw), "| shortest:", ", ".join(f"{k[2:]} {x:.2f}" for x, k in shortw))
    loud_edge = [(round(a, 1), round(z, 1), k) for a, z, k in edge if a > -14 or z > -14]
    print(f"   hard edges (first/last 15ms within 14 dB of clip max): {len(loud_edge)} of {len(edge)}",
          loud_edge[:6])
    if issues:
        print("   ISSUES:", issues[:10])
    return b


def asr(audio: Path, ids):
    sys.path.insert(0, str(HERE))
    from faster_whisper import WhisperModel
    from stitch import SR
    m = WhisperModel("base.en", device="cpu", compute_type="int8")

    ONES = "zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen".split()
    TENS = "x x twenty thirty forty fifty sixty seventy eighty ninety".split()

    def n2w(n):
        if n < 20: return ONES[n]
        if n < 100: return TENS[n // 10] + ("" if n % 10 == 0 else " " + ONES[n % 10])
        if n < 1000: return ONES[n // 100] + " hundred" + ("" if n % 100 == 0 else " " + n2w(n % 100))
        return n2w(n // 1000) + " thousand" + ("" if n % 1000 == 0 else " " + n2w(n % 1000))
    canon = {"fife": "five", "fower": "four", "tree": "three", "niner": "nine", "juliett": "juliet"}

    def norm(t):
        """-> list of tokens; runs of spoken/written digits become ONE token (e.g. '2 8' == '28')."""
        t = t.lower().replace("-", " ").replace(",", " ")
        t = re.sub(r"(\d+)\.(\d+)", lambda g: g.group(1) + " decimal " + g.group(2), t)
        t = re.sub(r"[^a-z0-9' ]", " ", t)
        dig = {w: str(i) for i, w in enumerate(ONES[:10])}
        dig.update({"tree": "3", "fower": "4", "fife": "5", "niner": "9"})
        toks = []
        for w in t.split():
            w = canon.get(w, w) if w not in dig else w
            if w in dig or w.isdigit():
                d = dig.get(w, w)
                if toks and toks[-1].isdigit():
                    toks[-1] += d
                else:
                    toks.append(d)
            elif w == "thousand" and toks and toks[-1].isdigit():
                toks[-1] += "000"
            elif w == "hundred" and toks and toks[-1].isdigit():
                toks[-1] += "00"
            else:
                toks.append(w)
        return toks

    def lev(a, b):
        d = list(range(len(b) + 1))
        for i, x in enumerate(a, 1):
            p = d[:]
            d[0] = i
            for j, y in enumerate(b, 1):
                d[j] = min(p[j] + 1, d[j - 1] + 1, p[j - 1] + (x != y))
        return d[-1]

    def wer(r, h):
        # word edit distance; a mismatching number costs its character edit distance
        d = [[0] * (len(h) + 1) for _ in range(len(r) + 1)]
        for i in range(len(r) + 1):
            d[i][0] = i
        for j in range(len(h) + 1):
            d[0][j] = j
        for i in range(1, len(r) + 1):
            for j in range(1, len(h) + 1):
                sub = 0 if r[i - 1] == h[j - 1] else (min(lev(r[i - 1], h[j - 1]), 2) if r[i - 1].isdigit() and h[j - 1].isdigit() else 1)
                d[i][j] = min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + sub)
        return d[-1][-1]

    tot_err = tot_words = 0
    for vid in ids:
        b = Bank(audio, vid)
        errs = words = 0
        print(f"== ASR {vid}")
        for s in SENTENCES:
            x, steps, missing = render(b, s)
            x = np.concatenate([x, np.zeros(8000, np.float32)])
            seg, _ = m.transcribe(x, language="en", beam_size=5, condition_on_previous_text=False)
            hyp = " ".join(t.text for t in seg).strip()
            # reference = what was actually stitched (words missing from bank are excluded)
            ref = norm(" ".join(spoken_for_ref(steps)))
            ref = [w for w in ref]
            e = wer(ref, norm(hyp))
            errs += e
            words += len(ref)
            flag = "" if e == 0 else f"  <-- {e} err"
            print(f"   {hyp!r}{flag}" + (f"  [missing: {missing}]" if missing else ""))
        print(f"   word error rate {errs}/{words} = {100*errs/max(1,words):.1f}%  (accuracy {100-100*errs/max(1,words):.1f}%)")
        tot_err += errs
        tot_words += words
    print(f"OVERALL accuracy {100-100*tot_err/max(1,tot_words):.1f}% over {tot_words} words")


def spoken_for_ref(steps):
    out = []
    for kind, key, _ in steps:
        out.append(key)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--audio", default=str(HERE / ".." / ".." / "assets" / "audio"))
    ap.add_argument("--voices", default="all")
    ap.add_argument("--asr", action="store_true")
    a = ap.parse_args()
    audio = Path(a.audio).resolve()
    ids = sorted(p.stem for p in audio.glob("*.bank")) if a.voices == "all" else a.voices.split(",")
    for v in ids:
        numeric(audio, v)
    if a.asr:
        asr(audio, ids)


if __name__ == "__main__":
    main()
