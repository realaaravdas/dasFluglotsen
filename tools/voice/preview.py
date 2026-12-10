#!/usr/bin/env python3
"""Stitch a sample transmission from a voice bank into a WAV (plus a radio-filtered copy).

    python preview.py --voice us_m_ryan
    python preview.py --voice gb_f_cori --text "Speedbird 2 7 3 heavy, hold short of runway 2 7 right"
    python preview.py --all --out /tmp/voice_samples

Needs only numpy and ffmpeg.  The radio filter is a quick approximation of what the game
engine does at run time (band-pass, compression, light bit-crush, noise floor).
"""
import argparse
import subprocess
import sys
from pathlib import Path

import numpy as np

from stitch import Bank, render, write_wav

HERE = Path(__file__).resolve().parent
DEFAULT_TEXT = ("United four five six niner, runway two eight left, cleared to land, "
                "wind two seven zero at one one")

RADIO_FILTER = (
    "[0:a]highpass=f=380,lowpass=f=2900,acompressor=threshold=-26dB:ratio=6:attack=5:release=60,"
    "volume=1.6,acrusher=bits=11:mode=lin:mix=0.35[v];"
    "[1:a]highpass=f=450,lowpass=f=3200,volume=0.5[n];"
    "[v][n]amix=inputs=2:duration=first:normalize=0,alimiter=limit=0.95"
)


def radio_filter(src: Path, dst: Path):
    dur = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(src)],
                         capture_output=True, text=True).stdout.strip()
    cmd = ["ffmpeg", "-y", "-v", "error", "-i", str(src), "-f", "lavfi", "-i",
           f"anoisesrc=color=white:amplitude=0.02:sample_rate=16000:duration={float(dur):.2f}",
           "-filter_complex", RADIO_FILTER, "-ac", "1", "-ar", "16000", str(dst)]
    subprocess.run(cmd, check=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--audio", default=str(HERE / ".." / ".." / "assets" / "audio"))
    ap.add_argument("--voice", default="us_m_ryan")
    ap.add_argument("--all", action="store_true", help="render every voice found in --audio")
    ap.add_argument("--text", default=DEFAULT_TEXT)
    ap.add_argument("--out", default=str(HERE / "preview_out"))
    ap.add_argument("--no-radio", action="store_true")
    a = ap.parse_args()
    audio = Path(a.audio).resolve()
    out = Path(a.out)
    ids = sorted(p.stem for p in audio.glob("*.bank")) if a.all else [a.voice]
    for vid in ids:
        bank = Bank(audio, vid)
        x, steps, missing = render(bank, a.text)
        clean = out / f"{vid}.wav"
        write_wav(clean, x)
        msg = f"{vid}: {len(x)/16000:.1f}s -> {clean}"
        if not a.no_radio:
            radio_filter(clean, out / f"{vid}_radio.wav")
            msg += f" (+ {vid}_radio.wav)"
        print(msg)
        if missing:
            print(f"  words missing from bank: {missing}", file=sys.stderr)
        print("  plan:", " | ".join(f"{'*' if k=='p' else ''}{key}" for k, key, _ in steps))


if __name__ == "__main__":
    main()
