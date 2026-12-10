"""Shared helper: turn a radio transmission text into a sequence of bank clips.

This mirrors what the game's audio engine does (greedy longest phrase match, otherwise
word by word, digits spoken one by one with aviation pronunciations) and is used by
preview.py and verify_banks.py.
"""
from __future__ import annotations

import json
import re
import wave
from pathlib import Path

import numpy as np

SR = 16000
DIGIT = {"0": "zero", "1": "one", "2": "two", "3": "three", "4": "four", "5": "five", "6": "six",
         "7": "seven", "8": "eight", "9": "niner"}
AVIATION = {"three": "tree", "four": "fower", "five": "fife", "nine": "niner"}
LETTER = {"l": "left", "r": "right", "c": "center"}
NATO = dict(zip("abcdefghijklmnopqrstuvwxyz",
                "alpha bravo charlie delta echo foxtrot golf hotel india juliett kilo lima mike november "
                "oscar papa quebec romeo sierra tango uniform victor whiskey xray yankee zulu".split()))


class Bank:
    def __init__(self, audio_dir: Path, voice_id: str):
        self.meta = json.loads((audio_dir / f"{voice_id}.json").read_text())
        self.pcm = np.fromfile(audio_dir / f"{voice_id}.bank", dtype="<i2")
        self.words = self.meta["words"]
        self.phrases = self.meta["phrases"]
        self.max_phrase_len = max([len(p.split()) for p in self.phrases] + [1])

    def clip(self, off_len):
        o, l = off_len
        return self.pcm[o:o + l].astype(np.float32) / 32768.0


def spoken_tokens(text: str, aviation: bool = True):
    """Text -> list of (token, pause_after) where pause_after is 'word' or 'comma'."""
    text = text.lower().replace("-", " ")
    # runway designators like 28L, 09R, 4 -> digits + side
    text = re.sub(r"\b(\d{1,2})([lrc])\b", lambda m: f"{m.group(1)} {LETTER[m.group(2)]}", text)
    text = re.sub(r"(\d+)\.(\d+)", lambda m: f"{m.group(1)} decimal {m.group(2)}", text)
    text = re.sub(r"\d", lambda m: f" {DIGIT[m.group(0)]} ", text)
    out = []
    for clause in re.split(r"([,.;:!?]+)", text):
        if re.fullmatch(r"[,.;:!?]+", clause or "x"):
            if out:
                out[-1] = (out[-1][0], "comma")
            continue
        for w in re.findall(r"[a-z']+", clause):
            if aviation:
                w = AVIATION.get(w, w) if w in ("three", "four", "five") else w
            out.append((w, "word"))
    return out


def plan(bank: Bank, text: str, aviation: bool = True):
    """Greedy longest-match: returns list of (kind, key, pause)."""
    toks = spoken_tokens(text, aviation)
    i, res, missing = 0, [], []
    while i < len(toks):
        done = False
        for n in range(min(bank.max_phrase_len, len(toks) - i), 1, -1):
            seg = toks[i:i + n]
            # a phrase may not swallow a comma inside it
            if any(p == "comma" for _, p in seg[:-1]):
                continue
            key = " ".join(t for t, _ in seg)
            if key in bank.phrases:
                res.append(("p", key, seg[-1][1]))
                i += n
                done = True
                break
        if done:
            continue
        w, pause = toks[i]
        if w in bank.words:
            res.append(("w", w, pause))
        else:
            missing.append(w)
        i += 1
    return res, missing


def render(bank: Bank, text: str, gap_ms: float = 55.0, comma_ms: float = 230.0, lead_ms: float = 150.0,
           aviation: bool = True):
    steps, missing = plan(bank, text, aviation)
    parts = [np.zeros(int(SR * lead_ms / 1000), np.float32)]
    for kind, key, pause in steps:
        c = bank.clip(bank.words[key] if kind == "w" else bank.phrases[key])
        parts.append(c)
        parts.append(np.zeros(int(SR * (comma_ms if pause == "comma" else gap_ms) / 1000), np.float32))
    parts.append(np.zeros(int(SR * 0.2), np.float32))
    return np.concatenate(parts), steps, missing


def write_wav(path: Path, x: np.ndarray, sr: int = SR):
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(sr)
        w.writeframes((np.clip(x, -1, 1) * 32767).astype("<i2").tobytes())
