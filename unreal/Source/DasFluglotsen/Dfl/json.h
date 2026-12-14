// Minimal JSON reader (std only). Enough for the exported game data. No exceptions, no RTTI.
#pragma once
#include <cstdlib>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace dfl {

struct Json {
    enum class Type { Null, Bool, Number, String, Array, Object };
    Type type = Type::Null;
    bool b = false;
    double n = 0;
    std::string s;
    std::vector<Json> a;
    std::vector<std::pair<std::string, Json>> o; // insertion-ordered

    bool is_null() const { return type == Type::Null; }
    const Json* get(const std::string& k) const {
        for (const auto& kv : o) { if (kv.first == k) return &kv.second; }
        return nullptr;
    }
    double num(const std::string& k, double d = 0) const { const Json* j = get(k); return (j && j->type == Type::Number) ? j->n : d; }
    bool boolean(const std::string& k, bool d = false) const { const Json* j = get(k); return (j && j->type == Type::Bool) ? j->b : d; }
    std::string str(const std::string& k, const std::string& d = "") const { const Json* j = get(k); return (j && j->type == Type::String) ? j->s : d; }
    const std::vector<Json>& arr(const std::string& k) const { static const std::vector<Json> e; const Json* j = get(k); return (j && j->type == Type::Array) ? j->a : e; }
};

class JsonParser {
public:
    static bool parse(const std::string& text, Json& out) { JsonParser p(text); p.ws(); if (!p.value(out)) return false; p.ws(); return p.ok_; }
private:
    explicit JsonParser(const std::string& t) : t_(t) {}
    const std::string& t_; size_t i_ = 0; bool ok_ = true;
    void ws() { while (i_ < t_.size() && (t_[i_] == ' ' || t_[i_] == '\n' || t_[i_] == '\r' || t_[i_] == '\t')) ++i_; }
    bool lit(const char* w) { size_t k = 0; while (w[k]) { if (i_ + k >= t_.size() || t_[i_ + k] != w[k]) return false; ++k; } i_ += k; return true; }
    bool value(Json& j) {
        if (i_ >= t_.size()) return ok_ = false;
        char c = t_[i_];
        if (c == '{') return object(j);
        if (c == '[') return array(j);
        if (c == '"') { j.type = Json::Type::String; return string(j.s); }
        if (c == 't') { j.type = Json::Type::Bool; j.b = true; return lit("true") || (ok_ = false); }
        if (c == 'f') { j.type = Json::Type::Bool; j.b = false; return lit("false") || (ok_ = false); }
        if (c == 'n') { j.type = Json::Type::Null; return lit("null") || (ok_ = false); }
        return number(j);
    }
    bool number(Json& j) {
        const char* start = t_.c_str() + i_; char* end = nullptr;
        double v = std::strtod(start, &end);
        if (end == start) return ok_ = false;
        i_ += static_cast<size_t>(end - start); j.type = Json::Type::Number; j.n = v; return true;
    }
    bool string(std::string& out) {
        ++i_; out.clear();
        while (i_ < t_.size() && t_[i_] != '"') {
            char c = t_[i_++];
            if (c == '\\' && i_ < t_.size()) {
                char e = t_[i_++];
                switch (e) {
                    case 'n': out += '\n'; break; case 't': out += '\t'; break; case 'r': out += '\r'; break;
                    case 'b': out += '\b'; break; case 'f': out += '\f'; break;
                    case 'u': { // \uXXXX -> UTF-8 (BMP only)
                        unsigned cp = 0; for (int k = 0; k < 4 && i_ < t_.size(); ++k) { char h = t_[i_++]; cp = cp * 16 + (h <= '9' ? h - '0' : (h | 32) - 'a' + 10); }
                        if (cp < 0x80) out += static_cast<char>(cp);
                        else if (cp < 0x800) { out += static_cast<char>(0xC0 | (cp >> 6)); out += static_cast<char>(0x80 | (cp & 63)); }
                        else { out += static_cast<char>(0xE0 | (cp >> 12)); out += static_cast<char>(0x80 | ((cp >> 6) & 63)); out += static_cast<char>(0x80 | (cp & 63)); }
                        break; }
                    default: out += e; break;
                }
            } else out += c;
        }
        if (i_ >= t_.size()) return ok_ = false;
        ++i_; return true;
    }
    bool array(Json& j) {
        j.type = Json::Type::Array; ++i_; ws();
        if (i_ < t_.size() && t_[i_] == ']') { ++i_; return true; }
        while (true) {
            j.a.emplace_back(); ws(); if (!value(j.a.back())) return false; ws();
            if (i_ < t_.size() && t_[i_] == ',') { ++i_; continue; }
            if (i_ < t_.size() && t_[i_] == ']') { ++i_; return true; }
            return ok_ = false;
        }
    }
    bool object(Json& j) {
        j.type = Json::Type::Object; ++i_; ws();
        if (i_ < t_.size() && t_[i_] == '}') { ++i_; return true; }
        while (true) {
            ws(); if (i_ >= t_.size() || t_[i_] != '"') return ok_ = false;
            std::string k; if (!string(k)) return false; ws();
            if (i_ >= t_.size() || t_[i_] != ':') return ok_ = false; ++i_; ws();
            j.o.emplace_back(k, Json()); if (!value(j.o.back().second)) return false; ws();
            if (i_ < t_.size() && t_[i_] == ',') { ++i_; continue; }
            if (i_ < t_.size() && t_[i_] == '}') { ++i_; return true; }
            return ok_ = false;
        }
    }
};

} // namespace dfl
