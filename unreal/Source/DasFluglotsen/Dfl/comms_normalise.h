// Caption text -> spoken token sequence (aviation phraseology). Port of src/audio/normalise.rs.
// Used by the caption queue to estimate how long a line takes to say, and by the voice layer to find the words to speak.
// Tokens are lowercase letters/digits/apostrophes: "zero one two tree fower fife six seven eight niner", NATO alphabet, ...
#pragma once
#include <string>
#include <vector>

namespace dfl {

struct SpeechItem {
    enum class Kind { Word, Comma, Sentence } kind = Kind::Word;
    std::string tok;      // Word only
    bool upper = false;   // Word only: source token was written in capitals (acronyms may be spelled out)
};

/** Normalise caption text into the spoken item sequence (trailing breaks removed). */
std::vector<SpeechItem> speech_normalise(const std::string& text);
/** Debug helper: word tokens joined by spaces, breaks become "," / ".". */
std::string speech_spoken_string(const std::string& text);
/** Only the words, joined by single spaces. */
std::string speech_words(const std::string& text);
/** "Ramp Crew: hold the line" -> "hold the line" (only short capitalised labels are removed). */
std::string speech_strip_speaker_prefix(const std::string& text);
bool speech_is_digit_word(const std::string& w);

} // namespace dfl
