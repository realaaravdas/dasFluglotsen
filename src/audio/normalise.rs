//! Caption text -> spoken token sequence (aviation phraseology).
//!
//! Tokens are lowercase letters/digits/apostrophes, matching the vocabulary of the voice banks
//! (`zero one two tree fower fife six seven eight niner`, `hundred thousand point`, NATO alphabet, ...).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brk {
    Comma,
    Sentence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// A spoken word. `upper` tells that the source token was written in capitals (acronyms may be spelled out).
    Word { tok: String, upper: bool },
    Break(Brk),
}

pub const NATO: [&str; 26] = [
    "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliett", "kilo", "lima", "mike", "november", "oscar",
    "papa", "quebec", "romeo", "sierra", "tango", "uniform", "victor", "whiskey", "xray", "yankee", "zulu",
];

pub const DIGIT_WORDS: [&str; 10] = ["zero", "one", "two", "tree", "fower", "fife", "six", "seven", "eight", "niner"];

pub fn is_digit_word(w: &str) -> bool {
    matches!(
        w,
        "zero" | "one" | "two" | "three" | "tree" | "four" | "fower" | "five" | "fife" | "six" | "seven" | "eight" | "nine" | "niner"
    )
}

/// Pronounced acronyms that are NOT spelled out when missing from a bank is handled by the synth; this list
/// is the other way round: acronyms that should always be spelled letter by letter.
pub const SPELLED_ACRONYMS: &[&str] = &[
    "ils", "arff", "vhf", "atc", "ifr", "vfr", "gps", "apu", "tcas", "dme", "vor", "ndb", "utc", "uhf", "rnav", "rvr", "agl", "msl", "ual", "dal", "aal",
    "swa", "baw", "dlh", "afr", "klm", "wx", "ac", "tug", "fire",
];

fn push_word(out: &mut Vec<Item>, w: &str, upper: bool) {
    if !w.is_empty() {
        out.push(Item::Word { tok: w.to_string(), upper });
    }
}

fn push_break(out: &mut Vec<Item>, b: Brk) {
    match out.last_mut() {
        None => {}
        Some(Item::Break(prev)) => {
            if b == Brk::Sentence {
                *prev = Brk::Sentence;
            }
        }
        Some(_) => out.push(Item::Break(b)),
    }
}

fn push_digits(out: &mut Vec<Item>, digits: &str) {
    for ch in digits.chars() {
        if let Some(d) = ch.to_digit(10) {
            push_word(out, DIGIT_WORDS[d as usize], false);
        }
    }
}

fn push_nato(out: &mut Vec<Item>, ch: char) {
    let c = ch.to_ascii_lowercase();
    if c.is_ascii_lowercase() {
        push_word(out, NATO[(c as u8 - b'a') as usize], false);
    }
}

/// 3000 -> "tree thousand", 2500 -> "two thousand fife hundred", 12000 -> "one two thousand", 500 -> "fife hundred".
fn push_amount(out: &mut Vec<Item>, n: u32) {
    if n >= 1000 {
        let th = n / 1000;
        let rest = n % 1000;
        push_digits(out, &th.to_string());
        push_word(out, "thousand", false);
        if rest >= 100 {
            push_digits(out, &(rest / 100).to_string());
            push_word(out, "hundred", false);
        }
    } else if n >= 100 {
        push_digits(out, &(n / 100).to_string());
        push_word(out, "hundred", false);
    } else {
        push_digits(out, &n.to_string());
    }
}

fn clean_text(text: &str) -> String {
    let mut s = String::with_capacity(text.len() + 8);
    let t = strip_speaker_prefix(text);
    let t = t.replace("+/-", " plus or minus ");
    for ch in t.chars() {
        match ch {
            '\u{2014}' | '\u{2013}' => s.push_str(" , "),
            '\u{2026}' => s.push('.'),
            '&' => s.push_str(" and "),
            '+' => s.push_str(" plus "),
            '/' => s.push(' '),
            '\u{00b0}' => s.push_str(" degrees "),
            '%' => s.push_str(" percent "),
            '\u{00e4}' | '\u{00c4}' => s.push('a'),
            '\u{00f6}' | '\u{00d6}' => s.push('o'),
            '\u{00fc}' | '\u{00dc}' => s.push('u'),
            '\u{00df}' => s.push_str("ss"),
            '\u{2019}' | '\u{2018}' => s.push('\''),
            c if c.is_ascii_alphanumeric() || ".,!?;:'-#_".contains(c) => s.push(c),
            _ => s.push(' '),
        }
    }
    s
}

/// "Ramp Crew: hold the line" -> "hold the line". Only short, capitalised labels are removed.
pub fn strip_speaker_prefix(text: &str) -> &str {
    if let Some(i) = text.find(": ") {
        let prefix = &text[..i];
        let words: Vec<&str> = prefix.split_whitespace().collect();
        let lc = prefix.to_lowercase();
        let capitalised = words
            .iter()
            .all(|w| w.chars().next().map(|c| c.is_uppercase() || c.is_ascii_digit() || c == '#').unwrap_or(false));
        if !words.is_empty()
            && words.len() <= 4
            && capitalised
            && !lc.contains("alert")
            && !lc.contains("warning")
            && !prefix.contains(|c| ",.!?;".contains(c))
        {
            return &text[i + 2..];
        }
    }
    text
}

struct Tok {
    core: String,
    brk: Option<Brk>,
}

fn tokenize(clean: &str) -> Vec<Tok> {
    let mut v = Vec::new();
    for raw in clean.split_whitespace() {
        let mut core = raw.trim_start_matches(|c: char| "'\".,!?;:-".contains(c) && c != '#');
        let mut brk = None;
        loop {
            let Some(last) = core.chars().last() else { break };
            match last {
                '.' | '!' | '?' | ';' | ':' => {
                    brk = Some(Brk::Sentence);
                    core = &core[..core.len() - 1];
                }
                ',' => {
                    if brk.is_none() {
                        brk = Some(Brk::Comma);
                    }
                    core = &core[..core.len() - 1];
                }
                '-' | '\'' => {
                    core = &core[..core.len() - 1];
                }
                _ => break,
            }
        }
        if core.is_empty() {
            if let Some(b) = brk.or_else(|| if raw.contains(',') { Some(Brk::Comma) } else { None }) {
                v.push(Tok { core: String::new(), brk: Some(b) });
            }
            continue;
        }
        v.push(Tok { core: core.to_string(), brk });
    }
    v
}

fn is_all_digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

fn runway_side(c: char) -> Option<&'static str> {
    match c {
        'L' => Some("left"),
        'R' => Some("right"),
        'C' => Some("center"),
        _ => None,
    }
}

fn abbreviation(lc: &str) -> Option<&'static str> {
    Some(match lc {
        "kt" | "kts" | "kt." => "knots",
        "ft" => "feet",
        "nm" => "miles",
        "km" => "kilometers",
        "rwy" => "runway",
        "twy" => "taxiway",
        "twr" => "tower",
        "info" => "information",
        "approx" => "approximately",
        "vs" => "versus",
        "ok" => "okay",
        "tw" => "taxiway",
        "mins" => "minutes",
        "min" => "minimum",
        "ap" => "airport",
        "wx" => "weather",
        "gnd" => "ground",
        "dep" => "departure",
        "app" => "approach",
        _ => return None,
    })
}

fn expand_core(core: &str, prev: &str, next: &str, out: &mut Vec<Item>) {
    // identifiers with underscores: "G_5" -> "gate five", "TW_A" -> "taxiway alpha"
    if core.contains('_') {
        let parts: Vec<&str> = core.split('_').filter(|p| !p.is_empty()).collect();
        for (i, p) in parts.iter().enumerate() {
            if i == 0 && parts.len() > 1 {
                match *p {
                    "G" | "g" => {
                        push_word(out, "gate", false);
                        continue;
                    }
                    "TW" | "tw" => {
                        push_word(out, "taxiway", false);
                        continue;
                    }
                    _ => {}
                }
            }
            expand_core(p, prev, "", out);
        }
        return;
    }
    // hyphenated words
    if core.contains('-') {
        let lc = core.to_lowercase();
        if lc == "x-ray" {
            push_word(out, "xray", false);
            return;
        }
        let parts: Vec<&str> = core.split('-').filter(|p| !p.is_empty()).collect();
        for p in parts {
            expand_core(p, prev, "", out);
        }
        return;
    }
    // "#2" -> "number two"
    if let Some(rest) = core.strip_prefix('#') {
        push_word(out, "number", false);
        if !rest.is_empty() {
            expand_core(rest, "number", next, out);
        }
        return;
    }
    let lc = core.to_lowercase();
    let upper = core.chars().any(|c| c.is_ascii_alphabetic()) && !core.chars().any(|c| c.is_ascii_lowercase());

    // 12:30, 12:30Z, 12:30:45
    if core.contains(':') {
        let t = lc.trim_end_matches('z');
        let digits: String = t.chars().filter(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c == ':') {
            push_digits(out, &digits);
            if lc.ends_with('z') {
                push_word(out, "zulu", false);
            }
            return;
        }
    }
    // 1720Z
    if lc.len() >= 4 && lc.ends_with('z') && is_all_digits(&lc[..lc.len() - 1]) && core.ends_with('Z') {
        push_digits(out, &lc[..lc.len() - 1]);
        push_word(out, "zulu", false);
        return;
    }
    // FL240
    if lc.starts_with("fl") && lc.len() >= 4 && is_all_digits(&lc[2..]) && upper {
        push_word(out, "flight", false);
        push_word(out, "level", false);
        push_digits(out, &lc[2..]);
        return;
    }
    // runway designator 28L / 10R / 4C (runway word or capitals)
    if core.len() >= 2 && core.len() <= 3 {
        let last = core.chars().last().unwrap();
        let head = &core[..core.len() - 1];
        if is_all_digits(head) && head.len() <= 2 {
            if let Some(side) = runway_side(last) {
                push_digits(out, head);
                push_word(out, side, false);
                return;
            }
        }
    }
    // decimals: frequencies, altimeter settings, plain decimals
    if let Some((ip, fp)) = core.split_once('.') {
        if is_all_digits(ip) && is_all_digits(fp) {
            let iv: u32 = ip.parse().unwrap_or(0);
            let altimeter = (ip.len() == 2 && (28..=31).contains(&iv) && fp.len() == 2) || matches!(prev, "altimeter" | "qnh");
            if altimeter {
                push_digits(out, ip);
                push_digits(out, fp);
            } else {
                let mut frac = fp.to_string();
                if ip.len() == 3 && (118..=137).contains(&iv) {
                    while frac.len() > 1 && frac.ends_with('0') {
                        frac.pop();
                    }
                }
                push_digits(out, ip);
                push_word(out, "point", false);
                push_digits(out, &frac);
            }
            return;
        }
    }
    // 3,000 / 12,500
    if core.contains(',') {
        let stripped: String = core.chars().filter(|c| *c != ',').collect();
        if is_all_digits(&stripped) {
            let n: u32 = stripped.parse().unwrap_or(0);
            if n % 100 == 0 && n > 0 && n <= 99_000 {
                push_amount(out, n);
            } else {
                push_digits(out, &stripped);
            }
            return;
        }
    }
    // plain integers
    if is_all_digits(core) {
        let n: u64 = core.parse().unwrap_or(u64::MAX);
        let feet = matches!(next, "feet" | "ft" | "foot");
        if feet && n >= 100 && n % 100 == 0 && n <= 99_000 {
            push_amount(out, n as u32);
        } else {
            push_digits(out, core);
        }
        return;
    }
    // letter/digit mixes: T12, A1, 14B, N123AB, UAL889
    if core.chars().any(|c| c.is_ascii_digit()) && core.chars().any(|c| c.is_ascii_alphabetic()) {
        let chars: Vec<char> = core.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let j = {
                let mut j = i;
                let dig = chars[i].is_ascii_digit();
                while j < chars.len() && chars[j].is_ascii_digit() == dig {
                    j += 1;
                }
                j
            };
            let run: String = chars[i..j].iter().collect();
            if chars[i].is_ascii_digit() {
                push_digits(out, &run);
            } else if run.len() <= 3 && run.chars().all(|c| c.is_ascii_uppercase()) || run.len() == 1 {
                for ch in run.chars() {
                    push_nato(out, ch);
                }
            } else {
                push_word(out, &run.to_lowercase(), false);
            }
            i = j;
        }
        return;
    }
    // single letters: taxiway / designator, except the article "A" and the pronoun "I"
    if core.len() == 1 {
        let ch = core.chars().next().unwrap();
        if ch.is_ascii_uppercase() {
            let designator_ctx = matches!(prev, "taxiway" | "via" | "runway" | "and" | "taxi" | "on" | "bravo" | "alpha" | "gate" | "stand" | "intersection" | "short" | "of" | "to" | "cross");
            let article = ch == 'A' && !designator_ctx && next.chars().next().map(|c| c.is_ascii_lowercase()).unwrap_or(false) && !matches!(next, "left" | "right" | "center");
            if ch == 'I' {
                push_word(out, "i", false);
            } else if article {
                push_word(out, "a", false);
            } else {
                push_nato(out, ch);
            }
            return;
        }
        if ch.is_ascii_alphabetic() {
            push_word(out, &lc, false);
            return;
        }
    }
    if let Some(a) = abbreviation(&lc) {
        push_word(out, a, false);
        return;
    }
    let word: String = lc.chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '\'').collect();
    push_word(out, &word, upper && core.len() >= 2);
}

/// Normalise caption text into the spoken item sequence.
pub fn normalise(text: &str) -> Vec<Item> {
    let clean = clean_text(text);
    let toks = tokenize(&clean);
    let mut out: Vec<Item> = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        if !t.core.is_empty() {
            let prev = match out.iter().rev().find_map(|it| if let Item::Word { tok, .. } = it { Some(tok.as_str()) } else { None }) {
                Some(p) if !matches!(out.last(), Some(Item::Break(_))) => p.to_string(),
                _ => String::new(),
            };
            let next = toks.get(i + 1).map(|n| n.core.to_lowercase()).unwrap_or_default();
            expand_core(&t.core, &prev, &next, &mut out);
        }
        if let Some(b) = t.brk {
            push_break(&mut out, b);
        }
    }
    while matches!(out.last(), Some(Item::Break(_))) {
        out.pop();
    }
    out
}

/// Convenience: just the word tokens joined by spaces (breaks become " , " / " . "), for debugging and tests.
pub fn spoken_string(text: &str) -> String {
    normalise(text)
        .iter()
        .map(|it| match it {
            Item::Word { tok, .. } => tok.clone(),
            Item::Break(Brk::Comma) => ",".to_string(),
            Item::Break(Brk::Sentence) => ".".to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &str) -> String {
        normalise(s)
            .iter()
            .filter_map(|i| if let Item::Word { tok, .. } = i { Some(tok.as_str()) } else { None })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn runway_designators() {
        assert_eq!(words("runway 28L"), "runway two eight left");
        assert_eq!(words("Runway 10R, cleared to land"), "runway one zero right cleared to land");
        assert_eq!(words("runway 4C"), "runway fower center");
        assert_eq!(words("28R"), "two eight right");
    }

    #[test]
    fn frequencies_and_altimeter() {
        assert_eq!(words("121.9"), "one two one point niner");
        assert_eq!(words("contact tower 118.10"), "contact tower one one eight point one");
        assert_eq!(words("altimeter 29.98"), "altimeter two niner niner eight");
        assert_eq!(words("QNH 30.12"), "qnh tree zero one two");
        assert_eq!(words("3.2 miles"), "tree point two miles");
    }

    #[test]
    fn flight_levels_squawk_and_times() {
        assert_eq!(words("climb FL240"), "climb flight level two fower zero");
        assert_eq!(words("squawk 7700"), "squawk seven seven zero zero");
        assert_eq!(words("at 17:25Z"), "at one seven two fife zulu");
        assert_eq!(words("1720Z"), "one seven two zero zulu");
    }

    #[test]
    fn callsigns() {
        assert_eq!(words("United 456 Heavy"), "united fower fife six heavy");
        assert_eq!(words("SPEEDBIRD 2156, cleared"), "speedbird two one fife six cleared");
        assert_eq!(words("N123AB"), "november one two tree alpha bravo");
    }

    #[test]
    fn taxiways_and_gates() {
        assert_eq!(words("taxi via A, B, hold short"), "taxi via alpha bravo hold short");
        assert_eq!(words("T12"), "tango one two");
        assert_eq!(words("Gate 14B"), "gate one fower bravo");
        assert_eq!(words("taxiway T"), "taxiway tango");
        assert_eq!(words("G_5"), "gate fife");
        assert_eq!(words("A rogue suitcase"), "a rogue suitcase");
        assert_eq!(words("taxi via A to the ramp"), "taxi via alpha to the ramp");
    }

    #[test]
    fn altitudes_and_misc() {
        assert_eq!(words("climbing 3,000 feet"), "climbing tree thousand feet");
        assert_eq!(words("passing 2,500 feet"), "passing two thousand fife hundred feet");
        assert_eq!(words("500 feet"), "fife hundred feet");
        assert_eq!(words("+/-15 kt"), "plus or minus one fife knots");
        assert_eq!(words("#2 engine"), "number two engine");
        assert_eq!(words("PAN-PAN"), "pan pan");
        assert_eq!(words("X-ray"), "xray");
        assert_eq!(words("wind 270 at 11"), "wind two seven zero at one one");
    }

    #[test]
    fn breaks_and_prefixes() {
        let v = normalise("Cleared to land, runway 28L. Wind calm!");
        assert!(v.contains(&Item::Break(Brk::Comma)));
        assert!(v.contains(&Item::Break(Brk::Sentence)));
        assert!(matches!(v.last(), Some(Item::Word { .. })), "trailing breaks removed");
        assert_eq!(words("Ramp Crew: Rogue bag recovered"), "rogue bag recovered");
        assert!(words("FOD ALERT on Runway 28R: suitcase").starts_with("fod alert on runway"));
        assert_eq!(words("Tower \u{2014} request"), "tower request");
    }

    #[test]
    fn acronyms_flagged_upper() {
        let v = normalise("ILS runway");
        assert_eq!(v[0], Item::Word { tok: "ils".into(), upper: true });
        assert_eq!(v[1], Item::Word { tok: "runway".into(), upper: false });
    }
}
