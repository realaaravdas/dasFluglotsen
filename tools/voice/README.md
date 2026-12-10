# Radio voice bank pipeline

Generates the neural-TTS word banks used by the game's radio audio engine
(`assets/audio/*.bank` + `*.json`, format documented in `assets/audio/README.md`).
It uses [Piper](https://github.com/OHF-Voice/piper1-gpl) (VITS neural TTS, CPU only) with the
open `rhasspy/piper-voices` English voices.  No formant/robotic synthesis is involved.

## Run

```sh
cd tools/voice
python3 -m venv venv && ./venv/bin/pip install -r requirements.txt     # venv/ is git-ignored

./venv/bin/python extract_vocab.py                  # rescan src/ -> vocab.txt, phrases.txt
./venv/bin/python generate_voices.py --jobs 4       # all 8 voices (downloads ~700 MB of models
                                                    #   into tools/voice/models/, git-ignored)
./venv/bin/python generate_voices.py --voices us_m_ryan --limit 40   # quick test, ~1 min
./venv/bin/python preview.py --all                  # stitched sample WAVs -> tools/voice/preview_out/
./venv/bin/python verify_banks.py [--asr]           # numeric checks (+ Whisper transcription check)
```

Options of `generate_voices.py`: `--voices id,id|all`, `--vocab`, `--phrases`, `--pron`, `--out`
(default `assets/audio`), `--models`, `--limit N` (first N words / N/4 phrases), `--max-mb`
(size budget per bank, default 9.8 decimal MB), `--phrase-mb` (part of it for phrases, default 2.6),
`--jobs`, `--dump DIR` (raw carrier sentences), `--list`, `--redo tok1,tok2` (re-synthesise single
tokens inside existing banks after editing `pronunciations.json`).
A full run takes roughly 15-30 min per voice on a loaded 4-core box (phrases first, then words in
priority order until the byte budget is used up, so lower-priority vocabulary is dropped).

## Files

| file | purpose |
|---|---|
| `extract_vocab.py` | scans `src/` (chat_engine, captions, story, sim/mod.rs, state/mod.rs, airline telephony names in `data/airlines.rs`, airport cities) + hand lists (digits, NATO, numbers, ATC words, swear words, ...) -> `vocab.txt` (priority order), `phrases.txt`, `vocab_freq.tsv` |
| `pronunciations.json` | token -> respelling given to the TTS front-end (abbreviations, odd airline names) |
| `generate_voices.py` | the generator (voice table `VOICES` at the top: model, gender, accent, roles, rate/noise) |
| `stitch.py` | text -> clip sequence helper (same greedy phrase/word logic the engine should use) |
| `preview.py` | stitch a sample transmission + quick ffmpeg radio filter -> WAV |
| `verify_banks.py` | loudness / clipping / silence / edge checks, optional Whisper round-trip |

## How the clips are made

* Words are read as comma separated lists ("alpha, bravo, charlie, delta, over.") so each word has
  natural mid-utterance prosody; Piper's phoneme-duration export (needs the `onnx` package) gives a
  forced alignment, the cut is refined to the quietest sample near the boundary, then trimmed.
* Phrases are synthesised as single sentences (continuation intonation for lead-ins such as
  "hold short of" and for digit groups, falling intonation otherwise).
* Everything is resampled 22.05 -> 16 kHz, fades 10 ms, normalised to -20 dBFS RMS with a soft
  peak limiter (no clip exceeds 0.97 FS).  No radio effect is baked in.
* Aviation pronunciation: `tree`, `fower`, `fife`, `niner` are separate tokens next to the plain
  `three`, `four`, `five`, `nine`.

## Known limits

* Each bank holds ~410-670 word tokens + 73-112 phrases (10 MB cap; clips average ~0.45 s).  The first 412
  tokens (digits, numbers, NATO, call words, airline telephony, core ATC, swear words) exist in every bank.
* Quality order (round-trip ASR, isolated words): ryan > lessac > kristin/hfc/alan > joe/cori > northern.
  Medium models are less crisp on some isolated words (e.g. `runway`, `unable`, `niner`); use the high
  voices for controllers.
* `fower` (ICAO 'FOW-er') is sometimes heard as 'four/fire' by ASR; the plain `four` token is also present.
