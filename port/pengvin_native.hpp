#pragma once
// Native Linux C++20 PengVIn ABI v1 host integration for Florinida FR.
// Pure POSIX/C++20 and pengvin_mod.h direct host calls.

#include <pengvin_mod.h>
#include "patrol/types.h"

#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <climits>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <ctime>
#include <cwchar>
#include <cwctype>
#include <dlfcn.h>
#include <filesystem>
#include <fstream>
#include <mutex>
#include <sstream>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

#ifndef FFR_MSABI
#define FFR_MSABI __attribute__((ms_abi))
#endif

namespace ffr {

struct FiberCancelled {};

inline std::atomic<const pengvin_host_api_t*> g_host{nullptr};
inline std::atomic<bool> g_shutting_down{false};
inline std::atomic<uint64_t> g_patrol_fiber{0};

inline void set_host(const pengvin_host_api_t* h) noexcept {
    g_host.store(h, std::memory_order_release);
}

inline const pengvin_host_api_t* host() noexcept {
    return g_host.load(std::memory_order_acquire);
}

// --- Monotonic clock & wall-clock time ---

inline uint64_t now_ms() noexcept {
    static const auto kStart = std::chrono::steady_clock::now();
    const auto elapsed = std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::steady_clock::now() - kStart).count();
    // Offset above zero so initial 0-initialized deadlines are always expired.
    return 100000ull + static_cast<uint64_t>(elapsed > 0 ? elapsed : 0);
}

struct LocalHM {
    unsigned hour = 0;
    unsigned minute = 0;
};

inline LocalHM local_hm() noexcept {
    const std::time_t t = std::time(nullptr);
    std::tm tm{};
    localtime_r(&t, &tm);
    return {static_cast<unsigned>(tm.tm_hour), static_cast<unsigned>(tm.tm_min)};
}

inline std::string utc_timestamp() {
    const std::time_t t = std::time(nullptr);
    std::tm tm{};
    gmtime_r(&t, &tm);
    char buf[32]{};
    std::snprintf(buf, sizeof(buf), "%04d-%02d-%02dT%02d:%02d:%02dZ",
        tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec);
    return std::string(buf);
}

// --- UTF-8 <-> std::wstring (UTF-32 on Linux) ---

inline std::string wide_to_utf8(const wchar_t* s, bool normalize_path = false) {
    if (!s || !*s) return {};
    std::string out;
    for (; *s; ++s) {
        uint32_t cp = static_cast<uint32_t>(*s);
        if (normalize_path && cp == '\\') cp = '/';
        if (cp < 0x80u) {
            out.push_back(static_cast<char>(cp));
        } else if (cp < 0x800u) {
            out.push_back(static_cast<char>(0xC0u | (cp >> 6)));
            out.push_back(static_cast<char>(0x80u | (cp & 0x3Fu)));
        } else if (cp < 0x10000u) {
            out.push_back(static_cast<char>(0xE0u | (cp >> 12)));
            out.push_back(static_cast<char>(0x80u | ((cp >> 6) & 0x3Fu)));
            out.push_back(static_cast<char>(0x80u | (cp & 0x3Fu)));
        } else if (cp <= 0x10FFFFu) {
            out.push_back(static_cast<char>(0xF0u | (cp >> 18)));
            out.push_back(static_cast<char>(0x80u | ((cp >> 12) & 0x3Fu)));
            out.push_back(static_cast<char>(0x80u | ((cp >> 6) & 0x3Fu)));
            out.push_back(static_cast<char>(0x80u | (cp & 0x3Fu)));
        }
    }
    return out;
}

inline std::string wide_to_utf8(const std::wstring& s, bool normalize_path = false) {
    return wide_to_utf8(s.c_str(), normalize_path);
}

inline std::wstring utf8_to_wide(const char* s, size_t len = static_cast<size_t>(-1)) {
    if (!s) return {};
    if (len == static_cast<size_t>(-1)) len = std::strlen(s);
    if (len == 0) return {};
    std::wstring out;
    out.reserve(len);
    size_t i = 0;
    while (i < len) {
        const uint8_t c = static_cast<uint8_t>(s[i]);
        uint32_t cp = 0;
        if (c < 0x80u) {
            cp = c;
            i += 1;
        } else if ((c & 0xE0u) == 0xC0u && i + 1 < len) {
            cp = ((c & 0x1Fu) << 6) | (static_cast<uint8_t>(s[i + 1]) & 0x3Fu);
            i += 2;
        } else if ((c & 0xF0u) == 0xE0u && i + 2 < len) {
            cp = ((c & 0x0Fu) << 12) |
                 ((static_cast<uint8_t>(s[i + 1]) & 0x3Fu) << 6) |
                 (static_cast<uint8_t>(s[i + 2]) & 0x3Fu);
            i += 3;
        } else if ((c & 0xF8u) == 0xF0u && i + 3 < len) {
            cp = ((c & 0x07u) << 18) |
                 ((static_cast<uint8_t>(s[i + 1]) & 0x3Fu) << 12) |
                 ((static_cast<uint8_t>(s[i + 2]) & 0x3Fu) << 6) |
                 (static_cast<uint8_t>(s[i + 3]) & 0x3Fu);
            i += 4;
        } else {
            cp = 0xFFFDu;
            i += 1;
        }
        out.push_back(static_cast<wchar_t>(cp));
    }
    return out;
}

inline std::wstring utf8_to_wide(std::string_view sv) {
    return utf8_to_wide(sv.data(), sv.size());
}

// --- Host directories & logging ---

inline std::string mod_dir() {
    const auto* h = host();
    if (!h || !h->mod_dir.data || h->mod_dir.len == 0) return {};
    return std::string(reinterpret_cast<const char*>(h->mod_dir.data), h->mod_dir.len);
}

inline std::string data_dir() {
    const auto* h = host();
    if (!h || !h->data_dir.data || h->data_dir.len == 0) return {};
    return std::string(reinterpret_cast<const char*>(h->data_dir.data), h->data_dir.len);
}

inline void log(pengvin_log_level_t level, std::string_view msg) noexcept {
    const auto* h = host();
    if (!h || !h->log || msg.empty()) return;
    h->log(h->ctx, level, pengvin_utf8_t{reinterpret_cast<const uint8_t*>(msg.data()), msg.size()});
}

inline bool file_exists(const std::wstring& path) {
    std::error_code ec;
    return std::filesystem::exists(wide_to_utf8(path, true), ec);
}

// --- Native C++20 INI reader/writer ---

namespace detail {

inline std::mutex& ini_mutex() {
    static std::mutex m;
    return m;
}

inline std::string trim_ascii(std::string_view s) {
    size_t a = 0;
    while (a < s.size() && (s[a] == ' ' || s[a] == '\t' || s[a] == '\r' || s[a] == '\n')) ++a;
    size_t b = s.size();
    while (b > a && (s[b - 1] == ' ' || s[b - 1] == '\t' || s[b - 1] == '\r' || s[b - 1] == '\n')) --b;
    return std::string(s.substr(a, b - a));
}

inline bool iequals_ascii(std::string_view a, std::string_view b) {
    if (a.size() != b.size()) return false;
    for (size_t i = 0; i < a.size(); ++i) {
        unsigned char ca = static_cast<unsigned char>(a[i]);
        unsigned char cb = static_cast<unsigned char>(b[i]);
        if (ca >= 'A' && ca <= 'Z') ca += 'a' - 'A';
        if (cb >= 'A' && cb <= 'Z') cb += 'a' - 'A';
        if (ca != cb) return false;
    }
    return true;
}

inline std::string strip_bom(std::string s) {
    if (s.size() >= 3 && static_cast<uint8_t>(s[0]) == 0xEF &&
        static_cast<uint8_t>(s[1]) == 0xBB && static_cast<uint8_t>(s[2]) == 0xBF) {
        s.erase(0, 3);
    }
    return s;
}

inline std::string read_ini_utf8(const std::string& filePath) {
    std::ifstream f(filePath, std::ios::binary);
    if (!f) return {};
    std::string raw((std::istreambuf_iterator<char>(f)), std::istreambuf_iterator<char>());
    if (raw.size() >= 2 && static_cast<uint8_t>(raw[0]) == 0xFF && static_cast<uint8_t>(raw[1]) == 0xFE) {
        std::wstring wide;
        wide.reserve((raw.size() - 2) / 2);
        for (size_t i = 2; i + 1 < raw.size(); i += 2) {
            const uint16_t ch = static_cast<uint8_t>(raw[i]) | (static_cast<uint16_t>(static_cast<uint8_t>(raw[i + 1])) << 8);
            wide.push_back(static_cast<wchar_t>(ch));
        }
        return wide_to_utf8(wide);
    }
    return strip_bom(std::move(raw));
}

}  // namespace detail

inline std::wstring ini_read_string(
    const wchar_t* section,
    const wchar_t* key,
    const wchar_t* fallback,
    const std::wstring& path)
{
    std::lock_guard<std::mutex> lock(detail::ini_mutex());
    const std::string content = detail::read_ini_utf8(wide_to_utf8(path, true));
    if (content.empty()) return fallback ? std::wstring(fallback) : std::wstring();
    std::istringstream f(content);
    const std::string wantSec = wide_to_utf8(section);
    const std::string wantKey = wide_to_utf8(key);
    std::string line;
    std::string curSec;
    while (std::getline(f, line)) {
        std::string t = detail::trim_ascii(line);
        if (t.empty() || t[0] == ';' || t[0] == '#') continue;
        if (t.front() == '[' && t.back() == ']') {
            curSec = detail::trim_ascii(std::string_view(t).substr(1, t.size() - 2));
            continue;
        }
        if (!detail::iequals_ascii(curSec, wantSec)) continue;
        const size_t eq = t.find('=');
        if (eq == std::string::npos) continue;
        const std::string k = detail::trim_ascii(std::string_view(t).substr(0, eq));
        if (detail::iequals_ascii(k, wantKey)) {
            std::string val = detail::trim_ascii(std::string_view(t).substr(eq + 1));
            if (val.size() >= 2 && val.front() == '"' && val.back() == '"') {
                val = val.substr(1, val.size() - 2);
            }
            return utf8_to_wide(val);
        }
    }
    return fallback ? std::wstring(fallback) : std::wstring();
}

inline uint32_t ini_read_int(
    const wchar_t* section,
    const wchar_t* key,
    uint32_t fallback,
    const std::wstring& path)
{
    const std::wstring s = ini_read_string(section, key, L"", path);
    if (s.empty()) return fallback;
    wchar_t* end = nullptr;
    unsigned long v = std::wcstoul(s.c_str(), &end, 0);
    if (end == s.c_str()) return fallback;
    return static_cast<uint32_t>(v);
}

inline std::vector<std::pair<std::wstring, std::wstring>> ini_read_section(
    const wchar_t* section,
    const std::wstring& path)
{
    std::lock_guard<std::mutex> lock(detail::ini_mutex());
    std::vector<std::pair<std::wstring, std::wstring>> out;
    std::ifstream f(wide_to_utf8(path, true));
    if (!f) return out;
    const std::string wantSec = wide_to_utf8(section);
    std::string line;
    std::string curSec;
    bool first = true;
    while (std::getline(f, line)) {
        if (first) { line = detail::strip_bom(std::move(line)); first = false; }
        std::string t = detail::trim_ascii(line);
        if (t.empty() || t[0] == ';' || t[0] == '#') continue;
        if (t.front() == '[' && t.back() == ']') {
            curSec = detail::trim_ascii(std::string_view(t).substr(1, t.size() - 2));
            continue;
        }
        if (!detail::iequals_ascii(curSec, wantSec)) continue;
        const size_t eq = t.find('=');
        if (eq == std::string::npos) continue;
        const std::string k = detail::trim_ascii(std::string_view(t).substr(0, eq));
        std::string val = detail::trim_ascii(std::string_view(t).substr(eq + 1));
        if (!k.empty()) out.emplace_back(utf8_to_wide(k), utf8_to_wide(val));
    }
    return out;
}

inline bool ini_write_string(
    const wchar_t* section,
    const wchar_t* key,
    const wchar_t* value,
    const std::wstring& path)
{
    std::lock_guard<std::mutex> lock(detail::ini_mutex());
    const std::string filePath = wide_to_utf8(path, true);
    if (filePath.empty()) return false;
    const std::string wantSec = wide_to_utf8(section);
    const std::string wantKey = wide_to_utf8(key);
    const bool deleting = (value == nullptr);
    const std::string newVal = deleting ? std::string() : wide_to_utf8(value);

    std::vector<std::string> lines;
    {
        std::ifstream f(filePath);
        std::string line;
        bool first = true;
        while (std::getline(f, line)) {
            if (first) { line = detail::strip_bom(std::move(line)); first = false; }
            if (!line.empty() && line.back() == '\r') line.pop_back();
            lines.push_back(std::move(line));
        }
    }

    size_t secStart = lines.size();
    size_t secEnd = lines.size();
    bool inTarget = false;
    bool updated = false;
    std::vector<std::string> out;
    out.reserve(lines.size() + 2);

    for (size_t i = 0; i < lines.size(); ++i) {
        const std::string t = detail::trim_ascii(lines[i]);
        if (!t.empty() && t.front() == '[' && t.back() == ']') {
            if (inTarget && !updated && !deleting) {
                out.push_back(wantKey + "=" + newVal);
                updated = true;
            }
            const std::string sec = detail::trim_ascii(std::string_view(t).substr(1, t.size() - 2));
            inTarget = detail::iequals_ascii(sec, wantSec);
            if (inTarget) secStart = out.size();
            out.push_back(lines[i]);
            continue;
        }
        if (inTarget && !t.empty() && t[0] != ';' && t[0] != '#') {
            const size_t eq = t.find('=');
            if (eq != std::string::npos) {
                const std::string k = detail::trim_ascii(std::string_view(t).substr(0, eq));
                if (detail::iequals_ascii(k, wantKey)) {
                    if (!deleting) {
                        out.push_back(wantKey + "=" + newVal);
                    }
                    updated = true;
                    continue;
                }
            }
        }
        out.push_back(lines[i]);
        if (inTarget) secEnd = out.size();
    }

    if (!updated && !deleting) {
        if (secStart == lines.size()) {
            if (!out.empty() && !out.back().empty()) out.emplace_back();
            out.push_back("[" + wantSec + "]");
            out.push_back(wantKey + "=" + newVal);
        } else {
            out.push_back(wantKey + "=" + newVal);
        }
    }

    (void)secEnd;
    std::ofstream wf(filePath, std::ios::trunc);
    if (!wf) return false;
    for (const auto& l : out) {
        wf << l << '\n';
    }
    return wf.good();
}

// --- In-process clipboard for coordinate copy/paste ---

inline std::mutex& clipboard_mutex() {
    static std::mutex m;
    return m;
}

inline std::wstring& clipboard_buf() {
    static std::wstring buf;
    return buf;
}

inline bool clipboard_set(const std::wstring& text) {
    std::lock_guard<std::mutex> lock(clipboard_mutex());
    clipboard_buf() = text;
    return true;
}

inline std::wstring clipboard_get() {
    std::lock_guard<std::mutex> lock(clipboard_mutex());
    return clipboard_buf();
}

// --- Virtual key codes & gamepad masks ---

namespace vk {
inline constexpr uint32_t kLButton    = 0x01;
inline constexpr uint32_t kRButton    = 0x02;
inline constexpr uint32_t kMButton    = 0x04;
inline constexpr uint32_t kXButton1   = 0x05;
inline constexpr uint32_t kXButton2   = 0x06;
inline constexpr uint32_t kBack       = PENGVIN_VK_BACK;
inline constexpr uint32_t kTab        = PENGVIN_VK_TAB;
inline constexpr uint32_t kReturn     = PENGVIN_VK_RETURN;
inline constexpr uint32_t kShift      = PENGVIN_VK_SHIFT;
inline constexpr uint32_t kControl    = PENGVIN_VK_CONTROL;
inline constexpr uint32_t kMenu       = PENGVIN_VK_MENU;
inline constexpr uint32_t kEscape     = PENGVIN_VK_ESCAPE;
inline constexpr uint32_t kSpace      = PENGVIN_VK_SPACE;
inline constexpr uint32_t kEnd        = PENGVIN_VK_END;
inline constexpr uint32_t kLeft       = PENGVIN_VK_LEFT;
inline constexpr uint32_t kUp         = PENGVIN_VK_UP;
inline constexpr uint32_t kRight      = PENGVIN_VK_RIGHT;
inline constexpr uint32_t kDown       = PENGVIN_VK_DOWN;
inline constexpr uint32_t kDelete     = PENGVIN_VK_DELETE;
inline constexpr uint32_t kLWin       = 0x5B;
inline constexpr uint32_t kRWin       = 0x5C;
inline constexpr uint32_t kNumpad0    = PENGVIN_VK_NUMPAD0;
inline constexpr uint32_t kNumpad1    = PENGVIN_VK_NUMPAD1;
inline constexpr uint32_t kNumpad2    = PENGVIN_VK_NUMPAD2;
inline constexpr uint32_t kNumpad3    = PENGVIN_VK_NUMPAD3;
inline constexpr uint32_t kNumpad4    = PENGVIN_VK_NUMPAD4;
inline constexpr uint32_t kNumpad5    = PENGVIN_VK_NUMPAD5;
inline constexpr uint32_t kNumpad6    = PENGVIN_VK_NUMPAD6;
inline constexpr uint32_t kNumpad9    = PENGVIN_VK_NUMPAD9;
inline constexpr uint32_t kAdd        = PENGVIN_VK_ADD;
inline constexpr uint32_t kSeparator  = 0x6C;
inline constexpr uint32_t kSubtract   = PENGVIN_VK_SUBTRACT;
inline constexpr uint32_t kDecimal    = PENGVIN_VK_DECIMAL;
inline constexpr uint32_t kF2         = PENGVIN_VK_F2;
inline constexpr uint32_t kF3         = PENGVIN_VK_F3;
inline constexpr uint32_t kF7         = PENGVIN_VK_F7;
inline constexpr uint32_t kF8         = PENGVIN_VK_F8;
inline constexpr uint32_t kLShift     = PENGVIN_VK_LSHIFT;
inline constexpr uint32_t kRShift     = PENGVIN_VK_RSHIFT;
inline constexpr uint32_t kLControl   = PENGVIN_VK_LCONTROL;
inline constexpr uint32_t kRControl   = PENGVIN_VK_RCONTROL;
inline constexpr uint32_t kLMenu      = PENGVIN_VK_LMENU;
inline constexpr uint32_t kRMenu      = PENGVIN_VK_RMENU;
inline constexpr uint32_t kOemComma   = PENGVIN_VK_OEM_COMMA;
inline constexpr uint32_t kOemMinus   = PENGVIN_VK_OEM_MINUS;
inline constexpr uint32_t kOemPeriod  = PENGVIN_VK_OEM_PERIOD;
inline constexpr uint32_t kProcessKey = 0xE5;
inline constexpr uint32_t kPacket     = 0xE7;
}  // namespace vk

inline std::wstring vk_label(uint32_t key) {
    if (!key) return L"Unbound";
    if (key >= 'A' && key <= 'Z') return std::wstring(1, static_cast<wchar_t>(key));
    if (key >= '0' && key <= '9') return std::wstring(1, static_cast<wchar_t>(key));
    if (key >= PENGVIN_VK_NUMPAD0 && key <= PENGVIN_VK_NUMPAD9)
        return L"Num " + std::to_wstring(key - PENGVIN_VK_NUMPAD0);
    if (key >= PENGVIN_VK_F1 && key <= PENGVIN_VK_F12)
        return L"F" + std::to_wstring(key - PENGVIN_VK_F1 + 1);
    switch (key) {
        case vk::kLButton: return L"LMB";
        case vk::kRButton: return L"RMB";
        case vk::kMButton: return L"MMB";
        case vk::kXButton1: return L"Mouse 4";
        case vk::kXButton2: return L"Mouse 5";
        case PENGVIN_VK_BACK: return L"Backspace";
        case PENGVIN_VK_TAB: return L"Tab";
        case PENGVIN_VK_RETURN: return L"Enter";
        case PENGVIN_VK_ESCAPE: return L"Esc";
        case PENGVIN_VK_SPACE: return L"Space";
        case PENGVIN_VK_PRIOR: return L"Page Up";
        case PENGVIN_VK_NEXT: return L"Page Down";
        case PENGVIN_VK_END: return L"End";
        case PENGVIN_VK_HOME: return L"Home";
        case PENGVIN_VK_LEFT: return L"Left";
        case PENGVIN_VK_UP: return L"Up";
        case PENGVIN_VK_RIGHT: return L"Right";
        case PENGVIN_VK_DOWN: return L"Down";
        case PENGVIN_VK_INSERT: return L"Insert";
        case PENGVIN_VK_DELETE: return L"Delete";
        case PENGVIN_VK_MULTIPLY: return L"Num *";
        case PENGVIN_VK_ADD: return L"Num +";
        case PENGVIN_VK_SUBTRACT: return L"Num -";
        case PENGVIN_VK_DECIMAL: return L"Num .";
        case PENGVIN_VK_DIVIDE: return L"Num /";
        case PENGVIN_VK_OEM_1: return L";";
        case PENGVIN_VK_OEM_PLUS: return L"=";
        case PENGVIN_VK_OEM_COMMA: return L",";
        case PENGVIN_VK_OEM_MINUS: return L"-";
        case PENGVIN_VK_OEM_PERIOD: return L".";
        case PENGVIN_VK_OEM_2: return L"/";
        case PENGVIN_VK_OEM_3: return L"`";
        case PENGVIN_VK_OEM_4: return L"[";
        case PENGVIN_VK_OEM_5: return L"\\";
        case PENGVIN_VK_OEM_6: return L"]";
        case PENGVIN_VK_OEM_7: return L"'";
        default: {
            wchar_t buf[24]{};
            std::swprintf(buf, std::size(buf), L"Key %u", key);
            return buf;
        }
    }
}

// INI [Controller] bitmask layout (matches Florinida FR.ini).
namespace pad_ini {
inline constexpr uint32_t kDpadUp        = 0x0001u;
inline constexpr uint32_t kDpadDown      = 0x0002u;
inline constexpr uint32_t kDpadLeft      = 0x0004u;
inline constexpr uint32_t kDpadRight     = 0x0008u;
inline constexpr uint32_t kStart         = 0x0010u;
inline constexpr uint32_t kBack          = 0x0020u;
inline constexpr uint32_t kLeftThumb     = 0x0040u;
inline constexpr uint32_t kRightThumb    = 0x0080u;
inline constexpr uint32_t kLeftShoulder  = 0x0100u;
inline constexpr uint32_t kRightShoulder = 0x0200u;
inline constexpr uint32_t kA             = 0x1000u;
inline constexpr uint32_t kB             = 0x2000u;
inline constexpr uint32_t kX             = 0x4000u;
inline constexpr uint32_t kY             = 0x8000u;
}  // namespace pad_ini

inline uint32_t pad_from_pengvin(uint32_t buttons) noexcept {
    uint32_t out = 0;
    if (buttons & PENGVIN_PAD_DPAD_UP)        out |= pad_ini::kDpadUp;
    if (buttons & PENGVIN_PAD_DPAD_DOWN)      out |= pad_ini::kDpadDown;
    if (buttons & PENGVIN_PAD_DPAD_LEFT)      out |= pad_ini::kDpadLeft;
    if (buttons & PENGVIN_PAD_DPAD_RIGHT)     out |= pad_ini::kDpadRight;
    if (buttons & PENGVIN_PAD_MENU)           out |= pad_ini::kStart;
    if (buttons & PENGVIN_PAD_VIEW)           out |= pad_ini::kBack;
    if (buttons & PENGVIN_PAD_LEFT_THUMB)     out |= pad_ini::kLeftThumb;
    if (buttons & PENGVIN_PAD_RIGHT_THUMB)    out |= pad_ini::kRightThumb;
    if (buttons & PENGVIN_PAD_LEFT_SHOULDER)  out |= pad_ini::kLeftShoulder;
    if (buttons & PENGVIN_PAD_RIGHT_SHOULDER) out |= pad_ini::kRightShoulder;
    if (buttons & PENGVIN_PAD_A)              out |= pad_ini::kA;
    if (buttons & PENGVIN_PAD_B)              out |= pad_ini::kB;
    if (buttons & PENGVIN_PAD_X)              out |= pad_ini::kX;
    if (buttons & PENGVIN_PAD_Y)              out |= pad_ini::kY;
    return out;
}

// --- Direct HostApi wrappers (input, audio, memory, natives, fibers) ---

inline bool window_focused() noexcept {
    const auto* h = host();
    return h && h->input.window_focused && h->input.window_focused();
}

inline bool is_key_down(uint8_t key) noexcept {
    const auto* h = host();
    return h && h->input.is_key_down && h->input.is_key_down(key);
}

inline void block_title(uint32_t mask) noexcept {
    const auto* h = host();
    if (h && h->input.block_title) h->input.block_title(h->input.ctx, mask);
}

inline bool set_focus(bool active) noexcept {
    const auto* h = host();
    return h && h->input.focus && h->input.focus(h->input.ctx, active);
}

inline bool pad_state(uint32_t slot, pengvin_pad_t* out) noexcept {
    const auto* h = host();
    return h && h->input.pad_state && out && h->input.pad_state(slot, out);
}

inline bool audio_play_pcm(uint32_t slot, uint32_t rate, uint16_t channels,
                           const float* samples, size_t count, float gain) noexcept {
    const auto* h = host();
    if (!h || !h->audio.clip_play_pcm || !samples || count == 0) return false;
    return h->audio.clip_play_pcm(h->audio.ctx, slot % 8u, rate, channels, samples, count, gain);
}

inline void audio_stop(uint32_t slot) noexcept {
    const auto* h = host();
    if (h && h->audio.clip_stop) h->audio.clip_stop(h->audio.ctx, slot % 8u);
}

inline bool audio_is_playing(uint32_t slot) noexcept {
    const auto* h = host();
    return h && h->audio.clip_is_playing && h->audio.clip_is_playing(h->audio.ctx, slot % 8u);
}

inline uintptr_t title_base() noexcept {
    const auto* h = host();
    return h ? h->title_base : 0;
}

inline uint32_t title_image_size() noexcept {
    const auto* h = host();
    return h ? h->title_image_size : 0;
}

inline uint32_t title_timestamp() noexcept {
    const auto* h = host();
    return h ? h->title_timestamp : 0;
}

inline bool mem_is_readable(uintptr_t addr, size_t len) noexcept {
    const auto* h = host();
    return h && h->memory.is_readable && addr >= 0x10000u && h->memory.is_readable(addr, len);
}

inline bool mem_read(uintptr_t addr, void* out, size_t len) noexcept {
    const auto* h = host();
    return h && h->memory.read && addr >= 0x10000u &&
           h->memory.read(addr, static_cast<uint8_t*>(out), len);
}

inline void output_size(uint32_t& w, uint32_t& h_out) noexcept {
    w = 1920;
    h_out = 1080;
    const auto* h = host();
    if (h && h->memory_ext.output_size) {
        uint32_t rw = 0, rh = 0;
        h->memory_ext.output_size(h->memory_ext.ctx, &rw, &rh);
        if (rw > 0 && rh > 0) { w = rw; h_out = rh; }
    }
}

template <class Fn>
inline bool run_guarded(Fn&& fn) {
    const auto* h = host();
    if (!h || !h->memory_ext.run_guarded) return false;
    struct Env {
        Fn* f;
    } env{&fn};
    auto trampoline = [](uintptr_t arg) {
        auto* e = reinterpret_cast<Env*>(arg);
        (*e->f)();
    };
    uint32_t sig = 0;
    uintptr_t fault_addr = 0;
    return h->memory_ext.run_guarded(h->memory_ext.ctx, trampoline,
        reinterpret_cast<uintptr_t>(&env), &sig, &fault_addr);
}

inline bool native_exists(uint64_t hash) noexcept {
    const auto* h = host();
    return h && h->natives.exists && h->natives.exists(hash);
}

inline bool native_invoke(uint64_t hash, const uint64_t* args, size_t arg_count,
                          uint64_t* results, size_t result_cap) noexcept {
    const auto* h = host();
    return h && h->natives.invoke &&
           h->natives.invoke(hash, args, arg_count, results, result_cap);
}

inline bool on_script_thread() noexcept {
    const auto* h = host();
    return h && h->natives.on_script_thread && h->natives.on_script_thread();
}

// Yields the native PengVIn script fiber. Returns false if running outside a fiber (fallback tick).
// Throws FiberCancelled if the fiber was cancelled during shutdown.
inline bool fiber_wait(uint32_t ms) {
    if (g_shutting_down.load(std::memory_order_acquire)) {
        if (g_patrol_fiber.load(std::memory_order_acquire) != 0) throw FiberCancelled{};
        return false;
    }
    const auto* h = host();
    if (h && h->fibers.wait && g_patrol_fiber.load(std::memory_order_acquire) != 0) {
        if (!h->fibers.wait(h->fibers.ctx, static_cast<double>(ms))) {
            throw FiberCancelled{};
        }
        if (g_shutting_down.load(std::memory_order_acquire)) throw FiberCancelled{};
        return true;
    }
    return false;
}

// --- Native Scarlett 1.0.2.1 async entity spawner (vehicles, peds, objects) ---

namespace spawner {

inline constexpr uint32_t kBuild1021      = 0x6af783d4u;
inline constexpr uint64_t kPinRva         = 0x381A110ull;
inline constexpr uint64_t kUnpinRva       = 0x205D410ull;
inline constexpr uint64_t kObjectTask     = 0x5A67CA801EB43EC7ull;
inline constexpr uint64_t kVehicleTask    = 0xB160382E3F59FF92ull;
inline constexpr uint64_t kPedTask        = 0x50C400F33D4A0D55ull;
inline constexpr uint64_t kCreateObject   = 0xB5D931480F975EE7ull;
inline constexpr uint64_t kCreateVehicle  = 0xE964952958DEF7B3ull;
inline constexpr uint64_t kCreatePed      = 0x84FAC91ED5FE7B56ull;
inline constexpr uint64_t kSetVisible     = 0x37B27ED0E86B4B03ull;
inline constexpr int      kMaxFrames      = 300;

template <class T>
inline bool rd_val(uintptr_t addr, T& out) noexcept {
    return mem_read(addr, &out, sizeof(T));
}

inline uintptr_t current_program(uintptr_t base, uint32_t img_size) {
    const auto* h = host();
    if (!h || !h->memory.title_tls_block) return 0;
    const uintptr_t blk = h->memory.title_tls_block();
    if (blk < 0x10000u) return 0;
    uintptr_t ctx = 0;
    if (!rd_val(blk + 0x1478u, ctx) || ctx < 0x10000u) return 0;
    uintptr_t frame_base = 0, cur_frame = 0;
    if (!rd_val(ctx + 0x40u, frame_base) || !rd_val(ctx + 0x48u, cur_frame) ||
        frame_base < 0x10000u || cur_frame < frame_base) return 0;
    uintptr_t vtbl = 0;
    if (!rd_val(ctx, vtbl) || vtbl < base || vtbl >= base + img_size) return 0;
    uintptr_t fn4 = 0;
    if (!rd_val(vtbl + 0x20u, fn4) || fn4 < base || fn4 >= base + img_size) return 0;
    uintptr_t prog = 0;
    const bool ok = run_guarded([&]() {
        using Getter = uintptr_t (FFR_MSABI*)(uintptr_t);
        prog = reinterpret_cast<Getter>(fn4)(ctx);
    });
    if (!ok || prog < 0x10000u) return 0;
    uint32_t count = 0;
    uintptr_t tab = 0;
    if (!rd_val(prog + 0x144u, count) || count == 0 || count > 64 ||
        !rd_val(prog + 0x148u, tab) || tab < 0x10000u || !mem_is_readable(tab, 24)) return 0;
    return prog;
}

inline uint32_t task_token(uintptr_t base, uint32_t img_size, uint64_t type_hash) {
    const uintptr_t prog = current_program(base, img_size);
    if (!prog) return 0;
    struct CacheEntry { uintptr_t prog = 0; uint64_t hash = 0; uint32_t token = 0; };
    static std::array<CacheEntry, 4> cache{};
    for (const auto& c : cache) {
        if (c.prog == prog && c.hash == type_hash && c.token != 0) return c.token;
    }
    uintptr_t tab = 0;
    uint32_t count = 0;
    if (!rd_val(prog + 0x148u, tab) || !rd_val(prog + 0x144u, count)) return 0;
    for (uint32_t i = 0; i < count && i < 64; ++i) {
        const uintptr_t e = tab + i * 24ull;
        uintptr_t mod = 0;
        uint32_t rbase = 0, rend = 0;
        if (!rd_val(e, mod) || !rd_val(e + 0x10u, rbase) || !rd_val(e + 0x14u, rend)) break;
        uintptr_t recs = 0;
        if (mod < 0x10000u || !rd_val(mod + 0x30u, recs) || !recs || rend <= rbase || rend - rbase > 200000u)
            continue;
        for (uint32_t first = rbase; first < rend; first += 1024u) {
            const uint32_t n = std::min<uint32_t>(1024u, rend - first);
            const uintptr_t blk = recs + static_cast<uintptr_t>(first - rbase) * 136ull;
            if (!mem_is_readable(blk, static_cast<size_t>(n) * 136ull)) break;
            for (uint32_t t = 0; t < n; ++t) {
                uint64_t hval = 0;
                if (rd_val(blk + static_cast<uintptr_t>(t) * 136ull + 0x10u, hval) && hval == type_hash) {
                    const uint32_t tok = first + t;
                    for (auto& c : cache) {
                        if (c.token == 0 || (c.prog == prog && c.hash == type_hash)) {
                            c = {prog, type_hash, tok};
                            return tok;
                        }
                    }
                    cache[0] = {prog, type_hash, tok};
                    return tok;
                }
            }
        }
    }
    return 0;
}

inline uintptr_t resolve_strong(uint32_t handle) {
    const auto* h = host();
    if (!h || !h->memory.title_tls_block || !handle) return 0;
    const uintptr_t blk = h->memory.title_tls_block();
    uintptr_t heap = 0;
    if (blk < 0x10000u || !rd_val(blk + 0x1470u, heap) || heap < 0x10000u) return 0;
    uintptr_t slots = 0;
    uint32_t stride = 0;
    if (!rd_val(heap + 0x1610u, slots) || slots < 0x10000u ||
        !rd_val(heap + 0x161Cu, stride) || stride < 8u || stride > 0x1000u) return 0;
    uint64_t tagged = 0;
    if (!rd_val(slots + static_cast<uintptr_t>((handle >> 4u) & 0xFFFFFFu) * stride, tagged)) return 0;
    return static_cast<uintptr_t>(tagged & 0x00FFFFFFFFFFFFFFull);
}

inline bool engine_call(uintptr_t base, uint64_t rva, void* a, void* b) {
    return run_guarded([&]() {
        using Fn = void (FFR_MSABI*)(void*, void*);
        reinterpret_cast<Fn>(base + rva)(a, b);
    });
}

inline bool finish_task(uintptr_t base, uint64_t task, Entity* out) {
    if (out) *out = Entity{};
    uint64_t holder[4]{};
    if (!mem_is_readable(static_cast<uintptr_t>(task), 0x40u) ||
        !engine_call(base, kPinRva, holder, reinterpret_cast<void*>(static_cast<uintptr_t>(task))) ||
        static_cast<uint32_t>(holder[0]) == 0) {
        return false;
    }
    uint64_t q[8]{};
    for (int frame = 0; frame < kMaxFrames; ++frame) {
        const uintptr_t at = resolve_strong(static_cast<uint32_t>(holder[0]));
        if (at && mem_read(at, q, sizeof(q)) && ((q[2] >> 16u) & 0xFFu) == 5u) {
            engine_call(base, kUnpinRva, holder, nullptr);
            if (q[4] != 0) return false;
            if (!out) return true;
            std::memcpy(out, &q[5], sizeof(Entity));
            return out->valid();
        }
        if (!fiber_wait(0)) break;
    }
    engine_call(base, kUnpinRva, holder, nullptr);
    return false;
}

inline uintptr_t ready_base(uint32_t& out_size) {
    if (!on_script_thread() || title_timestamp() != kBuild1021) return 0;
    const uintptr_t base = title_base();
    out_size = title_image_size();
    return (base && out_size >= 0x4000000u) ? base : 0;
}

}  // namespace spawner

inline BOOL spawn_object(uint64_t modelKey, Vector3 pos, Object* out) {
    uint32_t imgSize = 0;
    const uintptr_t base = spawner::ready_base(imgSize);
    if (!out || !base) return FALSE;
    const uint32_t token = spawner::task_token(base, imgSize, spawner::kObjectTask);
    if (!token) return FALSE;
    uint64_t cells[11] = {modelKey, 0, 0, 0, 1, 0, 0, 0, 0, 0, token};
    std::memcpy(&cells[1], &pos, 16);
    uint64_t res[4]{};
    if (!native_invoke(spawner::kCreateObject, cells, 11, res, 4)) return FALSE;
    return spawner::finish_task(base, res[0], out) ? TRUE : FALSE;
}

inline BOOL spawn_ped(uint64_t modelKey, Vector3 pos, float heading, Ped* out) {
    uint32_t imgSize = 0;
    const uintptr_t base = spawner::ready_base(imgSize);
    if (!out || !base) return FALSE;
    const uint32_t token = spawner::task_token(base, imgSize, spawner::kPedTask);
    if (!token) return FALSE;
    uint64_t cells[14] = {modelKey, 0, 0, 0, 1, 0, 1, 0, 0, static_cast<uint32_t>(-15793149), 1, 0, 0, token};
    std::memcpy(&cells[1], &pos, 16);
    std::memcpy(&cells[3], &heading, 4);
    uint64_t res[4]{};
    if (!native_invoke(spawner::kCreatePed, cells, 14, res, 4)) return FALSE;
    if (!spawner::finish_task(base, res[0], out)) return FALSE;
    const uint64_t vis[3] = {out->a, out->b, 1};
    native_invoke(spawner::kSetVisible, vis, 3, nullptr, 0);
    return TRUE;
}

inline BOOL spawn_vehicle(uint64_t modelKey, Vector3 pos, float heading, Vehicle* out) {
    uint32_t imgSize = 0;
    const uintptr_t base = spawner::ready_base(imgSize);
    if (!out || !base) return FALSE;
    const uint32_t token = spawner::task_token(base, imgSize, spawner::kVehicleTask);
    if (!token) return FALSE;
    uint64_t cells[14] = {modelKey, 0, 0, 0xFFFFFFFF00000000ull};
    std::memcpy(&cells[4], &pos, 12);
    std::memcpy(&cells[6], &heading, 4);
    cells[7] = 0x10100ull;
    cells[10] = 0xBF80000000000000ull;
    cells[13] = token;
    uint64_t res[4]{};
    if (!native_invoke(spawner::kCreateVehicle, cells, 14, res, 4)) return FALSE;
    return spawner::finish_task(base, res[0], out) ? TRUE : FALSE;
}

}  // namespace ffr
