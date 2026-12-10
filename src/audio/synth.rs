//! Stitches word / phrase clips of one voice into a clean mono buffer (16 kHz, f32).

use super::bank::{VoiceBank, BANK_RATE};
use super::normalise::{Brk, Item, NATO, SPELLED_ACRONYMS};
use rand::Rng;

pub const SR: u32 = BANK_RATE;

#[derive(Debug, Clone, Default)]
pub struct SynthResult {
    pub samples: Vec<f32>,
    /// Tokens the bank could not say (skipped).
    pub missing: Vec<String>,
    pub clips: usize,
}

struct Builder {
    buf: Vec<f32>,
    cursor: usize,
    extra_pause: usize,
    last_digit: bool,
}

impl Builder {
    fn add(&mut self, clip: &[f32], gap: usize, is_digit: bool) {
        let start = if self.buf.is_empty() && self.cursor == 0 { 0 } else { self.cursor + gap + self.extra_pause };
        self.extra_pause = 0;
        if self.buf.len() < start + clip.len() {
            self.buf.resize(start + clip.len(), 0.0);
        }
        for (i, s) in clip.iter().enumerate() {
            self.buf[start + i] += *s;
        }
        self.cursor = start + clip.len();
        self.last_digit = is_digit;
    }
}

fn ms(m: f32) -> usize {
    (m * SR as f32 / 1000.0) as usize
}

/// i16 clip -> f32 at 16 kHz, resampled by `speed` (1.03 = 3 % faster and higher), levelled and edge-faded.
fn prepare(clip: &[i16], bank_sr: u32, speed: f32) -> Vec<f32> {
    let step = (bank_sr as f32 / SR as f32) * speed;
    let n = ((clip.len() as f32 / step).floor() as usize).max(1);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let p = i as f32 * step;
        let i0 = p as usize;
        let fr = p - i0 as f32;
        let a = clip.get(i0).copied().unwrap_or(0) as f32;
        let b = clip.get(i0 + 1).copied().unwrap_or(a as i16) as f32;
        out.push((a + (b - a) * fr) / 32768.0);
    }
    // gentle loudness levelling so that clips recorded at different levels sit together
    if out.len() > ms(40.0) {
        let rms = (out.iter().map(|x| x * x).sum::<f32>() / out.len() as f32).sqrt();
        if rms > 1e-4 {
            let g = (0.11 / rms).powf(0.6).clamp(0.6, 1.7);
            for s in &mut out {
                *s *= g;
            }
        }
    }
    // raised-cosine edges (crossfade into the surrounding silence / neighbours)
    let e = ms(5.0).min(out.len() / 2);
    for i in 0..e {
        let g = 0.5 - 0.5 * (std::f32::consts::PI * i as f32 / e as f32).cos();
        out[i] *= g;
        let l = out.len();
        out[l - 1 - i] *= g;
    }
    out
}

fn is_digit_tok(t: &str) -> bool {
    super::normalise::is_digit_word(t)
}

/// Render `items` with `bank`. `jitter` is the per-transmission speed/pitch factor offset (e.g. +0.02).
pub fn synthesize<R: Rng>(bank: &VoiceBank, items: &[Item], rng: &mut R, jitter: f32) -> SynthResult {
    let mut b = Builder { buf: Vec::new(), cursor: 0, extra_pause: 0, last_digit: false };
    let mut res = SynthResult::default();
    let speed_base = 1.0 + jitter;
    let mut seg: Vec<(String, bool)> = Vec::new();

    let flush = |seg: &mut Vec<(String, bool)>, b: &mut Builder, res: &mut SynthResult, rng: &mut R| {
        let mut pos = 0;
        while pos < seg.len() {
            // 1. greedy longest phrase
            let mut matched = false;
            if bank.has_phrases() {
                let maxn = bank.max_phrase_words.min(seg.len() - pos);
                for n in (2..=maxn).rev() {
                    let key = seg[pos..pos + n].iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join(" ");
                    if let Some(c) = bank.phrase(&key) {
                        let speed = speed_base * (1.0 + rng.gen_range(-0.008..0.008));
                        let clip = prepare(c, bank.sample_rate, speed);
                        let gap = ms(rng.gen_range(45.0..110.0));
                        b.add(&clip, gap, false);
                        res.clips += 1;
                        pos += n;
                        matched = true;
                        break;
                    }
                }
            }
            if matched {
                continue;
            }
            // 2. single word clip
            let (tok, upper) = seg[pos].clone();
            pos += 1;
            if let Some(c) = bank.lookup_word(&tok) {
                let speed = speed_base * (1.0 + rng.gen_range(-0.008..0.008));
                let clip = prepare(c, bank.sample_rate, speed);
                let dig = is_digit_tok(&tok);
                let gap = if dig && b.last_digit { ms(rng.gen_range(22.0..60.0)) } else { ms(rng.gen_range(40.0..120.0)) };
                b.add(&clip, gap, dig);
                res.clips += 1;
                continue;
            }
            // 3. unknown: spell short acronyms phonetically, skip everything else
            let alpha = tok.chars().all(|c| c.is_ascii_lowercase());
            if alpha && upper && (SPELLED_ACRONYMS.contains(&tok.as_str()) || tok.len() <= 3) {
                let mut spelled_any = false;
                for ch in tok.chars() {
                    let w = NATO[(ch as u8 - b'a') as usize];
                    if let Some(c) = bank.lookup_word(w) {
                        let clip = prepare(c, bank.sample_rate, speed_base);
                        b.add(&clip, ms(rng.gen_range(35.0..80.0)), false);
                        res.clips += 1;
                        spelled_any = true;
                    }
                }
                if spelled_any {
                    continue;
                }
            }
            res.missing.push(tok);
        }
        seg.clear();
    };

    for it in items {
        match it {
            Item::Word { tok, upper } => seg.push((tok.clone(), *upper)),
            Item::Break(k) => {
                flush(&mut seg, &mut b, &mut res, rng);
                b.extra_pause += match k {
                    Brk::Comma => ms(rng.gen_range(110.0..190.0)),
                    Brk::Sentence => ms(rng.gen_range(280.0..420.0)),
                };
            }
        }
    }
    flush(&mut seg, &mut b, &mut res, rng);
    res.samples = b.buf;
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::bank::test_bank;
    use crate::audio::normalise::normalise;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    const VOCAB: &[&str] = &[
        "united", "fower", "fife", "six", "runway", "two", "eight", "left", "cleared", "to", "land", "wind", "calm", "india", "lima", "sierra", "one", "zero",
    ];

    #[test]
    fn stitches_words_with_gaps_and_spells_acronyms() {
        let bank = test_bank("t1", &["pilot"], VOCAB, 180.0);
        let mut rng = StdRng::seed_from_u64(1);
        let items = normalise("United 456, runway 28L, cleared to land. Wind calm. ILS zork");
        let r = synthesize(&bank, &items, &mut rng, 0.0);
        assert!(r.samples.len() > SR as usize / 2, "len {}", r.samples.len());
        assert!(r.missing.contains(&"zork".to_string()), "unknown lower-case word skipped: {:?}", r.missing);
        assert!(!r.missing.contains(&"ils".to_string()), "ILS should be spelled via NATO: {:?}", r.missing);
        assert!(r.samples.iter().all(|s| s.is_finite() && s.abs() < 3.0));
        // 13 words + 3 spelled letters
        assert!(r.clips >= 16, "clips {}", r.clips);
    }

    #[test]
    fn jitter_changes_length() {
        let bank = test_bank("t1", &["pilot"], VOCAB, 180.0);
        let items = normalise("runway two eight left cleared to land");
        let a = synthesize(&bank, &items, &mut StdRng::seed_from_u64(5), 0.03).samples.len();
        let b = synthesize(&bank, &items, &mut StdRng::seed_from_u64(5), -0.03).samples.len();
        assert!(a < b);
    }

    #[test]
    fn phrases_win_over_words() {
        let mut bank = test_bank("t2", &["pilot"], VOCAB, 180.0);
        // add a phrase clip
        let phrase_pcm: Vec<i16> = (0..8000).map(|i| ((i as f32 * 0.05).sin() * 8000.0) as i16).collect();
        let mut words = std::collections::HashMap::new();
        words.insert("cleared".to_string(), (0usize, 2000usize));
        let mut phrases = std::collections::HashMap::new();
        phrases.insert("cleared to land".to_string(), (0usize, 8000usize));
        bank = crate::audio::bank::VoiceBank::from_parts(bank.meta.clone(), SR, phrase_pcm, words, phrases);
        let items = normalise("cleared to land");
        let r = synthesize(&bank, &items, &mut StdRng::seed_from_u64(2), 0.0);
        assert_eq!(r.clips, 1);
        assert!(r.missing.is_empty());
    }
}
