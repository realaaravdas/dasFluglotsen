#include "Dfl/comms_normalise.h"
#include <cstdint>
#include <cstdlib>

namespace dfl {
namespace {

const char* const NATO[26] = {"alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliett", "kilo", "lima", "mike",
                              "november", "oscar", "papa", "quebec", "romeo", "sierra", "tango", "uniform", "victor", "whiskey", "xray", "yankee", "zulu"};
const char* const DIGIT_WORDS[10] = {"zero", "one", "two", "tree", "fower", "fife", "six", "seven", "eight", "niner"};

bool is_digit_c(char c) { return c >= '0' && c <= '9'; }
bool is_upper_c(char c) { return c >= 'A' && c <= 'Z'; }
bool is_lower_c(char c) { return c >= 'a' && c <= 'z'; }
bool is_alpha_c(char c) { return is_upper_c(c) || is_lower_c(c); }
bool is_alnum_c(char c) { return is_alpha_c(c) || is_digit_c(c); }
char lower_c(char c) { return is_upper_c(c) ? static_cast<char>(c + 32) : c; }
std::string lower(const std::string& s) { std::string r = s; for (char& c : r) c = lower_c(c); return r; }
bool all_digits(const std::string& s) { if (s.empty()) return false; for (char c : s) if (!is_digit_c(c)) return false; return true; }
bool ends_with(const std::string& s, char c) { return !s.empty() && s.back() == c; }
bool starts_with(const std::string& s, const char* p) { size_t n = 0; while (p[n]) ++n; return s.size() >= n && s.compare(0, n, p) == 0; }
bool contains_c(const std::string& s, char c) { return s.find(c) != std::string::npos; }

void push_word(std::vector<SpeechItem>& out, const std::string& w, bool upper) {
    if (w.empty()) return;
    SpeechItem it; it.kind = SpeechItem::Kind::Word; it.tok = w; it.upper = upper; out.push_back(it);
}
void push_break(std::vector<SpeechItem>& out, SpeechItem::Kind b) {
    if (out.empty()) return;
    SpeechItem& last = out.back();
    if (last.kind != SpeechItem::Kind::Word) { if (b == SpeechItem::Kind::Sentence) last.kind = SpeechItem::Kind::Sentence; return; }
    SpeechItem it; it.kind = b; out.push_back(it);
}
void push_digits(std::vector<SpeechItem>& out, const std::string& digits) {
    for (char c : digits) if (is_digit_c(c)) push_word(out, DIGIT_WORDS[c - '0'], false);
}
void push_nato(std::vector<SpeechItem>& out, char ch) {
    char c = lower_c(ch);
    if (is_lower_c(c)) push_word(out, NATO[c - 'a'], false);
}
void push_amount(std::vector<SpeechItem>& out, uint32_t n) {
    if (n >= 1000) {
        uint32_t th = n / 1000, rest = n % 1000;
        push_digits(out, std::to_string(th)); push_word(out, "thousand", false);
        if (rest >= 100) { push_digits(out, std::to_string(rest / 100)); push_word(out, "hundred", false); }
    } else if (n >= 100) {
        push_digits(out, std::to_string(n / 100)); push_word(out, "hundred", false);
    } else {
        push_digits(out, std::to_string(n));
    }
}

// ---- UTF-8 helpers ----------------------------------------------------------------------------------------------
std::vector<uint32_t> decode_utf8(const std::string& s) {
    std::vector<uint32_t> cps;
    for (size_t i = 0; i < s.size();) {
        unsigned char c = static_cast<unsigned char>(s[i]);
        uint32_t cp; int n;
        if (c < 0x80) { cp = c; n = 1; }
        else if ((c >> 5) == 0x6) { cp = c & 0x1F; n = 2; }
        else if ((c >> 4) == 0xE) { cp = c & 0x0F; n = 3; }
        else if ((c >> 3) == 0x1E) { cp = c & 0x07; n = 4; }
        else { cp = 0xFFFD; n = 1; }
        for (int k = 1; k < n && i + k < s.size(); ++k) cp = (cp << 6) | (static_cast<unsigned char>(s[i + k]) & 0x3F);
        cps.push_back(cp); i += static_cast<size_t>(n);
    }
    return cps;
}
bool cp_is_uppercase(uint32_t cp) {
    if (cp < 0x80) return is_upper_c(static_cast<char>(cp));
    if (cp >= 0xC0 && cp <= 0xDE && cp != 0xD7) return true;     // Latin-1 capitals
    if (cp >= 0x391 && cp <= 0x3A9) return true;                 // Greek capitals
    if (cp >= 0x410 && cp <= 0x42F) return true;                 // Cyrillic capitals
    return false;
}

std::vector<std::string> split_whitespace(const std::string& s) {
    std::vector<std::string> v; size_t i = 0;
    while (i < s.size()) {
        while (i < s.size() && (s[i] == ' ' || s[i] == '\t' || s[i] == '\n' || s[i] == '\r' || s[i] == '\f' || s[i] == '\v')) ++i;
        size_t j = i;
        while (j < s.size() && !(s[j] == ' ' || s[j] == '\t' || s[j] == '\n' || s[j] == '\r' || s[j] == '\f' || s[j] == '\v')) ++j;
        if (j > i) v.push_back(s.substr(i, j - i));
        i = j;
    }
    return v;
}

std::string replace_all(const std::string& s, const std::string& from, const std::string& to) {
    std::string r; size_t i = 0;
    while (i < s.size()) {
        if (s.compare(i, from.size(), from) == 0) { r += to; i += from.size(); } else r += s[i++];
    }
    return r;
}

std::string clean_text(const std::string& text) {
    std::string t = speech_strip_speaker_prefix(text);
    t = replace_all(t, "+/-", " plus or minus ");
    std::string s;
    for (uint32_t ch : decode_utf8(t)) {
        switch (ch) {
            case 0x2014: case 0x2013: s += " , "; break;
            case 0x2026: s += '.'; break;
            case '&': s += " and "; break;
            case '+': s += " plus "; break;
            case '/': s += ' '; break;
            case 0xB0: s += " degrees "; break;
            case '%': s += " percent "; break;
            case 0xE4: case 0xC4: s += 'a'; break;
            case 0xF6: case 0xD6: s += 'o'; break;
            case 0xFC: case 0xDC: s += 'u'; break;
            case 0xDF: s += "ss"; break;
            case 0x2019: case 0x2018: s += '\''; break;
            default:
                if (ch < 0x80 && (is_alnum_c(static_cast<char>(ch)) || ch == '.' || ch == ',' || ch == '!' || ch == '?' || ch == ';' || ch == ':' || ch == '\'' || ch == '-' || ch == '#' || ch == '_'))
                    s += static_cast<char>(ch);
                else s += ' ';
        }
    }
    return s;
}

struct Tok { std::string core; int brk = 0; };   // brk: 0 none, 1 comma, 2 sentence

std::vector<Tok> tokenize(const std::string& clean) {
    std::vector<Tok> v;
    for (const std::string& raw : split_whitespace(clean)) {
        size_t b = 0;
        while (b < raw.size() && (raw[b] == '\'' || raw[b] == '"' || raw[b] == '.' || raw[b] == ',' || raw[b] == '!' || raw[b] == '?' || raw[b] == ';' || raw[b] == ':' || raw[b] == '-')) ++b;
        std::string core = raw.substr(b);
        int brk = 0;
        for (;;) {
            if (core.empty()) break;
            char last = core.back();
            if (last == '.' || last == '!' || last == '?' || last == ';' || last == ':') { brk = 2; core.pop_back(); }
            else if (last == ',') { if (brk == 0) brk = 1; core.pop_back(); }
            else if (last == '-' || last == '\'') core.pop_back();
            else break;
        }
        if (core.empty()) {
            int bb = brk ? brk : (contains_c(raw, ',') ? 1 : 0);
            if (bb) { Tok t; t.brk = bb; v.push_back(t); }
            continue;
        }
        Tok t; t.core = core; t.brk = brk; v.push_back(t);
    }
    return v;
}

const char* runway_side(char c) { return c == 'L' ? "left" : c == 'R' ? "right" : c == 'C' ? "center" : nullptr; }

const char* abbreviation(const std::string& lc) {
    static const struct { const char* k; const char* v; } T[] = {
        {"kt", "knots"}, {"kts", "knots"}, {"kt.", "knots"}, {"ft", "feet"}, {"nm", "miles"}, {"km", "kilometers"}, {"rwy", "runway"},
        {"twy", "taxiway"}, {"twr", "tower"}, {"info", "information"}, {"approx", "approximately"}, {"vs", "versus"}, {"ok", "okay"},
        {"tw", "taxiway"}, {"mins", "minutes"}, {"min", "minimum"}, {"ap", "airport"}, {"wx", "weather"}, {"gnd", "ground"},
        {"dep", "departure"}, {"app", "approach"}};
    for (const auto& e : T) if (lc == e.k) return e.v;
    return nullptr;
}

uint64_t parse_u64_or(const std::string& s, uint64_t dflt) {
    // Rust `parse::<u64>()`: digits only, error on overflow
    if (s.empty()) return dflt;
    uint64_t v = 0;
    for (char c : s) {
        if (!is_digit_c(c)) return dflt;
        uint64_t d = static_cast<uint64_t>(c - '0');
        if (v > (UINT64_MAX - d) / 10) return dflt;
        v = v * 10 + d;
    }
    return v;
}
uint32_t parse_u32_or0(const std::string& s) {
    uint64_t v = parse_u64_or(s, UINT64_MAX);
    return v > UINT32_MAX ? 0u : static_cast<uint32_t>(v);
}

std::vector<std::string> split_nonempty(const std::string& s, char sep) {
    std::vector<std::string> v; std::string cur;
    for (char c : s) { if (c == sep) { if (!cur.empty()) v.push_back(cur); cur.clear(); } else cur += c; }
    if (!cur.empty()) v.push_back(cur);
    return v;
}

void expand_core(const std::string& core, const std::string& prev, const std::string& next, std::vector<SpeechItem>& out) {
    if (contains_c(core, '_')) {
        std::vector<std::string> parts = split_nonempty(core, '_');
        for (size_t i = 0; i < parts.size(); ++i) {
            const std::string& p = parts[i];
            if (i == 0 && parts.size() > 1) {
                if (p == "G" || p == "g") { push_word(out, "gate", false); continue; }
                if (p == "TW" || p == "tw") { push_word(out, "taxiway", false); continue; }
            }
            expand_core(p, prev, "", out);
        }
        return;
    }
    if (contains_c(core, '-')) {
        if (lower(core) == "x-ray") { push_word(out, "xray", false); return; }
        for (const std::string& p : split_nonempty(core, '-')) expand_core(p, prev, "", out);
        return;
    }
    if (core[0] == '#') {
        std::string rest = core.substr(1);
        push_word(out, "number", false);
        if (!rest.empty()) expand_core(rest, "number", next, out);
        return;
    }
    const std::string lc = lower(core);
    bool any_alpha = false, any_lower = false;
    for (char c : core) { if (is_alpha_c(c)) any_alpha = true; if (is_lower_c(c)) any_lower = true; }
    const bool upper = any_alpha && !any_lower;

    if (contains_c(core, ':')) {
        std::string t = lc; while (!t.empty() && t.back() == 'z') t.pop_back();
        std::string digits; bool okc = true;
        for (char c : t) { if (is_digit_c(c)) digits += c; else if (c != ':') okc = false; }
        if (!digits.empty() && okc) {
            push_digits(out, digits);
            if (ends_with(lc, 'z')) push_word(out, "zulu", false);
            return;
        }
    }
    if (lc.size() >= 4 && ends_with(lc, 'z') && all_digits(lc.substr(0, lc.size() - 1)) && ends_with(core, 'Z')) {
        push_digits(out, lc.substr(0, lc.size() - 1)); push_word(out, "zulu", false); return;
    }
    if (starts_with(lc, "fl") && lc.size() >= 4 && all_digits(lc.substr(2)) && upper) {
        push_word(out, "flight", false); push_word(out, "level", false); push_digits(out, lc.substr(2)); return;
    }
    if (core.size() >= 2 && core.size() <= 3) {
        char last = core.back(); std::string head = core.substr(0, core.size() - 1);
        if (all_digits(head) && head.size() <= 2) {
            if (const char* side = runway_side(last)) { push_digits(out, head); push_word(out, side, false); return; }
        }
    }
    size_t dot = core.find('.');
    if (dot != std::string::npos) {
        std::string ip = core.substr(0, dot), fp = core.substr(dot + 1);
        if (all_digits(ip) && all_digits(fp)) {
            uint32_t iv = parse_u32_or0(ip);
            bool altimeter = (ip.size() == 2 && iv >= 28 && iv <= 31 && fp.size() == 2) || prev == "altimeter" || prev == "qnh";
            if (altimeter) { push_digits(out, ip); push_digits(out, fp); }
            else {
                std::string frac = fp;
                if (ip.size() == 3 && iv >= 118 && iv <= 137) while (frac.size() > 1 && frac.back() == '0') frac.pop_back();
                push_digits(out, ip); push_word(out, "point", false); push_digits(out, frac);
            }
            return;
        }
    }
    if (contains_c(core, ',')) {
        std::string stripped; for (char c : core) if (c != ',') stripped += c;
        if (all_digits(stripped)) {
            uint32_t n = parse_u32_or0(stripped);
            if (n % 100 == 0 && n > 0 && n <= 99000) push_amount(out, n); else push_digits(out, stripped);
            return;
        }
    }
    if (all_digits(core)) {
        uint64_t n = parse_u64_or(core, UINT64_MAX);
        bool feet = next == "feet" || next == "ft" || next == "foot";
        if (feet && n >= 100 && n % 100 == 0 && n <= 99000) push_amount(out, static_cast<uint32_t>(n)); else push_digits(out, core);
        return;
    }
    bool any_digit = false; for (char c : core) if (is_digit_c(c)) any_digit = true;
    if (any_digit && any_alpha) {
        size_t i = 0;
        while (i < core.size()) {
            size_t j = i; bool dig = is_digit_c(core[i]);
            while (j < core.size() && is_digit_c(core[j]) == dig) ++j;
            std::string run = core.substr(i, j - i);
            if (is_digit_c(core[i])) push_digits(out, run);
            else {
                bool all_up = true; for (char c : run) if (!is_upper_c(c)) all_up = false;
                if ((run.size() <= 3 && all_up) || run.size() == 1) { for (char c : run) push_nato(out, c); }
                else push_word(out, lower(run), false);
            }
            i = j;
        }
        return;
    }
    if (core.size() == 1) {
        char ch = core[0];
        if (is_upper_c(ch)) {
            static const char* const CTX[] = {"taxiway", "via", "runway", "and", "taxi", "on", "bravo", "alpha", "gate", "stand", "intersection", "short", "of", "to", "cross"};
            bool designator_ctx = false; for (const char* c : CTX) if (prev == c) designator_ctx = true;
            bool article = ch == 'A' && !designator_ctx && !next.empty() && is_lower_c(next[0]) && next != "left" && next != "right" && next != "center";
            if (ch == 'I') push_word(out, "i", false);
            else if (article) push_word(out, "a", false);
            else push_nato(out, ch);
            return;
        }
        if (is_alpha_c(ch)) { push_word(out, lc, false); return; }
    }
    if (const char* a = abbreviation(lc)) { push_word(out, a, false); return; }
    std::string word; for (char c : lc) if (is_lower_c(c) || is_digit_c(c) || c == '\'') word += c;
    push_word(out, word, upper && core.size() >= 2);
}

} // namespace

bool speech_is_digit_word(const std::string& w) {
    static const char* const D[] = {"zero", "one", "two", "three", "tree", "four", "fower", "five", "fife", "six", "seven", "eight", "nine", "niner"};
    for (const char* d : D) if (w == d) return true;
    return false;
}

std::string speech_strip_speaker_prefix(const std::string& text) {
    size_t i = text.find(": ");
    if (i != std::string::npos) {
        std::string prefix = text.substr(0, i);
        std::vector<std::string> words = split_whitespace(prefix);
        std::string lc = lower(prefix);
        bool capitalised = true;
        for (const std::string& w : words) {
            std::vector<uint32_t> cps = decode_utf8(w);
            if (cps.empty()) { capitalised = false; break; }
            uint32_t c = cps[0];
            if (!(cp_is_uppercase(c) || (c >= '0' && c <= '9') || c == '#')) { capitalised = false; break; }
        }
        bool punct = false; for (char c : prefix) if (c == ',' || c == '.' || c == '!' || c == '?' || c == ';') punct = true;
        if (!words.empty() && words.size() <= 4 && capitalised && lc.find("alert") == std::string::npos && lc.find("warning") == std::string::npos && !punct)
            return text.substr(i + 2);
    }
    return text;
}

std::vector<SpeechItem> speech_normalise(const std::string& text) {
    std::string clean = clean_text(text);
    std::vector<Tok> toks = tokenize(clean);
    std::vector<SpeechItem> out;
    for (size_t i = 0; i < toks.size(); ++i) {
        const Tok& t = toks[i];
        if (!t.core.empty()) {
            std::string prev;
            if (!out.empty() && out.back().kind == SpeechItem::Kind::Word) prev = out.back().tok;
            else if (!out.empty()) prev.clear();     // last item is a break: Rust passes an empty `prev`
            std::string next = i + 1 < toks.size() ? lower(toks[i + 1].core) : std::string();
            expand_core(t.core, prev, next, out);
        }
        if (t.brk) push_break(out, t.brk == 1 ? SpeechItem::Kind::Comma : SpeechItem::Kind::Sentence);
    }
    while (!out.empty() && out.back().kind != SpeechItem::Kind::Word) out.pop_back();
    return out;
}

std::string speech_spoken_string(const std::string& text) {
    std::string r;
    for (const SpeechItem& it : speech_normalise(text)) {
        if (!r.empty()) r += ' ';
        r += it.kind == SpeechItem::Kind::Word ? it.tok : it.kind == SpeechItem::Kind::Comma ? "," : ".";
    }
    return r;
}

std::string speech_words(const std::string& text) {
    std::string r;
    for (const SpeechItem& it : speech_normalise(text)) {
        if (it.kind != SpeechItem::Kind::Word) continue;
        if (!r.empty()) r += ' ';
        r += it.tok;
    }
    return r;
}

} // namespace dfl
