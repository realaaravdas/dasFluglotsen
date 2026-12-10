#!/usr/bin/env python3
"""Generate the concatenative radio voice banks with Piper neural TTS.

For every voice this writes (into --out, default ../../assets/audio):

    <voice_id>.bank   raw mono PCM s16le, 16 kHz: all word/phrase clips back to back
    <voice_id>.json   index {words:{token:[offset,len]}, phrases:{...}, ...} (sample units)
    voices.json       list of every voice json found in the out directory

How the words are made (so they sound natural when chained):
  * WORDS are synthesised IN CONTEXT: several words are read as one comma-separated
    list ("alpha, bravo, charlie, delta, over.").  Piper can export the per-phoneme
    durations of its VITS model, so every word is cut out by forced alignment
    (+ a local energy-minimum search for the exact cut point).  Words keep a
    continuation intonation (they are never sentence-final), which is exactly what
    chained radio phraseology needs.
  * PHRASES ("cleared to land", "hold short of", "one two zero decimal fife", ...) are
    synthesised as one sentence each so their internal prosody is fluent.  Phrases that
    end in a connective ("hold short of") or that are digit groups keep a continuation
    contour; all other phrases get a normal sentence-final fall.
  * Clips are resampled to 16 kHz, trimmed to the voiced part, given 10 ms fades and
    loudness-normalised to -20 dBFS RMS with a soft peak limiter.  No radio effect is
    applied; the game engine adds bandpass / squelch / noise at run time.

Run:  python generate_voices.py [--voices id1,id2] [--limit N] [--jobs 2]
"""
from __future__ import annotations

import argparse
import json
import math
import multiprocessing as mp
import os
import sys
import time
from dataclasses import dataclass, field
from fractions import Fraction
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
OUT_SR = 16000
TARGET_RMS_DBFS = -20.0
PEAK_CEIL = 0.97           # hard ceiling after soft limiting
FADE_MS = 10.0
ITEMS_PER_SENTENCE = 4
WORD_RATE = 0.92

PHON_PUNCT = {",", ".", "!", "?", ";", ":"}


# --------------------------------------------------------------------- voices
@dataclass
class VoiceSpec:
    id: str
    model: str                  # piper voice name (downloaded from rhasspy/piper-voices)
    gender: str                 # m | f
    accent: str                 # us | gb | gb-north
    roles: list
    description: str
    speaker: int | None = None
    length_scale: float = 1.0   # <1 faster
    noise_scale: float = 0.667
    noise_w: float = 0.8
    extra: dict = field(default_factory=dict)


VOICES = [
    VoiceSpec("us_m_ryan", "en_US-ryan-high", "m", "us", ["controller", "pilot"],
              "Calm, clear American male (Ryan, high quality); the default tower controller.",
              length_scale=0.93, noise_scale=0.6, noise_w=0.7),
    VoiceSpec("us_f_lessac", "en_US-lessac-high", "f", "us", ["controller", "pilot"],
              "Warm, precise American female (Lessac, high quality); approach/ground controller.",
              length_scale=0.95, noise_scale=0.6, noise_w=0.7),
    VoiceSpec("gb_f_cori", "en_GB-cori-high", "f", "gb", ["controller", "pilot"],
              "Crisp British female (Cori, high quality); London-style controller.",
              length_scale=0.95, noise_scale=0.6, noise_w=0.7),
    VoiceSpec("gb_m_alan", "en_GB-alan-medium", "m", "gb", ["pilot", "controller"],
              "Measured British male (Alan); airline captain or controller.",
              length_scale=0.97, noise_scale=0.62, noise_w=0.75),
    VoiceSpec("us_m_joe", "en_US-joe-medium", "m", "us", ["pilot", "ground"],
              "Relaxed American male (Joe); airline pilot / ramp crew.",
              length_scale=0.9, noise_scale=0.7, noise_w=0.85),
    VoiceSpec("us_f_hfc", "en_US-hfc_female-medium", "f", "us", ["pilot", "ground"],
              "Bright American female (HFC); first officer / ground crew.",
              length_scale=0.9, noise_scale=0.68, noise_w=0.8),
    VoiceSpec("gb_m_northern", "en_GB-northern_english_male-medium", "m", "gb-north", ["pilot", "ground"],
              "Northern English male; regional airline pilot / ramp crew.",
              length_scale=0.95, noise_scale=0.68, noise_w=0.8),
    VoiceSpec("us_f_kristin", "en_US-kristin-medium", "f", "us", ["pilot", "ground"],
              "Friendly American female (Kristin); pilot / dispatcher.",
              length_scale=0.9, noise_scale=0.66, noise_w=0.8),
]
VOICE_BY_ID = {v.id: v for v in VOICES}

DIGIT_WORDS = {"zero", "one", "two", "three", "tree", "four", "fower", "five", "fife", "six", "seven",
               "eight", "nine", "niner", "decimal", "point", "hundred", "thousand"}
DIGIT_MAP = {"0": "zero", "1": "one", "2": "two", "3": "three", "4": "four", "5": "five", "6": "six",
             "7": "seven", "8": "eight", "9": "niner"}
CONTINUATION_END = {"of", "to", "via", "at", "and", "for", "on", "with", "the", "in", "by", "from",
                    "heading", "maintain", "than", "a", "then", "short"}


def log(*a):
    print(time.strftime("%H:%M:%S"), *a, flush=True)


# ------------------------------------------------------------------ audio utils
def resample(x: np.ndarray, sr_in: int, sr_out: int) -> np.ndarray:
    if sr_in == sr_out:
        return x.astype(np.float32)
    from scipy.signal import resample_poly
    f = Fraction(sr_out, sr_in).limit_denominator(1000)
    return resample_poly(x, f.numerator, f.denominator).astype(np.float32)


def frame_rms_db(x: np.ndarray, frame: int) -> np.ndarray:
    n = len(x) // frame
    if n == 0:
        return np.array([-120.0])
    f = x[: n * frame].reshape(n, frame)
    return 20 * np.log10(np.sqrt((f ** 2).mean(axis=1)) + 1e-9)


def trim_silence(x: np.ndarray, sr: int, rel_db: float = -45.0, margin_ms: float = 7.0) -> np.ndarray:
    frame = max(1, int(sr * 0.003))
    db = frame_rms_db(x, frame)
    if db.max() < -70:
        return x[:0]
    keep = np.where(db > db.max() + rel_db)[0]
    a = max(0, keep[0] * frame - int(sr * margin_ms / 1000))
    b = min(len(x), (keep[-1] + 1) * frame + int(sr * margin_ms / 1000))
    return x[a:b]


def fade(x: np.ndarray, sr: int, ms: float = FADE_MS) -> np.ndarray:
    n = min(int(sr * ms / 1000), len(x) // 2)
    if n < 2:
        return x
    y = x.copy()
    ramp = 0.5 - 0.5 * np.cos(np.linspace(0, np.pi, n))
    y[:n] *= ramp
    y[-n:] *= ramp[::-1]
    return y


def soft_limit(x: np.ndarray, knee: float = 0.6, ceil: float = 0.97) -> np.ndarray:
    a = np.abs(x)
    span = ceil - knee
    over = a > knee
    y = x.copy()
    y[over] = np.sign(x[over]) * (knee + span * np.tanh((a[over] - knee) / span))
    return y


def normalise(x: np.ndarray, target_dbfs: float = TARGET_RMS_DBFS) -> tuple[np.ndarray, bool]:
    """Scale to target RMS (dBFS); soft-limit peaks.  Returns (clip, limiter_engaged)."""
    x = x - x.mean()
    rms = math.sqrt(float((x ** 2).mean())) + 1e-9
    g = (10 ** (target_dbfs / 20)) / rms
    y = x * g
    limited = bool(np.abs(y).max() > 0.6)
    if limited:
        y = soft_limit(y, 0.6, PEAK_CEIL)
        # restore RMS lost to limiting (one iteration is enough, it is a few percent)
        r2 = math.sqrt(float((y ** 2).mean())) + 1e-9
        y = soft_limit(y * ((10 ** (target_dbfs / 20)) / r2), 0.6, PEAK_CEIL)
    return np.clip(y, -PEAK_CEIL, PEAK_CEIL).astype(np.float32), limited


def to_i16(x: np.ndarray) -> np.ndarray:
    return np.round(np.clip(x, -1, 1) * 32767).astype("<i2")


# ------------------------------------------------------------- Piper wrapper
class Synth:
    def __init__(self, spec: VoiceSpec, models_dir: Path, threads: int):
        from piper_tts import PiperVoice, SynthesisConfig
        from piper_tts.download_voices import download_voice
        import onnxruntime as ort
        self.spec = spec
        models_dir.mkdir(parents=True, exist_ok=True)
        onnx_path = models_dir / f"{spec.model}.onnx"
        if not onnx_path.exists():
            log(f"downloading {spec.model} ...")
            download_voice(spec.model, models_dir)
        voice = PiperVoice.load(onnx_path, config_path=str(onnx_path) + ".json", include_alignments=True)
        if threads:
            # re-create the session with a bounded thread pool (several voices run in parallel)
            so = ort.SessionOptions()
            so.intra_op_num_threads = threads
            so.inter_op_num_threads = 1
            import onnx
            from piper_tts.patch_voice_with_alignment import add_alignment_output
            m = onnx.load(str(onnx_path))
            add_alignment_output(m)
            voice.session = ort.InferenceSession(m.SerializeToString(), sess_options=so,
                                                 providers=["CPUExecutionProvider"])
        self.voice = voice
        self.sr = voice.config.sample_rate
        self.cfg = SynthesisConfig(speaker_id=spec.speaker, length_scale=spec.length_scale,
                                   noise_scale=spec.noise_scale, noise_w_scale=spec.noise_w,
                                   normalize_audio=True)
        # words are read as a list; a slightly brisker rate keeps the clips short (size budget)
        self.cfg_words = SynthesisConfig(speaker_id=spec.speaker, length_scale=spec.length_scale * WORD_RATE,
                                         noise_scale=spec.noise_scale, noise_w_scale=spec.noise_w,
                                         normalize_audio=True)

    def run(self, text: str, words: bool = False):
        """Synthesise `text`; return (audio_f32 at model rate, [(phoneme, start, end), ...]) for the
        first sentence chunk."""
        chunks = list(self.voice.synthesize(text, self.cfg_words if words else self.cfg, include_alignments=True))
        if not chunks:
            return None
        ch = chunks[0]
        al = ch.phoneme_alignments
        if not al:
            raise RuntimeError("model produced no alignments")
        audio = ch.audio_float_array
        counts = np.array([int(a.num_samples) for a in al], dtype=np.int64)
        total = counts.sum()
        # alignments are in model frames; they sum to (about) the audio length
        scale = len(audio) / max(1, total)
        ends = np.cumsum(counts) * scale
        starts = ends - counts * scale
        segs = [(a.phoneme, int(round(s)), int(round(e))) for a, s, e in zip(al, starts, ends)]
        return audio, segs


def split_items(segs):
    """Split alignment segments into comma/period separated items.

    Returns list of (start, end, prev_end, next_start) in samples (model rate).
    """
    # drop BOS/EOS markers
    body = [s for s in segs if s[0] not in ("^", "$")]
    items = []
    cur = []
    for ph, a, b in body:
        if ph in PHON_PUNCT:
            if cur:
                items.append((cur[0][1], cur[-1][2]))
                cur = []
            continue
        if ph == " " and not cur:
            continue
        cur.append((ph, a, b))
    if cur:
        items.append((cur[0][1], cur[-1][2]))
    out = []
    for i, (a, b) in enumerate(items):
        prev_end = items[i - 1][1] if i else 0
        nxt = items[i + 1][0] if i + 1 < len(items) else None
        out.append((a, b, prev_end, nxt))
    return out


def smooth_energy(x: np.ndarray, sr: int, win_ms: float = 3.0) -> np.ndarray:
    w = max(1, int(sr * win_ms / 1000))
    k = np.ones(w) / w
    return np.convolve(x ** 2, k, mode="same")


def cut_item(audio: np.ndarray, sr: int, item) -> np.ndarray:
    a, b, prev_end, nxt = item
    en = smooth_energy(audio, sr)
    lo = max(prev_end, a - int(0.080 * sr), 0)
    lo = min(lo, a)
    hi_end = len(audio) if nxt is None else nxt
    hi = min(hi_end, b + int(0.060 * sr), len(audio))
    hi = max(hi, b)
    # start: quietest point in [lo, a+2ms]; end: quietest point in [b-2ms, hi]
    s_rng = np.arange(lo, min(len(audio), a + int(0.002 * sr)) + 1)
    s = int(s_rng[np.argmin(en[s_rng])]) if len(s_rng) else a
    e_rng = np.arange(max(0, b - int(0.002 * sr)), hi + 1)
    e_rng = e_rng[e_rng < len(audio)]
    e = int(e_rng[np.argmin(en[e_rng])]) if len(e_rng) else b
    if e <= s:
        s, e = a, b
    return audio[s:e]


def finish_clip(raw: np.ndarray, sr_in: int):
    x = resample(raw, sr_in, OUT_SR)
    x = trim_silence(x, OUT_SR)
    if len(x) < int(0.04 * OUT_SR):
        return None, False
    x = fade(x, OUT_SR)
    return normalise(x)


# ------------------------------------------------------------- vocab loading
def read_lines(p: Path):
    if not p.exists():
        return []
    return [l.strip() for l in p.read_text(encoding="utf-8").splitlines() if l.strip() and not l.startswith("#")]


def is_continuation(phrase: str) -> bool:
    ws = phrase.split()
    if ws[-1] in CONTINUATION_END:
        return True
    return all(w in DIGIT_WORDS for w in ws)


class Bank:
    def __init__(self):
        self.chunks = []
        self.pos = 0
        self.words = {}
        self.phrases = {}
        self.limited = 0

    def add(self, kind: str, key: str, clip: np.ndarray, limited: bool):
        pcm = to_i16(clip)
        d = self.words if kind == "w" else self.phrases
        d[key] = [self.pos, int(len(pcm))]
        self.chunks.append(pcm.tobytes())
        self.pos += len(pcm)
        self.limited += int(limited)

    @property
    def nbytes(self):
        return self.pos * 2


# ------------------------------------------------------------ voice generation
def build_voice(spec: VoiceSpec, words: list, phrases: list, pron: dict, out: Path, models_dir: Path,
                max_mb: float, phrase_mb: float, threads: int, dump_dir: Path | None):
    t0 = time.time()
    syn = Synth(spec, models_dir, threads)
    log(f"[{spec.id}] loaded {spec.model} (sr={syn.sr})")
    bank = Bank()
    spoken = lambda t: pron.get(t, t)
    max_bytes = int(max_mb * 1e6)
    phrase_bytes = int(phrase_mb * 1e6)
    bad = []

    def dump(name, audio):
        if dump_dir:
            import wave
            dump_dir.mkdir(parents=True, exist_ok=True)
            with wave.open(str(dump_dir / f"{spec.id}_{name}.wav"), "wb") as w:
                w.setnchannels(1); w.setsampwidth(2); w.setframerate(syn.sr)
                w.writeframes(to_i16(audio).tobytes())

    # ---- phrases (priority order, up to phrase_bytes)
    nph = 0
    for ph in phrases:
        if bank.nbytes >= phrase_bytes:
            break
        text = " ".join(spoken(w) for w in ph.split())
        if is_continuation(ph):
            text = text + ", over."
        else:
            text = text + "."
        r = syn.run(text)
        if r is None:
            continue
        audio, segs = r
        items = split_items(segs)
        if not items:
            continue
        clip, lim = finish_clip(cut_item(audio, syn.sr, items[0]), syn.sr)
        if clip is None:
            bad.append(("phrase", ph, "empty"))
            continue
        bank.add("p", ph, clip, lim)
        nph += 1
        if nph % 20 == 0:
            log(f"[{spec.id}] phrases {nph}  bank {bank.nbytes/1e6:.2f} MB")
    log(f"[{spec.id}] {nph} phrases, {bank.nbytes/1e6:.2f} MB")

    # ---- words in list context
    todo = [w for w in words]
    i = 0
    nsent = 0
    while i < len(todo) and bank.nbytes < max_bytes:
        group = todo[i:i + ITEMS_PER_SENTENCE]
        i += ITEMS_PER_SENTENCE
        text = ", ".join(spoken(w) for w in group) + ", over."
        r = syn.run(text, words=True)
        nsent += 1
        if r is None:
            continue
        audio, segs = r
        items = split_items(segs)
        # the spoken form may contain several words but is always one comma separated item
        if len(items) != len(group) + 1:
            bad.append(("group", " ".join(group), f"{len(items)} items"))
            # fall back: one word per sentence
            for w in group:
                r1 = syn.run(f"{spoken(w)}, over.", words=True)
                if r1 is None:
                    continue
                it1 = split_items(r1[1])
                if not it1:
                    continue
                clip, lim = finish_clip(cut_item(r1[0], syn.sr, it1[0]), syn.sr)
                if clip is not None:
                    bank.add("w", w, clip, lim)
            continue
        for w, it in zip(group, items[:-1]):
            clip, lim = finish_clip(cut_item(audio, syn.sr, it), syn.sr)
            dur = 0 if clip is None else len(clip) / OUT_SR
            n_chars = len(spoken(w).replace(" ", ""))
            if clip is None or dur > 0.28 + 0.11 * n_chars + 0.25 * spoken(w).count(" "):
                # suspicious (empty / far too long): re-roll in isolation
                best = clip
                for _try in range(2):
                    r1 = syn.run(f"{spoken(w)}, over.", words=True)
                    it1 = split_items(r1[1]) if r1 else []
                    if not it1:
                        continue
                    c2, l2 = finish_clip(cut_item(r1[0], syn.sr, it1[0]), syn.sr)
                    if c2 is not None and (best is None or len(c2) < len(best)):
                        best, lim = c2, l2
                clip = best
                if clip is None:
                    bad.append(("word", w, "empty"))
                    continue
            bank.add("w", w, clip, lim)
        if nsent % 25 == 0:
            el = time.time() - t0
            log(f"[{spec.id}] words {len(bank.words)}/{len(todo)}  bank {bank.nbytes/1e6:.2f} MB  {el:.0f}s")

    # ---- write
    out.mkdir(parents=True, exist_ok=True)
    (out / f"{spec.id}.bank").write_bytes(b"".join(bank.chunks))
    meta = {
        "voice_id": spec.id,
        "sample_rate": OUT_SR,
        "format": "pcm_s16le",
        "gender": spec.gender,
        "accent": spec.accent,
        "roles": spec.roles,
        "digits": DIGIT_MAP,
        "words": bank.words,
        "phrases": bank.phrases,
    }
    (out / f"{spec.id}.json").write_text(json.dumps(meta, separators=(",", ":")), encoding="utf-8")
    log(f"[{spec.id}] DONE {len(bank.words)} words + {len(bank.phrases)} phrases = "
        f"{bank.nbytes/1e6:.2f} MB in {time.time()-t0:.0f}s (limiter on {bank.limited} clips, "
        f"{len(bad)} anomalies)")
    for b in bad[:15]:
        log(f"[{spec.id}]   anomaly: {b}")
    return spec.id, len(bank.words), len(bank.phrases), bank.nbytes


def redo_tokens(spec: VoiceSpec, tokens: list, pron: dict, out: Path, models_dir: Path, threads: int):
    """Re-synthesise selected tokens (e.g. after fixing a respelling in pronunciations.json) and
    rewrite the existing bank in place (compacted).  Each token is read in list context with the
    carrier "<token>, <token>, over." and the first instance is kept."""
    meta = json.loads((out / f"{spec.id}.json").read_text())
    pcm = np.fromfile(out / f"{spec.id}.bank", dtype="<i2")
    syn = Synth(spec, models_dir, threads)
    new = {}
    for t in tokens:
        text = pron.get(t, t)
        r = syn.run(f"{text}, {text}, over.", words=True)
        items = split_items(r[1]) if r else []
        if len(items) < 3:
            log(f"[{spec.id}] redo {t}: failed"); continue
        clip, lim = finish_clip(cut_item(r[0], syn.sr, items[0]), syn.sr)
        if clip is not None:
            new[t] = to_i16(clip)
    chunks, pos = [], 0
    def put(arr):
        nonlocal pos
        chunks.append(arr.tobytes()); off = pos; pos += len(arr); return [off, int(len(arr))]
    words = {}
    for k, (o, l) in meta["words"].items():
        words[k] = put(new[k] if k in new else pcm[o:o + l])
    for k, v in new.items():
        if k not in words:
            words[k] = put(v)
    phrases = {k: put(pcm[o:o + l]) for k, (o, l) in meta["phrases"].items()}
    meta["words"], meta["phrases"] = words, phrases
    (out / f"{spec.id}.bank").write_bytes(b"".join(chunks))
    (out / f"{spec.id}.json").write_text(json.dumps(meta, separators=(",", ":")), encoding="utf-8")
    log(f"[{spec.id}] redid {sorted(new)}; bank {pos*2/1e6:.2f} MB")


def write_voices_index(out: Path):
    entries = []
    for spec in VOICES:
        j = out / f"{spec.id}.json"
        if j.exists() and (out / f"{spec.id}.bank").exists():
            entries.append({"id": spec.id, "gender": spec.gender, "accent": spec.accent,
                            "roles": spec.roles, "description": spec.description})
    (out / "voices.json").write_text(json.dumps(entries, indent=2) + "\n", encoding="utf-8")
    return entries


def _job(args):
    return build_voice(*args)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--voices", default="all", help="comma separated voice ids, or 'all' (default)")
    ap.add_argument("--vocab", default=str(HERE / "vocab.txt"))
    ap.add_argument("--phrases", default=str(HERE / "phrases.txt"))
    ap.add_argument("--pron", default=str(HERE / "pronunciations.json"))
    ap.add_argument("--out", default=str(HERE / ".." / ".." / "assets" / "audio"))
    ap.add_argument("--models", default=str(HERE / "models"), help="model cache dir (git-ignored)")
    ap.add_argument("--limit", type=int, default=0, help="only the first N words (and N/4 phrases): fast test")
    ap.add_argument("--max-mb", type=float, default=9.8, help="size budget per bank (decimal MB)")
    ap.add_argument("--phrase-mb", type=float, default=2.6, help="part of the budget reserved for phrases")
    ap.add_argument("--jobs", type=int, default=1, help="voices generated in parallel processes")
    ap.add_argument("--dump", default="", help="debug: write raw carrier WAVs here")
    ap.add_argument("--redo", default="", help="comma separated tokens to re-synthesise in existing banks "
                                               "(after editing pronunciations.json)")
    ap.add_argument("--list", action="store_true")
    a = ap.parse_args()

    if a.list:
        for v in VOICES:
            print(f"{v.id:16s} {v.model:40s} {v.gender} {v.accent:9s} {','.join(v.roles)}")
        return
    ids = [v.id for v in VOICES] if a.voices == "all" else [s.strip() for s in a.voices.split(",") if s.strip()]
    for i in ids:
        if i not in VOICE_BY_ID:
            sys.exit(f"unknown voice {i}; use --list")
    words = read_lines(Path(a.vocab))
    phrases = read_lines(Path(a.phrases))
    pron = {k: v for k, v in json.loads(Path(a.pron).read_text()).items() if not k.startswith("_")}
    if a.limit:
        words = words[: a.limit]
        phrases = phrases[: max(2, a.limit // 4)]
    out = Path(a.out).resolve()
    models = Path(a.models).resolve()
    if a.redo:
        for i in ids:
            redo_tokens(VOICE_BY_ID[i], [t for t in a.redo.split(",") if t], pron, out, models, 0)
        return
    dump = Path(a.dump) if a.dump else None
    cores = os.cpu_count() or 4
    threads = 0 if a.jobs <= 1 else max(1, cores // a.jobs)
    log(f"voices={ids} words={len(words)} phrases={len(phrases)} out={out} jobs={a.jobs}")
    jobs = [(VOICE_BY_ID[i], words, phrases, pron, out, models, a.max_mb, a.phrase_mb, threads, dump)
            for i in ids]
    if a.jobs <= 1:
        res = [_job(j) for j in jobs]
    else:
        with mp.get_context("spawn").Pool(a.jobs) as pool:
            res = pool.map(_job, jobs, chunksize=1)
    write_voices_index(out)
    for vid, nw, np_, nb in res:
        print(f"{vid:16s} words={nw:4d} phrases={np_:3d} size={nb/1e6:.2f} MB")


if __name__ == "__main__":
    main()
