// Cage Nights - native PengVIn mod.
// SPDX-License-Identifier: GPL-3.0-or-later
// Everything that talks to the game runs on one script fiber; the overlay only reads a snapshot.
#include "pengvin_native.hpp"
#include "patrol/bridge.hpp"
#include "logic.hpp"

#include <cstdarg>
#include <cstddef>
#include <functional>
#include <set>
#include <unordered_map>

using namespace fc;
namespace fs = std::filesystem;

namespace {

// ---------------------------------------------------------------- settings (written by the Rust shell)
struct Settings {
    std::atomic<bool> enabled{true}, anyHour{false}, koCam{true}, hitStop{true};
    std::atomic<bool> undercard{true}, limp{true}, walls{true}, scaling{true}, betting{true}, referee{true}, walkIn{true}, survival{true};
    std::atomic<int> crowd{0}, fights{0}, tough{100}, damage{100}, volume{60}, hudScale{100}, music{100}, pin{1}, aggression{100}, heavy{100}, maxBet{1000}, difficulty{60}, opponents{0};
    std::atomic<bool> logo{true}, noWeapons{true};
    std::atomic<int> badge{3};
    std::atomic<bool> cleanSheet{true}, gameUi{true}, gamePrompts{false}, crowdNoise{false};
} S;
std::atomic<int64_t> g_payAsk{0};   // money waiting for the wallet
std::atomic<int64_t> g_paid{0};     // how much of it the wallet took or gave
std::atomic<int64_t> g_cash{-1};    // what is in the wallet, below 0: not known
std::atomic<int> g_payState{0};     // 0 idle, 1 asked, 4 the wallet is on it, 2 paid, 3 refused

// ---------------------------------------------------------------- log
std::mutex g_logMx;
FILE* g_logFile = nullptr;
std::atomic<bool> g_logOn{false};  // the "Test log" switch
void logf(const char* fmt, ...) {
    if (!g_logOn) return;
    char buf[700];
    va_list ap; va_start(ap, fmt); std::vsnprintf(buf, sizeof buf, fmt, ap); va_end(ap);
    std::lock_guard<std::mutex> l(g_logMx);
    if (!g_logFile) return;
    std::fprintf(g_logFile, "%9.3f  %s\n", static_cast<double>(ffr::now_ms() - 100000) / 1000.0, buf);
    std::fflush(g_logFile);
}

// ---------------------------------------------------------------- game calls
// A call this build doesn't have is logged once and then skipped, never fatal.
std::set<uint64_t> g_missing;
template <class R, class... A> R N(uint64_t id, A... a) {
    if (!ffr::native_exists(id)) {
        if (g_missing.insert(id).second) logf("missing game call 0x%016llX", static_cast<unsigned long long>(id));
        if constexpr (std::is_void_v<R>) return; else return R{};
    }
    return vh::invoke<R>(id, a...);
}
Vector3 vec(const V3& p) { return {p.x, p.y, p.z, 0.f}; }
V3 v3(const Vector3& p) { return {p.x, p.y, p.z}; }
Ped me() { return N<Entity>(0x6471F11FF69D8A77ull); }
bool exists(const Entity& e) { return e.valid() && N<bool>(0xD1F0E9882BD42914ull, e); }
bool dead(const Entity& e) { return N<bool>(0x18AFB44582A4E077ull, e); }
V3 where(const Entity& e) { return v3(N<Vector3>(0x6C660BB25792A0F9ull, e, false)); }
int health(const Entity& e) { return N<int>(0x158C3F087DC97878ull, e); }
int maxHealth(const Entity& e) { return N<int>(0x92E8F3C3EA28A89Full, e, false); }
void setHealth(const Entity& e, int hp) { N<void>(0x742054EA53D89812ull, e, hp, Entity{}, false, false); }
void place(const Entity& e, const V3& p) { N<void>(0xF9F5FD94F97BC258ull, e, vec(p), false, false, false, false, -1.f); }
// A person by the middle of the body, as where() gives it. place() takes the height of the feet for people and adds the rest.
void placePed(const Ped& p, const V3& at) { N<void>(0x53E25C7ADC65CCAEull, p, vec(at), false, false, false, -1.f); }  // SET_ENTITY_COORDS_NO_OFFSET
void face(const Entity& e, float h) { N<void>(0xBA3B9AE430D463F9ull, e, h); }
void freeze(const Entity& e, bool on) { N<void>(0x294E68AB82610485ull, e, on); }
void timeScale(float f) { N<void>(0xAF7AB7A9697D509Full, f); }
int hourNow() { return N<int>(0x3D4E6E6637D30DF7ull); }
int dayNow() { return N<int>(0x3ABB7F5A20D02869ull); }
constexpr uint32_t kFists = 0x5595784fu;
void fists(const Ped& p) {
    alignas(16) uint64_t cur[2]{};
    if (N<bool>(0x465FE2ABC5781BB4ull, p, &cur[0], 0, false) && static_cast<uint32_t>(cur[0]) == kFists) return;  // don't cut a punch short
    N<void>(0xAB6883F352096D4Dull, p, kFists, true, 0, false, false, 0);
}
void clearTasks(const Ped& p) { N<void>(0x834CDF67555CB075ull, p, false, false); }
void attack(const Ped& p, const Ped& t) { N<void>(0xF8453B7B0E991B7Bull, p, t, 0u, 0, 0, 0); }
void movement(const Ped& p, int m) { N<void>(0x65042FA8B2635EFFull, p, m); }
void scenario(const Ped& p, const char* s) { N<void>(0xEDD6EAB0ADB4ABC9ull, p, joaat(s), 0, true, 0u, 0.f, false); }
bool groundAt(V3& p) {
    alignas(16) float z[4]{}; alignas(16) float n[4]{};
    if (!N<bool>(0x9CE61954D5D63565ull, vec({p.x, p.y, p.z + 1.5f}), &z[0], &n[0])) return false;
    if (!std::isfinite(z[0]) || std::fabs(z[0] - p.z) > 3.f) return false;
    p.z = z[0];
    return true;
}
enum Kind { KPed, KVeh, KObj };
void destroy(Entity e, Kind k) {
    if (!exists(e) || e == me()) return;
    N<void>(0xF7D1A79123E63D77ull, e, true, true);
    alignas(16) Entity r = e;
    N<void>(k == KPed ? 0x066C9A3A33F10EBFull : k == KVeh ? 0x73B58F071DF56F62ull : 0x42E65B68B32C7387ull, &r);
    if (exists(e)) { r = e; N<void>(0x42E65B68B32C7387ull, &r); }
}
void guiTick();
void wait(uint32_t ms = 0) {
    guiTick();
    if (ffr::g_shutting_down || !ffr::fiber_wait(ms)) throw ffr::FiberCancelled{};
}

// ---------------------------------------------------------------- sound: short synthetic clips
std::vector<float> g_bell, g_roar, g_thud;
void makeSounds() {
    constexpr int R = 48000;
    Rng r;
    g_bell.assign(R * 2, 0.f);
    for (int hit = 0; hit < 3; ++hit)
        for (size_t i = static_cast<size_t>(hit) * R / 4; i < g_bell.size(); ++i) {
            const float t = static_cast<float>(i) / R - hit * 0.25f;
            g_bell[i] += 0.16f * std::exp(-3.2f * t) * (std::sin(6.2832f * 1180 * t) + 0.6f * std::sin(6.2832f * 2510 * t) + 0.35f * std::sin(6.2832f * 3890 * t));
        }
    g_roar.assign(R * 2, 0.f);
    float a = 0, b = 0;
    for (size_t i = 0; i < g_roar.size(); ++i) {
        const float t = static_cast<float>(i) / R, n = static_cast<float>(r.below(2001)) / 1000.f - 1.f;
        a += 0.10f * (n - a); b += 0.02f * (a - b);
        g_roar[i] = std::clamp((a - b) * 2.2f * std::min(1.f, t * 6.f) * std::min(1.f, (2.f - t) * 0.9f), -1.f, 1.f);
    }
    g_thud.assign(R / 5, 0.f);
    for (size_t i = 0; i < g_thud.size(); ++i) {
        const float t = static_cast<float>(i) / R;
        g_thud[i] = 0.8f * std::exp(-26.f * t) * std::sin(6.2832f * (95.f - 160.f * t) * t);
    }
}
void sound(const std::vector<float>& s, uint32_t slot, float gain) {
    if (&s == &g_roar && !S.crowdNoise) return;  // filtered noise: heard as odd rather than as a crowd
    const float v = static_cast<float>(S.volume.load()) / 100.f * gain;
    if (v > 0.01f) ffr::audio_play_pcm(slot, 48000, 1, s.data(), s.size(), v);
}

// ---------------------------------------------------------------- what the overlay shows
struct Hud {
    bool fight = false;
    bool under = false;                       // two others are fighting
    std::string foe, foeSub, foeRec, you, who, line, prompt, big, bigSub, info, toast, toastSub, toastIcon, left, right;
    float foeHp = 0, youHp = 0, foeGas = 0, youGas = 1, leftHp = 0, rightHp = 0;
    uint64_t toastStart = 0, toastEnd = 0, bigStart = 0;
    int foeDowns = 0, youDowns = 0;
    uint64_t heavyAt = 0;
    std::string bet, betLine;  // during a bout; while choosing
    uint64_t lineEnd = 0, bigEnd = 0;
    std::string bigImage;
    float br = 1, bg = 1, bb = 1;
    bool nLine = false, nToast = false, nPrompt = false, nInfo = false;  // shown by the game itself: not drawn here
};
std::mutex g_hudMx;
Hud g_hud;
template <class F> void hud(F f) { std::lock_guard<std::mutex> l(g_hudMx); f(g_hud); }
void say(const std::string& s, uint32_t ms = 4000, const char* who = "MARGUERITE") {
    hud([&](Hud& h) { h.line = s; h.who = who; h.lineEnd = ffr::now_ms() + ms; });
    logf("say: %s", s.c_str());
}
void toast(const char* icon, const std::string& s, const std::string& sub = "", uint32_t ms = 5000) {
    hud([&](Hud& h) { h.toast = s; h.toastSub = sub; h.toastIcon = icon; h.toastStart = ffr::now_ms(); h.toastEnd = h.toastStart + ms; });
    logf("note: %s %s", s.c_str(), sub.c_str());
}
void big(const std::string& s, const std::string& sub, uint32_t ms, float r = 1, float g = 1, float b = 1, const char* img = "") {
    hud([&](Hud& h) { h.big = s; h.bigSub = sub; h.bigStart = ffr::now_ms(); h.bigEnd = h.bigStart + ms; h.br = r; h.bg = g; h.bb = b; h.bigImage = img; });
}
void prompt(const std::string& s) { hud([&](Hud& h) { h.prompt = s; }); }
std::atomic<bool> g_padLast{false};  // the last thing touched was the pad
std::string g_dir, g_data;
std::string slurp(const std::string& p) {
    std::ifstream f(p, std::ios::binary); std::stringstream s; s << f.rdbuf(); return s.str();
}
#include "game_ui.hpp"
void info(const std::string& s) { hud([&](Hud& h) { h.info = s; }); }

// ---------------------------------------------------------------- input: E / D-pad right = yes, Q / D-pad left = no
struct Keys {
    bool e = false, q = false;
    bool yes = false, no = false;
    std::atomic<bool>& pad = g_padLast;  // prompts show its buttons
    void poll() {
        pengvin_pad_t p{};
        bool pe = false, pq = false;
        if (ffr::pad_state(0, &p)) { pe = (p.buttons & (1u << 9)) != 0; pq = (p.buttons & (1u << 8)) != 0; }
        const bool f = ffr::window_focused();
        if (p.buttons) pad = true;
        else if (f && (ffr::is_key_down('W') || ffr::is_key_down('A') || ffr::is_key_down('S') || ffr::is_key_down('D') || ffr::is_key_down('E') || ffr::is_key_down('Q'))) pad = false;
        const bool ne = pe || (f && ffr::is_key_down('E')), nq = pq || (f && ffr::is_key_down('Q'));
        yes = ne && !e; no = nq && !q; e = ne; q = nq;
    }
} g_keys;

// ---------------------------------------------------------------- state
struct Thing { Entity e; Kind kind; bool crowd = false; V3 pos; };
struct Host { Ped ped; std::string name; V3 pos; bool doctor = false; };
std::vector<Venue> g_venues;
std::vector<std::string> g_men, g_women, g_crowdModels;
std::unordered_map<std::string, int> g_glyph;  // file name -> width in pixels
Career g_career;
Rng g_rng;
std::vector<Thing> g_things;
std::vector<Host> g_hosts;
Ped g_foe{};
int g_scene = -1;
int g_cam = 0;
bool g_slow = false;
int g_wantedMax = -1;
int g_foughtNight = -1;

void saveCareer() {
    const std::string p = g_data + "/record.ini", t = p + ".tmp";
    { std::ofstream f(t, std::ios::trunc); f << writeCareer(g_career); if (!f) { logf("could not save the record"); return; } }
    std::error_code ec; fs::rename(t, p, ec);
    if (ec) logf("could not save the record: %s", ec.message().c_str());
}
bool isOpen() { return S.anyHour || isNight(hourNow()); }

// ---------------------------------------------------------------- the badge on the map
// The picture is put into the game's own texture store as a new dictionary, and the entry of the pin's
// sprite is pointed at a copy of its record that names our picture. Every engine function is compared byte by byte first; if
// anything differs, or an earlier try never came back, the game's own fist stays.
constexpr uint64_t kBadgeDict = 0x5643414745420001ull;
constexpr uint32_t kBadgeTex = 0xce4268d4u, kPinSprite = 0xf140e308u;
struct Logo {
    enum { Fresh, Waiting, On, Off } state = Fresh;
    uint64_t entry = 0, old = 0;    // the table's slot and what stood in it
    alignas(16) uint8_t record[0x70]{};
    int tries = 0;
    uint64_t proven = 0;            // after this long on the map the try counts as good
} g_logo;
bool memWrite(uint64_t at, uint64_t value) {
    const auto* h = ffr::host();
    return h && h->memory.write && h->memory.write(at, reinterpret_cast<const uint8_t*>(&value), 8);
}
// Puts the picture into the store. False: not possible, and why is in the log.
bool logoUpload() {
    const std::string raw = slurp(g_dir + "/ui/badge.rgba");
    constexpr uint32_t side = 64;
    if (raw.size() != side * side * 4) { logf("map badge: picture missing"); return false; }
    // Grey, the pin's own purple goes on top.
    static std::vector<uint8_t> px;
    px.assign(raw.begin(), raw.end());
    int top = 1;
    for (size_t i = 0; i < px.size(); i += 4) if (px[i + 3]) top = std::max<int>(top, std::max({px[i], px[i + 1], px[i + 2]}));
    for (size_t i = 0; i < px.size(); i += 4) px[i] = px[i + 1] = px[i + 2] = static_cast<uint8_t>(std::min(255, std::max({px[i], px[i + 1], px[i + 2]}) * 255 / top));
    return storePicture(kBadgeDict, kBadgeTex, px, side);
}
// Points the pin's sprite at our picture. 1 done, 0 the table isn't there yet, -1 no use.
int logoPoint(uint64_t base) {
    uint64_t table = 0; uint16_t count = 0;
    if (!ffr::mem_read(base + 0x999a9c8u, &table, 8) || !ffr::mem_read(base + 0x999a9d0u, &count, 2) || !table || !count) return 0;
    for (uint32_t i = 0; i < count; ++i) {
        const uint64_t e = table + i * 16ull;
        uint64_t rec = 0, dict = 0; uint32_t tex = 0;
        if (!ffr::mem_read(e + 8, &rec, 8) || !rec || !ffr::mem_read(rec + 0x40, &tex, 4) || tex != kPinSprite) continue;
        if (!ffr::mem_read(rec + 8, &dict, 8) || !pictureStored(dict)) continue;
        if (!ffr::mem_read(rec, g_logo.record, sizeof g_logo.record)) return -1;
        std::memcpy(g_logo.record + 8, &kBadgeDict, 8); std::memcpy(g_logo.record + 0x40, &kBadgeTex, 4);
        if (!memWrite(e + 8, reinterpret_cast<uint64_t>(g_logo.record))) return -1;
        g_logo.entry = e + 8; g_logo.old = rec;
        return 1;
    }
    return 0;
}
void logoOff() {
    uint64_t now = 0;
    if (g_logo.entry && ffr::mem_read(g_logo.entry, &now, 8) && now == reinterpret_cast<uint64_t>(g_logo.record)) memWrite(g_logo.entry, g_logo.old);
    if (g_logo.proven) { std::error_code ec; fs::remove(g_data + "/logo.try", ec); g_logo.proven = 0; }
    g_logo.entry = g_logo.old = 0;
    if (g_logo.state == Logo::On || g_logo.state == Logo::Waiting) g_logo.state = Logo::Fresh;
}
// True when the badge has just come on or gone: the pins are made anew then.
bool keepLogo() {
    if (!S.logo) { const bool was = g_logo.state == Logo::On; logoOff(); return was; }
    if (g_logo.state == Logo::Off) return false;
    const uint64_t base = ffr::title_base(), store = base + kStore;
    const std::string mark = g_data + "/logo.try";
    std::error_code ec;
    if (g_logo.state == Logo::On) {
        uint64_t now = 0;
        if (g_logo.proven && ffr::now_ms() > g_logo.proven) { g_logo.proven = 0; fs::remove(mark, ec); }
        if (ffr::mem_read(g_logo.entry, &now, 8) && now == reinterpret_cast<uint64_t>(g_logo.record)) return false;
        g_logo.state = Logo::Waiting; g_logo.entry = 0;
        logf("map badge: the game rebuilt its table");
        if (++g_logo.tries > 8) { g_logo.state = Logo::Off; return false; }
    }
    if (g_logo.state == Logo::Fresh) {
        uint64_t vt = 0;
        if (!ffr::mem_read(store, &vt, 8) || !vt) return false;  // too early
        const bool same = textureCodeSame();
        if (!same) { logf("map badge: the game's code is not as expected, the fist stays"); g_logo.state = Logo::Off; return false; }
        if (fs::exists(mark, ec)) { logf("map badge: the last try never came back, the fist stays (delete logo.try to try again)"); g_logo.state = Logo::Off; return false; }
        g_logo.state = Logo::Waiting;
    }
    { std::ofstream f(mark); f << "1"; }
    const int r = logoUpload() ? logoPoint(base) : -1;
    if (r <= 0) fs::remove(mark, ec);
    if (r < 0) { g_logo.state = Logo::Off; return false; }
    if (!r) return false;
    g_logo.state = Logo::On; g_logo.proven = ffr::now_ms() + 15000;
    logf("map badge: on");
    return true;
}

// A map pin belongs to the title script it was made on and goes with it: pins made while the save loads are gone half
// a second later. So whether each is still there is read in the title's pin pool, and a lost one is made again.
struct Pin { int handle; size_t venue; };
int g_pinColour = -1;
// The pin's own style leaves the fist nearly black: the game's colour modifiers put a real one on it.
constexpr uint32_t kPinColours[] = {0x550E9B04u, 0x3B249995u, 0x1AD05544u, 0x5496DDC0u, 0x4A03AC42u, 0x3E772F40u, 0x0493C56Cu, 0x020EAFA0u, 0xBAA4FFB4u};  // pink, purple, gold, orange, red, white, green, pale yellow, light blue
int pinColour() { return std::clamp(g_logo.state == Logo::On ? S.badge.load() : S.pin.load(), 1, 9); }  // the badge is drawn in one colour: the map only takes its brightness
void tintPin(int b) {
    const bool ok = N<bool>(0x40E921D099D2C9B5ull, b, kPinColours[pinColour() - 1]);  // BLIP_ADD_MODIFIER
    logf("map pin colour %d %s", pinColour(), ok ? "on" : "refused");
}
std::vector<Pin> g_pins;
bool pinThere(int handle) {
    const uint32_t h = static_cast<uint32_t>(handle);
    uint64_t pool = 0, base = 0, flags = 0; uint32_t stride = 0, cap = 0, mask = 0, flag = 0, id = 0;
    if (!ffr::mem_read(ffr::title_base() + 0x7BC6828u, &pool, 8) || !ffr::mem_read(pool, &base, 8) || !ffr::mem_read(pool + 8, &stride, 4) ||
        !ffr::mem_read(pool + 0xC, &cap, 4) || !ffr::mem_read(pool + 0x28, &flags, 8) || !ffr::mem_read(pool + 0x30, &mask, 4)) return true;
    if (stride < 0x150 || stride > 0x1000 || !cap || cap > 20000 || !mask) return true;  // not readable: never make pins twice
    const uint32_t slot = h >> 8;
    if (slot >= cap) return false;
    if (!ffr::mem_read(flags + slot * 4ull, &flag, 4)) return true;
    if (~flag & mask) return false;
    return !ffr::mem_read(base + static_cast<uint64_t>(slot) * stride + 0x140, &id, 4) || id == h;
}
void namePin(int handle, const std::string& name) { withText(name, [&](uint64_t* v) { N<void>(0x6D506409F43F5177ull, handle, v); }); }
void removeBlips() {
    if (g_pins.empty()) return;
    for (const Pin& b : g_pins) {
        if (!pinThere(b.handle)) continue;
        alignas(16) uint64_t c[2] = {static_cast<uint32_t>(b.handle), 0};
        N<void>(0xB8555AB50D3C3625ull, &c[0]);
    }
    g_pins.clear();
    logf("map pins off");
}
void keepBlips() {
    if (keepLogo()) removeBlips();
    if (g_pinColour != pinColour()) {
        for (const Pin& b : g_pins) if (g_pinColour > 0) { N<bool>(0xC2873E904FA62842ull, b.handle, kPinColours[g_pinColour - 1]); tintPin(b.handle); }
        g_pinColour = pinColour();
    }
    const size_t before = g_pins.size();
    g_pins.erase(std::remove_if(g_pins.begin(), g_pins.end(), [](const Pin& b) { return !pinThere(b.handle); }), g_pins.end());
    const size_t lost = before - g_pins.size();
    size_t made = 0;
    for (size_t i = 0; i < g_venues.size(); ++i) {
        if (std::any_of(g_pins.begin(), g_pins.end(), [i](const Pin& b) { return b.venue == i; })) continue;
        const Venue& v = g_venues[i];
        const int b = N<int>(0x09692FFDAAB262ACull, 0xfa79d23fu, vec(v.hosts.empty() ? v.pos : v.hosts[0].pos));
        if (b == 0 || b == -1) continue;
        N<void>(0xF812ADA38B08B2CDull, b, 0xf140e308u, false);
        namePin(b, "Cage Nights: " + v.name + (S.anyHour ? "" : " (22:00-04:00)"));
        tintPin(b);
        g_pins.push_back({b, i});
        ++made;
    }
    if (made || lost) logf("map pins: %zu on, %zu made, %zu had gone with their script", g_pins.size(), made, lost);
}
void camOff() {
    if (!g_cam) return;
    N<void>(0x1B6BD1B0CCD7EE98ull, false, true, 600, true, false, 0);
    N<void>(0x9EC7FF3778D6A435ull, g_cam, false);
    N<void>(0x2802AEBAB1981F49ull, g_cam, false);
    g_cam = 0;
}
void camOn(const V3& from, const V3& at, float fov) {
    camOff();
    g_cam = N<int>(0x15B993B9A8320786ull, joaat("DEFAULT_SCRIPTED_CAMERA"), true);
    if (g_cam == 0 || g_cam == -1) { g_cam = 0; return; }
    N<void>(0x611B6219061182BEull, g_cam, vec(from), true);
    N<void>(0x77262BD6D89991A6ull, g_cam, fov);
    N<void>(0xE3C5BF3D6B74C6CBull, g_cam, vec(at));
    N<void>(0x1B6BD1B0CCD7EE98ull, true, false, 0, true, false, 0);
}
void slow(float f) { timeScale(f); g_slow = f < 0.99f; }
void copsOff() {
    const bool first = g_wantedMax < 0;
    if (g_wantedMax < 0) g_wantedMax = std::max(0, N<int>(0x1D4867B52FB3052Eull));
    N<void>(0x11DC91E6D75B42D3ull, 0);
    // Only when there is something to clear: it takes everybody out of a fight with you.
    if (first || N<int>(0xF6740262543ACD06ull, me()) > 0) N<void>(0x6D738559B1B46693ull, me());
}
void copsBack() {
    if (g_wantedMax >= 0) N<void>(0x11DC91E6D75B42D3ull, g_wantedMax > 0 ? g_wantedMax : 5);
    g_wantedMax = -1;
}
bool g_guarded = false;
void guardMe(bool on) {
    if (on == g_guarded) return;
    g_guarded = on;
    N<void>(0x3BD903475A3C78C9ull, me(), on);  // SET_ENTITY_INVINCIBLE
}
// Hurt: the game's own injured walk, stronger the worse it is. Off while fighting.
int g_limp = 0;
uint64_t g_limpNext = 0;
void limp(int injury) {
    const int want = S.limp && S.enabled ? injury : 0;
    const uint64_t now = ffr::now_ms();
    if (want == g_limp && (!want || now < g_limpNext)) return;
    N<void>(0xA7167B7E74C34F7Eull, me(), want > 0, limpStrength(want));
    if (want != g_limp) logf("limp %s (injury %d)", want ? "on" : "off", injury);
    g_limp = want; g_limpNext = now + 5000;
}
extern std::atomic<bool> g_lightOn, g_noWeapons, g_noTrigger, g_noPunch;
extern std::atomic<uint64_t> g_everyAlive;
// The criminal profile: the game books every punch at the opponent as an assault. Not in a fair fight: nothing is booked
// from bell to bell of your own bouts and three seconds after, for hits still being worked out. 0 = booked as usual, ~0 = fight on, else until when.
std::atomic<uint64_t> g_unbooked{0};
std::atomic<int> g_unbookedN{0};
void profileOff() { g_unbooked = ~0ull; g_unbookedN = 0; }
void profileBack() {
    if (g_unbooked != ~0ull) return;
    g_unbooked = ffr::now_ms() + 3000;
    logf("criminal profile: %d entries kept out of it", g_unbookedN.load());
}
// Hand everything global back to the game. Safe to call at any time on the script thread.
void restoreWorld() {
    if (g_slow) slow(1.f);
    camOff();
    guardMe(false);
    copsBack(); profileBack();
    g_lightOn = g_noWeapons = g_noTrigger = g_noPunch = false; g_everyAlive = 0;
}
void stopUndercard();
void stopMusic();
void wallsDown();
void standInDown();
void refereeOut();
void clearScene() {
    if (g_scene >= 0) logf("scene at %s cleared (%zu things)", g_venues[g_scene].name.c_str(), g_things.size());
    stopUndercard(); refereeOut(); wallsDown(); standInDown(); stopMusic();
    if (g_foe.valid()) { destroy(g_foe, KPed); g_foe = {}; }
    for (const Thing& t : g_things) destroy(t.e, t.kind);
    g_things.clear(); g_hosts.clear(); g_scene = -1;
}
struct Left { bool walked = false; };  // thrown when the player is gone, dead or the mod is switched off

// ---------------------------------------------------------------- every frame
// The script the mod rides on runs in about every third frame only. What the game wants said in every single frame - a drawn
// light, a blocked button - is said from here: PengVIn calls this for each script of the title, whichever comes first does it.
std::atomic<bool> g_lightOn{false}, g_noWeapons{false}, g_noTrigger{false}, g_noPunch{false};
std::atomic<float> g_lightX{0}, g_lightY{0}, g_lightZ{0};
std::atomic<uint64_t> g_everyAlive{0};   // somebody still wants it: runs out by itself
std::atomic<uint32_t> g_everyFrame{0}, g_everyCount{0};
uint64_t g_observer = 0;
constexpr const char* kWeaponKeys[] = {
    "INPUT_OPEN_WHEEL_MENU", "INPUT_SELECT_WEAPON", "INPUT_SELECT_WEAPON_MELEE", "INPUT_SELECT_WEAPON_HANDGUN", "INPUT_SELECT_WEAPON_SHOTGUN", "INPUT_SELECT_WEAPON_SMG",
    "INPUT_SELECT_WEAPON_AUTO_RIFLE", "INPUT_SELECT_WEAPON_SNIPER", "INPUT_SELECT_WEAPON_HEAVY", "INPUT_SELECT_WEAPON_SPECIAL", "INPUT_NEXT_WEAPON", "INPUT_PREV_WEAPON",
    "INPUT_SELECT_NEXT_WEAPON", "INPUT_SELECT_PREV_WEAPON", "INPUT_SELECT_ITEM_WHEEL", "INPUT_SELECT_NEXT_WHEEL", "INPUT_SELECT_QUICKSELECT_THROWN",
    "INPUT_SELECT_QUICKSELECT_SIDEARMS_LEFT", "INPUT_SELECT_QUICKSELECT_SIDEARMS_RIGHT", "INPUT_SELECT_QUICKSELECT_PRIMARY_LONGARM", "INPUT_SELECT_QUICKSELECT_SECONDARY_LONGARM",
    "INPUT_SELECT_QUICKSELECT_MELEE_NO_UNARMED", "INPUT_SELECT_QUICKSELECT_DUALWIELD", "INPUT_QUICK_EQUIP_ITEM", "INPUT_TOGGLE_HOLSTER", "INPUT_PICKUP", "INPUT_PICKUP_CARRIABLE",
    "INPUT_PICKUP_CARRIABLE2", "INPUT_INTERACT_HIT_CARRIABLE", "INPUT_THROW", "INPUT_THROW_GRENADE", "INPUT_WEAPON_SPECIAL", "INPUT_WEAPON_SPECIAL_TWO", "INPUT_DETONATE"};
constexpr uint64_t kLight = 0xF206D80B2D261FB3ull, kNoControl = 0xF863094301664992ull;
bool everyFrame(uintptr_t, uintptr_t, uint32_t frame) {
    if (ffr::g_shutting_down || ffr::now_ms() > g_everyAlive.load(std::memory_order_relaxed)) return false;
    if (g_everyFrame.exchange(frame, std::memory_order_relaxed) == frame) return false;
    g_everyCount.fetch_add(1, std::memory_order_relaxed);
    if (g_lightOn && ffr::native_exists(kLight)) vh::invoke<void>(kLight, Vector3{g_lightX, g_lightY, g_lightZ, 0.f}, 255, 236, 205, 14.f, 6.f);
    if (!ffr::native_exists(kNoControl)) return false;
    static const std::vector<uint32_t> weapons = [] { std::vector<uint32_t> v; for (const char* k : kWeaponKeys) v.push_back(joaat(k)); return v; }();
    static const uint32_t trigger[] = {joaat("INPUT_ATTACK"), joaat("INPUT_ATTACK2"), joaat("INPUT_AIM"), joaat("INPUT_RELOAD")};
    static const uint32_t punch[] = {joaat("INPUT_MELEE_ATTACK"), joaat("INPUT_MELEE_ATTACK_LIGHT"), joaat("INPUT_MELEE_ATTACK_HEAVY"), joaat("INPUT_MELEE_ATTACK_ALTERNATE"), joaat("INPUT_ATTACK"), joaat("INPUT_ATTACK2"), joaat("INPUT_MELEE_GRAPPLE"), joaat("INPUT_MELEE_GRAPPLE_ATTACK")};
    auto off = [](uint32_t k) { vh::invoke<void>(kNoControl, 0, k, false); };
    if (g_noWeapons) for (uint32_t k : weapons) off(k);
    if (g_noTrigger) for (uint32_t k : trigger) off(k);
    if (g_noPunch) for (uint32_t k : punch) off(k);
    return false;
}
void everyFrameOn() {
    const auto* h = ffr::host();
    if (g_observer || !h || !h->memory_ext.register_script_observer) return;
    g_observer = h->memory_ext.register_script_observer(h->memory_ext.ctx, reinterpret_cast<pengvin_script_observer_fn>(everyFrame), 0);
    logf(g_observer ? "called in every frame" : "no per-frame call from the host: light and weapon lock may flicker");
}
void everyFrameOff() {
    g_lightOn = g_noWeapons = g_noTrigger = g_noPunch = false; g_everyAlive = 0;
    const auto* h = ffr::host();
    if (g_observer && h && h->memory_ext.unregister_script_observer) h->memory_ext.unregister_script_observer(h->memory_ext.ctx, g_observer);
    g_observer = 0;
}

// No weapons in the ring: the buttons are off, and whoever still has something in hand has it put away. Until it is gone nothing
// he does counts. True while the player is armed.
struct NoWeapons { uint64_t since = 0, until = 0; bool said = false; } g_arms;
bool disarm(const Ped& p) {
    const uint64_t now = ffr::now_ms();
    alignas(16) uint64_t cur[2]{};
    const bool known = N<bool>(0x465FE2ABC5781BB4ull, p, &cur[0], 0, false);
    const uint32_t has = static_cast<uint32_t>(cur[0]);
    const bool armed = S.noWeapons && known && has && has != kFists && N<bool>(0xF5C1568E3496F097ull, p, 7);  // IS_PED_ARMED: anything
    if (armed) {
        if (!g_arms.since) { g_arms.since = now; logf("weapon 0x%08X in the ring: put away", has); }
        g_arms.until = now + 400;
        N<void>(0xAB6883F352096D4Dull, p, kFists, true, 0, false, false, 0);
        if (!g_arms.said && now - g_arms.since > 150) { g_arms.said = true; toast("warning.png", "Bare hands", "No weapons in the ring", 3000); }
    } else if (now > g_arms.until) g_arms = {};
    // Never more than three seconds without fists, should the game ever call them a weapon.
    g_noTrigger = now < g_arms.until && now - g_arms.since < 3000;
    return now < g_arms.until;
}

// ---------------------------------------------------------------- the scene
bool farAway(const Venue& v, float d) { const Ped p = me(); return !exists(p) || dist2d(where(p), v.pos) > d; }
Ped standing(const std::string& model, const V3& pos, float h, bool crowd) {
    Ped p{};
    if (!ffr::spawn_ped(modelKey(model), vec(pos), h, &p) || !p.valid()) { logf("no ped for %s", model.c_str()); return {}; }
    g_things.push_back({p, KPed, crowd, pos});
    N<void>(0xF7D1A79123E63D77ull, p, true, true);
    N<void>(0x9268240B607556B2ull, p, true);
    N<void>(0x837128368F5D2EECull, p, 0, false);
    N<void>(0xF043FD1068E2C789ull, p, true);
    face(p, h);
    return p;
}
// A big prop (the cage) isn't in memory yet: placed at once, the game gives none back in time. So it is loaded first.
bool loadModel(uint64_t key, uint32_t ms) {
    const uint64_t start = ffr::now_ms();
    for (;;) {
        N<void>(0x9DB903CF05D701C5ull, key, false);
        if (N<bool>(0x622A2E49ED7C4747ull, key)) return true;
        if (ffr::now_ms() - start > ms) return false;
        wait(100);
    }
}
void object(const std::string& model, V3 pos, float yaw, bool onGround, int maxTries = 2, uint32_t loadMs = 12000) {
    Object o{};
    const uint64_t key = modelKey(model), start = ffr::now_ms();
    bool loaded = false;
    for (int tries = 1; tries <= maxTries && !o.valid(); ++tries) {
        loaded = loadModel(key, loadMs);
        if (!loaded || !ffr::spawn_object(key, vec(pos), &o)) o = {};
    }
    const double took = static_cast<double>(ffr::now_ms() - start) / 1000.0;
    if (!o.valid()) { logf("no object for %s after %.1f s (model %s)", model.c_str(), took, loaded ? "loaded" : "not loaded"); return; }
    if (took > 1.0) logf("%s placed after %.1f s", model.c_str(), took);
    g_things.push_back({o, KObj, false, pos});
    N<void>(0xF7D1A79123E63D77ull, o, true, true);
    N<void>(0x0121BBE16337CEB2ull, o, vec({0, 0, yaw}), 2, false);
    if (onGround) N<bool>(0x11DF055CA757AF15ull, o, true, false);
    freeze(o, true);
}
// ---------------------------------------------------------------- music: the game's own radio on props and parked cars
constexpr const char* kRadioModels[] = {"prop_am_speaker_portable_01a", "prop_am_excon_boombox_01a", "prop_am_stereo_01a", "prop_am_radio_01a"};
constexpr const char* kWallModels[] = {"prop_am_arcadegame_plasterboard_wall_01a", "prop_am_barrier_concrete_01a"};
constexpr const char* kCageModels[] = {"prop_am_fencetech_chainlink_05_1m", "prop_am_fencetech_chainlink_01_1m", "prop_am_fencetech_wire_security_01_1m", "prop_am_fencetech_chainlink_05_2m"};
// Asked for as soon as you come near, so they are in memory when they are needed.
void warmUp() {
    for (const char* m : kWallModels) N<void>(0x9DB903CF05D701C5ull, modelKey(m), false);
    for (const char* m : kCageModels) N<void>(0x9DB903CF05D701C5ull, modelKey(m), false);
    for (const char* m : kRadioModels) N<void>(0x9DB903CF05D701C5ull, modelKey(m), false);
}
struct Radio { Entity e; std::string what; int asked = 0; float volume = -1.f; };
std::vector<Radio> g_radios;
uint32_t g_station = 0;
uint64_t g_radioNext = 0;
int g_radioTries = 0;
float g_duck = 1.f;
bool radioOn(const Entity& e) { return N<bool>(0x2D6C7D8A73506B74ull, e); }
uint32_t stationOf(const Entity& e) { return N<uint32_t>(0x383462BD52AD0E50ull, e); }
uint32_t tunedTo(const Entity& e) { return N<uint32_t>(0x54A9D57ABE784094ull, e); }
// Every value the game's functions read is given: left out, the emitter was told "off" and the station "not now", and the
// speaker stayed on whatever station it had come up with (seen in play). Asked for a few times, then left alone: tuning
// again and again can be heard.
void tune(Radio& r) {
    const Entity& e = r.e;
    N<void>(0x8A6F13E7CB1538E6ull, e, 0, true);
    if (!radioOn(e)) { N<bool>(0x31B01D2DA84EFE7Bull, e, false); r.volume = -1.f; }
    if (g_station && r.asked < 4 && stationOf(e) != g_station && tunedTo(e) != g_station) {
        ++r.asked;
        N<bool>(0xBB4785FF35F169D8ull, e, g_station, true, false);
    }
    const float v = static_cast<float>(S.music.load()) / 100.f * g_duck;
    if (v != r.volume) { r.volume = v; N<bool>(0x3ABE57D595F9AD3Full, e, v, false); }
}
// The first of the game's own radios that can be placed.
void placeRadio(const V3& at, float yaw) {
    for (const char* m : kRadioModels) {
        const size_t before = g_things.size();
        object(m, at, yaw, true, 1, 1500);
        if (g_things.size() > before) { g_radios.push_back({g_things.back().e, m, 0, -1.f}); return; }
    }
}
void startMusic() {
    if (g_radios.empty()) return;
    // VCRR and Dirty South Classics, by car radio number.
    const int first = g_rng.chance(50) ? 17 : 5;
    g_station = N<uint32_t>(0xFB9357464D7135EAull, first);
    if (!g_station) g_station = N<uint32_t>(0xFB9357464D7135EAull, first == 17 ? 5 : 17);
    logf("music: %zu radios, station %d = 0x%08X", g_radios.size(), first, g_station);
    g_radioTries = 0; g_radioNext = 0;
    static bool listed = false;
    if (!listed) {
        listed = true;
        std::string all;
        for (int i = 0; i < 40; ++i) if (const uint32_t h = N<uint32_t>(0xFB9357464D7135EAull, i)) { char b[24]; std::snprintf(b, sizeof b, " %d=%08X", i, h); all += b; }
        logf("music: stations%s", all.c_str());
    }
}
void keepMusic() {
    if (g_radios.empty() || ffr::now_ms() < g_radioNext) return;
    g_radioNext = ffr::now_ms() + 3000;
    for (Radio& r : g_radios) if (exists(r.e)) tune(r);
    if (++g_radioTries == 3 || g_radioTries == 12)
        for (const Radio& r : g_radios)
            if (exists(r.e)) logf("music: %s %s, wanted 0x%08X, station 0x%08X, tuned 0x%08X, asked %d times, loudness %.2f, emitter %s, score %s", r.what.c_str(), radioOn(r.e) ? "on" : "OFF", g_station, stationOf(r.e), tunedTo(r.e), r.asked,
                                  N<float>(0x93D7D93C96518E53ull, r.e), N<bool>(0x74C4241B2912BA19ull, r.e, 0) ? "on" : "off", N<bool>(0xB01105C17BA003C5ull) ? "playing" : "silent");
}
void duck(float f) { if (g_duck != f) { g_duck = f; g_radioNext = 0; keepMusic(); } }
void stopMusic() {
    for (const Radio& r : g_radios) if (exists(r.e)) N<void>(0xE762788D92177600ull, r.e);
    g_radios.clear(); g_station = 0; g_duck = 1.f;
}

// ---------------------------------------------------------------- the set piece (the cage)
// Asked of the game directly, looked for every second in case it turns up late, asked again
// every half minute. Nothing waits for it. Until it is there, a cage of the game's own fence pieces stands in.
struct SetPiece { Entity e{}; uint64_t since = 0, look = 0, ask = 0; int asked = 0; bool standInTried = false; } g_set;
std::vector<Entity> g_standIn;
void standInDown() { for (const Entity& e : g_standIn) destroy(e, KObj); g_standIn.clear(); }
bool putBoards(const Venue& v, const char* m, bool visible, uint32_t loadMs, std::vector<Entity>& out) {
    const uint64_t key = modelKey(m);
    if (!loadModel(key, loadMs)) { logf("%s did not load", m); return false; }
    alignas(16) float lo[4]{}, hi[4]{};
    N<void>(0x2FAB58182347222Aull, key, &lo[0], &hi[0]);
    for (float f : {lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]}) if (!std::isfinite(f) || std::fabs(f) > 60.f) { hi[0] = lo[0]; hi[1] = lo[1]; }
    const auto plan = wallPlan(v, {lo[0], lo[1], lo[2]}, {hi[0], hi[1], hi[2]});
    if (plan.empty() || plan.size() > 60) { logf("%s has no usable size (%.2f x %.2f x %.2f)", m, hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]); return false; }
    for (const Wall& w : plan) {
        Object o{};
        if (!ffr::spawn_object(key, vec(w.pos), &o) || !o.valid()) continue;
        out.push_back(o);
        N<void>(0x37B27ED0E86B4B03ull, o, visible);
        N<void>(0xF7D1A79123E63D77ull, o, true, true);
        place(o, w.pos);
        N<void>(0x0121BBE16337CEB2ull, o, vec({0, 0, w.yaw}), 2, false);
        N<void>(0xF6BAC47309907DF6ull, o, true, true, true);
        freeze(o, true);
    }
    logf("%s: %zu of %zu boards (%s, %.2f x %.2f x %.2f)", visible ? "stand-in cage" : "walls up", out.size(), plan.size(), m, hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
    return !out.empty();
}
void setPiece(const Venue& v, bool mayAsk) {
    if (!v.hasCage || g_set.e.valid()) return;
    const uint64_t now = ffr::now_ms();
    if (now < g_set.look) return;
    g_set.look = now + 1000;
    const uint64_t key = modelKey(v.cage.model);
    if (!g_set.since) {
        g_set.since = now;
        logf("cage 0x%016llX: valid %d, in the game's files %d", static_cast<unsigned long long>(key), N<bool>(0xF848F103C6D37271ull, key) ? 1 : 0, N<bool>(0x8E930071290C4928ull, key) ? 1 : 0);
    }
    N<void>(0x9DB903CF05D701C5ull, key, false);
    const bool loaded = N<bool>(0x622A2E49ED7C4747ull, key);
    Entity e = N<Entity>(0xB6C9BC961EBC05DDull, vec(v.cage.pos), 3.f, key, 0, 0, 0);  // made late by the game?
    const bool late = e.valid() && exists(e);
    if (!late) {
        e = {};
        if (mayAsk && (loaded || now >= g_set.ask)) {
            g_set.ask = now + 30000; ++g_set.asked;
            Object o{};
            if (ffr::spawn_object(key, vec(v.cage.pos), &o) && o.valid()) e = o;
            else if (g_set.asked <= 6) logf("cage not there yet (asked %d time(s), model %s)", g_set.asked, loaded ? "loaded" : "not loaded");
        }
    }
    if (e.valid()) {
        N<void>(0xF7D1A79123E63D77ull, e, true, true);
        place(e, v.cage.pos);
        N<void>(0x0121BBE16337CEB2ull, e, vec({0, 0, v.cage.yaw}), 2, false);
        freeze(e, true);
        g_set.e = e; g_things.push_back({e, KObj, false, v.cage.pos});
        standInDown();
        logf("cage placed after %.1f s%s", static_cast<double>(ffr::now_ms() - g_set.since) / 1000.0, late ? " (was already there)" : "");
        return;
    }
    if (mayAsk && !g_set.standInTried && ffr::now_ms() - g_set.since > 6000) {
        g_set.standInTried = true;
        for (const char* m : kCageModels) if (putBoards(v, m, true, 2500, g_standIn)) return;
        logf("no stand-in cage either");
    }
}

// ---------------------------------------------------------------- invisible walls, post to post, while there is a fight
std::vector<Entity> g_walls;
void wallsDown() {
    if (!g_walls.empty()) logf("walls down");
    for (const Entity& e : g_walls) destroy(e, KObj);
    g_walls.clear();
}
void wallsUp(const Venue& v) {
    if (!g_walls.empty() || !S.walls) return;
    for (const char* m : kWallModels) if (putBoards(v, m, false, 2500, g_walls)) return;
    logf("no walls tonight");
}

void buildScene(int idx) {
    const Venue& v = g_venues[idx];
    g_scene = idx;
    logf("building the scene at %s", v.name.c_str());
    warmUp();
    g_set = {};
    auto people = [&](const std::vector<Person>& l, bool host, bool doc) {
        for (const Person& q : l) {
            Ped p{};
            for (int i = 0; i < (host || doc ? 5 : 1) && !p.valid(); ++i) { if (i) wait(300); p = standing(q.model, q.pos, q.heading, false); }  // no host, no fights
            if (!p.valid() && host && !g_crowdModels.empty()) p = standing(g_crowdModels[0], q.pos, q.heading, false);
            if (!p.valid()) continue;
            N<void>(0x3BD903475A3C78C9ull, p, true);
            scenario(p, doc ? "stand_cellphone" : host ? "stand_armscrossed" : "stand_smoke");
            if (host || doc) g_hosts.push_back({p, q.name, q.pos, doc});
        }
    };
    people(v.hosts, true, false); people(v.doctors, false, true); people(v.extras, false, false);
    for (const V3& l : v.lights) {
        object("prop_am_worklight_01a", l, headingTo(l, v.pos), true);
        const Entity e = g_things.empty() ? Entity{} : g_things.back().e;
        if (e.valid()) N<void>(0xE2F865451423ED79ull, e, true);
    }
    if (S.music > 0) {
        std::vector<V3> spots = v.speakers;
        if (spots.empty() && !v.hosts.empty()) { V3 q = v.hosts[0].pos; q.x += 1.1f; q.y += 0.6f; spots.push_back(q); }  // by the host
        for (const V3& l : spots) placeRadio(l, headingTo(l, v.pos));
    }
    for (const Placed& p : v.props) object(p.model, p.pos, p.hasYaw ? p.yaw * 0.0174533f : static_cast<float>(g_rng.below(628)) / 100.f, true);
    for (const Placed& c : v.cars) {
        Vehicle car{};
        if (!ffr::spawn_vehicle(modelKey(c.model), vec(c.pos), headingTo(c.pos, v.pos), &car) || !car.valid()) { logf("no car for %s", c.model.c_str()); continue; }
        g_things.push_back({car, KVeh, false, c.pos});
        N<void>(0xF7D1A79123E63D77ull, car, true, true);
        N<bool>(0xFE1F80AD8D9CCCDAull, car, true, 0, false);
        N<void>(0x3BD903475A3C78C9ull, car, true);
        N<void>(0x3465D18749B305EBull, car, true, true, false);
        N<void>(0xF8A2AA2669087595ull, car, 2);
        N<void>(0xE2F865451423ED79ull, car, true);
        if (S.music > 0) g_radios.push_back({car, "car"});
    }
    if (v.ownCage) for (const char* m : kCageModels) if (putBoards(v, m, true, 6000, g_standIn)) break;
    startMusic();
    // The crowd, in rings round the fight, never on top of anything already there.
    const int want = S.crowd > 0 ? S.crowd.load() : v.crowd > 0 ? v.crowd : 26;
    static const char* acts[] = {"stand_cheer", "stand_cheer", "stand_cheer", "stand_armscrossed", "stand_drink", "stand_cellphone", "stand_smoke"};
    int made = 0, failed = 0;
    for (float r = v.reach() + 1.3f; made < want && r < v.reach() + 6.f && !g_crowdModels.empty(); r += 1.15f) {
        const int slots = static_cast<int>(6.2832f * r / 1.05f);
        for (int i = 0; i < slots && made < want; ++i) {
            if (g_rng.chance(22)) continue;
            const float a = 6.2832f * (static_cast<float>(i) + 0.4f * static_cast<float>(g_rng.below(100)) / 100.f) / static_cast<float>(slots);
            V3 p{v.pos.x + r * std::cos(a), v.pos.y + r * std::sin(a), v.pos.z};
            bool busy = dist2d(where(me()), p) < 1.3f;
            for (const Thing& t : g_things) busy = busy || (dist2d(t.pos, p) < (t.kind == KVeh ? 3.2f : t.crowd ? 0.7f : 1.3f) && !(v.hasCage && &t == &g_things[0]));
            if (busy || !groundAt(p)) continue;
            const Ped c = standing(g_crowdModels[g_rng.below(static_cast<uint32_t>(g_crowdModels.size()))], p, headingTo(p, v.pos), true);
            if (!c.valid()) { if (++failed > 6) { logf("crowd stopped, too many failures"); return; } continue; }
            scenario(c, acts[g_rng.below(7)]);
            ++made;
            if (farAway(v, 190.f) || !S.enabled) return;
            wait();
        }
    }
    logf("scene ready: %zu things, crowd %d of %d", g_things.size(), made, want);
}
void cheer() {
    for (const Thing& t : g_things) if (t.crowd && g_rng.chance(35) && exists(t.e)) scenario(t.e, "stand_cheer");
}

// ---------------------------------------------------------------- money
void owe(int64_t amount) { g_career.owed += amount; g_career.earned += amount; }
void settle() {  // collects what the wallet took; what it can't take stays owed
    static uint64_t next = 0;
    static int64_t asked = 0;
    const int st = g_payState.load();
    if (st == 2) {
        const int64_t got = std::clamp<int64_t>(g_paid.load(), 0, asked);
        g_career.owed = std::max<int64_t>(0, g_career.owed - got);
        logf("$%lld of $%lld paid into the wallet", static_cast<long long>(got), static_cast<long long>(asked));
        if (got < asked) next = ffr::now_ms() + 20000;
        asked = 0; g_payState = 0; saveCareer();
    } else if (st == 3) { asked = 0; g_payState = 0; next = ffr::now_ms() + 20000; }
    else if (st == 0 && g_career.owed > 0 && ffr::now_ms() >= next) { asked = g_career.owed; g_payAsk = asked; g_payState = 1; }
}

// ---------------------------------------------------------------- a bout
// Keeps the ring fair every tick; throws Left when the evening is over.
void ringTick(const Venue& v) {
    const Ped p = me();
    if (!S.enabled || !exists(p) || dead(p) || farAway(v, 120.f)) {
        logf("leaving: %s", !S.enabled ? "switched off" : !exists(p) ? "no player" : dead(p) ? "player dead" : "too far away");
        throw Left{S.enabled && exists(p) && !dead(p)};
    }
    N<void>(0xBB7A09AC66EE0B5Dull, true);
    g_lightX = v.pos.x; g_lightY = v.pos.y; g_lightZ = v.pos.z + 5.f; g_lightOn = v.lights.empty();
    g_noWeapons = S.noWeapons && dist2d(where(p), v.pos) < v.reach() + 10.f;
    const uint64_t now = ffr::now_ms();
    g_everyAlive = now + 700;
    disarm(p);
    static uint64_t nextCount = 0; static uint32_t ticks = 0, frames = 0;
    ++ticks;
    if (now >= nextCount) {
        const uint32_t f = g_everyCount.load();
        if (nextCount && now - nextCount < 5000) logf("last 30 s: %u frames served, %u script ticks", f - frames, ticks);
        nextCount = now + 30000; frames = f; ticks = 0;
    }
    if (!g_observer && v.lights.empty()) N<void>(kLight, vec({v.pos.x, v.pos.y, v.pos.z + 5.f}), 255, 236, 205, 14.f, 6.f);
    settle();
    keepMusic();
    setPiece(v, false);
    g_keys.poll();
}
void ringWait(const Venue& v, uint32_t ms) {
    const uint64_t end = ffr::now_ms() + ms;
    do { ringTick(v); wait(); } while (ffr::now_ms() < end);
}
bool inRing(const Venue& v, const V3& p, float extra) { return dist2d(p, v.pos) <= v.reach() + extra && std::fabs(p.z - v.pos.z) < 4.f; }

// Full health is what the fighter came with. Raised, other mods that remember the first value (Brutal Overkill's fistfights)
// put him back at a fraction of it after every punch, and the game takes him for fatally injured.
int fullHealth(const Ped& p) { return std::clamp(maxHealth(p), 100, 1000); }

int64_t g_ride = 0;  // what the last bet paid, offered as the next stake
struct Result { bool won = false, ko = false, forfeit = false, dq = false; int fouls = 0; double seconds = 0; };

uint32_t g_foeWeapon = 0;  // what the opponent holds, 0 = nothing
void holdWeapon(const Ped& p) {
    alignas(16) uint64_t cur[2]{};
    if (N<bool>(0x465FE2ABC5781BB4ull, p, &cur[0], 0, false) && static_cast<uint32_t>(cur[0]) == g_foeWeapon) return;
    N<void>(0xAB6883F352096D4Dull, p, g_foeWeapon, true, 0, false, false, 0);
}
void foeHands(const Ped& p) { if (g_foeWeapon && p.a == g_foe.a) holdWeapon(p); else fists(p); }
// The scripts' own way to hand an item to somebody.
bool giveWeapon(const Ped& p, uint32_t item) {
    uint32_t size = 0;
    const uintptr_t base = ffr::spawner::ready_base(size);
    const uint32_t token = base ? ffr::spawner::task_token(base, size, ffr::spawner::kVehicleTask) : 0;
    if (!token) return false;
    const uint64_t cells[10] = {p.a, p.b, 0, 0, item, 1ull | (0xFFFFFFFFull << 32), 0xE4DF46D5ull << 32, 1, 0, token};
    uint64_t res[4]{};
    if (!ffr::native_invoke(0xF6B90B9A3B4F8493ull, cells, 10, res, 4)) return false;
    ffr::spawner::finish_task(base, res[0], nullptr);
    // What counts is whether it can be drawn.
    const uint32_t before = g_foeWeapon;
    g_foeWeapon = item;
    for (int i = 0; i < 10; ++i) {
        holdWeapon(p); wait(50);
        alignas(16) uint64_t cur[2]{};
        if (N<bool>(0x465FE2ABC5781BB4ull, p, &cur[0], 0, false) && static_cast<uint32_t>(cur[0]) == item) return true;
    }
    g_foeWeapon = before;
    return false;
}
void prepareFoe(const Ped& p) {
    N<void>(0xF7D1A79123E63D77ull, p, true, true);
    N<void>(0x37B27ED0E86B4B03ull, p, true);
    N<void>(0x9268240B607556B2ull, p, true);
    N<void>(0xF86A1FE660886B8Cull, p, 46, true);
    N<void>(0xF86A1FE660886B8Cull, p, 5, true);
    N<void>(0x837128368F5D2EECull, p, 0, false);
    N<void>(0x4DC1B684C39F98B8ull, p, 0);
    movement(p, 2);
    N<void>(0xE2E62E57B89518D3ull, p, 0, false);
    N<void>(0x3AF3ADE13DC2D490ull, p, false);  // SET_PED_DIES_WHEN_INJURED
    N<void>(0x2753BEA2BB08AA07ull, p, false);  // SET_PED_CAN_BE_INCAPACITATED: who goes down is decided by the bar
    setHealth(p, fullHealth(p));
    foeHands(p);
    if (!g_foeWeapon || p.a != g_foe.a) {
        N<void>(0x6B7AB5B6B0A7B729ull, p, kFists, 0u);
        N<void>(0x4EE5B0CDE747CC22ull, p, true);
    } else N<void>(0x4EE5B0CDE747CC22ull, p, false);
}
// The game knocks people out on its own, whatever their health says: then they lie there, neither dead nor in a ragdoll.
bool senseless(const Ped& p) { return N<bool>(0x2BFDD4D201674F42ull, p) || N<bool>(0xDD4463DDB0170BA1ull, p); }  // IS_PED_INCAPACITATED, _IS_PED_LYING_DOWN
bool lying(const Ped& p) { return N<bool>(0xA7E3A4AAB81B1688ull, p) || N<bool>(0x0D0FF113D58B1E2Aull, p) || senseless(p); }  // ragdoll, getting up, or out cold
void comeRound(const Ped& p) {
    N<void>(0x604D19A4CFF22B27ull, p);        // _REMOVE_KNOCKED_OUT_STATE
    N<void>(0x1E908484004ADF5Cull, p, 100);   // the rest of the time on the floor
}
// Back to life where they are. The health comes first: a knockout leaves 10, and the game only lifts it from somebody who has more.
void wake(const Ped& p) {
    if (dead(p) || N<bool>(0xA912A57F27C6BAF8ull, p)) { N<void>(0x74639FCA8E43717Cull, p); N<void>(0x773266317275327Cull, p); }
    setHealth(p, p.a == me().a ? std::max(1, maxHealth(p)) : fullHealth(p));
    comeRound(p);
}
// Ends what the body is doing without putting it on its feet: somebody lying limp then gets up by the game's own animation.
void letUp(const Ped& p) { N<void>(0xE9500D321E10C3EDull, p, false, false); }  // CLEAR_PED_TASKS
constexpr int kDownMs = 3000;  // game time on the floor before the game gets the player up
bool incapacitated(const Ped& p) { return N<bool>(0x2BFDD4D201674F42ull, p); }
bool ragdoll(const Ped& p) { return N<bool>(0xA7E3A4AAB81B1688ull, p); }
// Let go of once: health, the knockout lifted if there is one, nothing in the way of getting up, and the body's task ended.
void release(const Ped& p) {
    if (dead(p) || N<bool>(0xA912A57F27C6BAF8ull, p)) { N<void>(0x74639FCA8E43717Cull, p); N<void>(0x773266317275327Cull, p); }
    setHealth(p, p.a == me().a ? std::max(1, maxHealth(p)) : fullHealth(p));
    if (incapacitated(p)) N<void>(0x604D19A4CFF22B27ull, p);  // _REMOVE_KNOCKED_OUT_STATE
    N<void>(0x6D7347397E589D74ull, p);                        // _UNBLOCK_PED_GETUP
    letUp(p);
}
// The game's own way back to the feet, watched until it is done. It takes the game about two seconds from being let go, and
// letting go again in between starts it over: so once, then hands off, a second time only when nothing came of the first.
void standUp(const Venue& v, const Ped& p, float height, const char* who) {
    constexpr uint64_t kAgain = 3500, kQuick = 7500;
    const uint64_t start = ffr::now_ms();
    uint64_t steady = 0, tall = 0, tryAt = start, rose = 0;
    int tries = 1, lifted = 0;
    uint64_t liftAt = start + 500;
    float lowest = 9.f;
    if (p.a != me().a) N<void>(0x2753BEA2BB08AA07ull, p, false);  // not out cold again while getting up
    logf("%s gets up: health %d, incapacitated %d, lying %d, ragdoll %d, timer %d", who, health(p), incapacitated(p) ? 1 : 0, N<bool>(0xDD4463DDB0170BA1ull, p) ? 1 : 0, ragdoll(p) ? 1 : 0, N<bool>(0x65E43BCA5614451Full, p) ? 1 : 0);
    release(p);
    for (;;) {
        ringWait(v, 0);
        const uint64_t now = ffr::now_ms();
        const float off = where(p).z - height;
        const bool rising = N<bool>(0x0D0FF113D58B1E2Aull, p), down = lying(p) || off < -0.25f;
        if (rising && !rose) rose = now;
        lowest = std::min(lowest, off);
        if (down) steady = 0; else if (!steady) steady = now;
        if (steady && now - steady > 350 && now - start > 1200) break;
        // Upright, though the game still calls it out cold or limp (seen in play): that is standing.
        if (off > -0.15f && !rising && lowest < -0.4f) { if (!tall) tall = now; } else tall = 0;
        if (tall && now - tall > 600 && now - start > 1200) { release(p); clearTasks(p); break; }
        // Limp when let go of, he stays out cold and the game goes on taking health off him (seen in play: 7.5 s instead of 2).
        // Until that has been lifted, letting go again interrupts nothing.
        if (p.a != me().a && !rising && now >= liftAt && lifted < 8 && incapacitated(p)) {
            liftAt = now + 500; ++lifted;
            release(p);
            if (!incapacitated(p)) tryAt = now;
        }
        if (down && !rising && now - tryAt > kAgain) {
            tryAt = now; ++tries;
            logf("%s: let go again (incapacitated %d, lying %d, ragdoll %d, timer %d, health %d, %.2f m)", who, incapacitated(p) ? 1 : 0, N<bool>(0xDD4463DDB0170BA1ull, p) ? 1 : 0, ragdoll(p) ? 1 : 0,
                 N<bool>(0x65E43BCA5614451Full, p) ? 1 : 0, health(p), static_cast<double>(off));
            release(p);
        }
        if (now - start > kQuick && !rising) { wake(p); clearTasks(p); logf("%s: still down after %.1f s, set upright without the animation", who, static_cast<double>(now - start) / 1000.0); return; }
        if (now - start > kQuick + 3000) { wake(p); clearTasks(p); logf("%s: animation did not end, set upright without it", who); return; }
    }
    logf("%s: on the feet after %.1f s (began to rise after %.1f s, let go %d times, lifted %d times, lowest %.2f m)", who, static_cast<double>(ffr::now_ms() - start) / 1000.0, rose ? static_cast<double>(rose - start) / 1000.0 : -1.0, tries, lifted, static_cast<double>(lowest));
}
void foeUpright(const Ped& p, const Ped& target, bool hard = true) {
    if (dead(p) || N<bool>(0xA912A57F27C6BAF8ull, p)) {
        N<void>(0x74639FCA8E43717Cull, p);
        N<void>(0x773266317275327Cull, p);
        logf("opponent brought back up");
    }
    setHealth(p, fullHealth(p));
    if (hard) clearTasks(p);
    prepareFoe(p);
    movement(p, 3);
    attack(p, target);
}

// One request to the wallet and its answer. Once the wallet has started, the answer is waited for; before that it can be called off.
bool payNow(int64_t amount, uint32_t ms) {
    g_payAsk = amount; g_payState = 1;
    for (const uint64_t end = ffr::now_ms() + ms;;) {
        wait(20);
        const int st = g_payState;
        if (st == 2 || st == 3) { g_payState = 0; return st == 2; }
        int one = 1;
        if (ffr::now_ms() > end && g_payState.compare_exchange_strong(one, 0)) return false;
    }
}
// Takes money out of the wallet now. False: not enough on you, or the wallet doesn't answer.
bool takeMoney(const Venue& v, int64_t amount) {
    for (int i = 0; i < 200 && g_payState != 0; ++i) ringWait(v, 0);
    if (g_payState != 0) return false;
    const bool ok = payNow(-amount, 3000);
    logf("$%lld %s", static_cast<long long>(amount), ok ? "taken from the wallet" : "not taken");
    return ok;
}
void stakeBack(const char* why) {
    if (g_career.stake <= 0) return;
    logf("stake of $%lld given back: %s", static_cast<long long>(g_career.stake), why);
    g_career.owed += g_career.stake; g_career.stake = 0; saveCareer();
}

// ---------------------------------------------------------------- the referee
// Keeps to the side while they box, goes between them when somebody is down. Nobody can hurt him and he is never in
// the way: he has no collision with the fighters. Holding the player off is done by the count, not by his body.
struct Referee { Ped ped{}; V3 want; uint64_t next = 0; float lastDist = 0; } g_ref;
void refereeOut() { if (g_ref.ped.valid()) { destroy(g_ref.ped, KPed); g_ref = {}; } }
void refereeIn(const Venue& v) {
    if (!S.referee || g_ref.ped.valid()) return;
    V3 at{v.pos.x, v.pos.y + v.radius * 0.75f, v.pos.z};
    for (const char* m : {"cs_delights_bouncer", "g_m_m_penthouse_security_00", "g_m_m_penthouse_security_01"}) {
        Ped p{};
        if (!ffr::spawn_ped(modelKey(m), vec(at), headingTo(at, v.pos), &p) || !p.valid()) { logf("referee %s did not load", m); continue; }
        g_ref = {}; g_ref.ped = p; g_ref.want = at;
        N<void>(0xF7D1A79123E63D77ull, p, true, true);
        N<void>(0x9268240B607556B2ull, p, true);
        N<void>(0x837128368F5D2EECull, p, 0, false);
        N<void>(0x3BD903475A3C78C9ull, p, true);
        N<void>(0xA95AB1D54ED7C88Full, p, false);  // no ragdoll
        // As the game's own people who can't be harmed: no target, no damage, on your side.
        N<void>(0x46F179E0F2F92ADDull, p, false);        // SET_ENTITY_CAN_BE_DAMAGED
        N<void>(0x618BFCE29642D86Full, p, false, 0);     // _SET_ENTITY_TARGETTABLE
        N<void>(0x4B19141A09177B76ull, p, false);        // _SET_SHOULD_ENTITY_BE_TARGETTABLE
        N<void>(0x7D62226D37F58B53ull, p, N<uint32_t>(0x9D26A0FB82422FB7ull, me()));
        N<void>(0x7DDC3C721FC840F9ull, p, me(), true); N<void>(0x7DDC3C721FC840F9ull, me(), p, true);
        fists(p);
        logf("referee: %s", m);
        return;
    }
}
void refereeMeets(const Ped& foe) {
    if (g_ref.ped.valid()) { N<void>(0x7DDC3C721FC840F9ull, g_ref.ped, foe, true); N<void>(0x7DDC3C721FC840F9ull, foe, g_ref.ped, true); }
}
void refereeTo(const V3& to, const V3& look, float pace, uint32_t every) {
    if (!g_ref.ped.valid()) return;
    const uint64_t now = ffr::now_ms();
    if (now < g_ref.next) return;
    g_ref.next = now + every;
    if (!exists(g_ref.ped)) { g_ref = {}; return; }
    const float d = dist2d(where(g_ref.ped), to);
    if (d > (pace > 1.5f ? 0.6f : 1.1f)) N<void>(0x8705C177A43BB734ull, g_ref.ped, vec(to), pace, Entity{}, false, 0, -1.f);
    else N<void>(0xF53C7A8EE2256CF5ull, g_ref.ped, vec(look), 1200);
}
V3 inside(const Venue& v, V3 p, float part) {
    const float d = dist2d(p, v.pos), most = v.reach() * part;
    if (d > most && d > 0.01f) { p.x = v.pos.x + (p.x - v.pos.x) * most / d; p.y = v.pos.y + (p.y - v.pos.y) * most / d; }
    return p;
}
// Beside the two, on the side he already is.
void refereeWatch(const Venue& v, const V3& a, const V3& b) {
    if (!g_ref.ped.valid() || ffr::now_ms() < g_ref.next) return;
    const V3 mid{(a.x + b.x) / 2, (a.y + b.y) / 2, a.z};
    float dx = b.x - a.x, dy = b.y - a.y; const float l = std::max(0.1f, std::hypot(dx, dy)); dx /= l; dy /= l;
    const V3 one{mid.x - dy * 3.f, mid.y + dx * 3.f, a.z}, two{mid.x + dy * 3.f, mid.y - dx * 3.f, a.z}, r = where(g_ref.ped);
    refereeTo(inside(v, dist2d(r, one) < dist2d(r, two) ? one : two, 0.92f), mid, 1.f, 900);
}
// Between the one on the floor and the one standing.
void refereeBetween(const V3& down, const V3& up) {
    const float l = std::max(0.1f, dist2d(down, up)), r = std::min(1.f, l * 0.6f);
    refereeTo({down.x + (up.x - down.x) / l * r, down.y + (up.y - down.y) / l * r, down.z}, up, 2.f, 450);
}

// The game's own order to hit somebody now. It takes one block of settings (0x44 bytes, laid out as the game reads it): who at 0,
// whom at 0x10, flags; no move named = the game picks one. Two orders do it; which one makes them swing is found out in play.
struct Way { const char* name; int sent = 0, worked = 0; };
Way g_ways[2] = {{"TASK_MELEE"}, {"TASK_PUT_PED_DIRECTLY_INTO_MELEE"}};
int pickWay() {
    Way &a = g_ways[0], &b = g_ways[1];
    if (b.sent < 4) return 1;  // seen in play: 4 of 4 against 1 of 4
    if (a.sent < 2) return 0;
    if (g_rng.chance(10)) return static_cast<int>(g_rng.below(2));
    return a.worked * b.sent >= b.worked * a.sent ? 0 : 1;
}
void strike(const Ped& who, const Ped& whom, int way) {
    alignas(16) uint64_t block[12]{};
    std::memcpy(&block[0], &who, 16); std::memcpy(&block[2], &whom, 16);
    const float one = 1.f;
    std::memcpy(reinterpret_cast<uint8_t*>(&block[0]) + 0x34, &one, 4);
    ++g_ways[way].sent;
    if (way == 0) N<int>(0x4C72E4F5B7D3662Full, &block[0]); else N<void>(0x789001C6E3932EB5ull, &block[0]);
}
bool punching(const Ped& p) { return N<bool>(0x0667F0282335E6E2ull, p, 1, 0); }  // in the middle of a strike

Result fight(const Venue& v, const Bout& b, Ped foe, Body* carry = nullptr) {
    Result res;
    const Ped p = me();
    const std::string nick = shortName(b.who.name);
    const int rank = rankOf(g_career.wins);
    const int step5 = b.round ? std::min(4, b.round - 1) : rank;
    const Hardness hard = hardness(step5, S.scaling, S.aggression);
    const Level level = levelOf(b.dial ? b.dial : S.difficulty.load());
    const uint64_t every = attackEvery(level, step5, S.scaling, S.aggression);
    Body him; him.iron = level.iron; him.total = him.hp = std::max(60, (b.hp ? b.hp : 300 * hard.toughPct / 100) * S.tough / 100 * level.toughPct / 100 * (b.title ? 125 : b.main ? 112 : 100) / 100);
    if (b.hp) him.lives = 1;
    const int pMax = std::max(1, maxHealth(p));
    // The player's own bar, as long as the game's; the game's is filled up after every hit, so nobody dies in here.
    const int foeFull = fullHealth(foe);
    Body you; you.total = std::max(40, pMax);
    you.hp = you.total * (100 - 12 * g_career.injury) / 100;
    if (carry && carry->hp > 0 && carry->total == you.total) you = *carry;
    struct Carry { Body* to; Body& from; ~Carry() { if (to) *to = from; } } carryBack{carry, you};
    const float hurt = hard.hurt * level.hurt * b.punch * static_cast<float>(S.damage) / 100.f;
    setHealth(p, pMax);
    if (dead(foe) || N<bool>(0xA912A57F27C6BAF8ull, foe)) { logf("opponent was already down before the bell"); foeUpright(foe, p); ringWait(v, 200); }
    struct Unbooked { Unbooked() { profileOff(); } ~Unbooked() { profileBack(); } } unbooked;
    setHealth(foe, foeFull);
    int pLast = health(p), fLast = health(foe);
    logf("bout: %s style %d, %d hp (game %d); you %d hp (game max %d), hurt x%.2f", b.who.name.c_str(), b.who.style, him.total, foeFull, you.total, pMax, hurt);
    N<void>(0xC94D0257389DD3F2ull, foe, 2);
    attack(foe, p);
    Ai ai; ai.start(b.who.style, ffr::now_ms()); ai.wind = hard.wind * level.wind; ai.guardPlus = hard.guardPlus + level.guardPlus;
    refereeMeets(foe);
    logf("difficulty %d: a punch every %llu ms, wind x%.2f, toughness %d %%%s", b.dial ? b.dial : S.difficulty.load(), static_cast<unsigned long long>(every), static_cast<double>(ai.wind), hard.toughPct * level.toughPct / 100, level.iron ? ", unbeatable" : "");
    const uint64_t t0 = ffr::now_ms();
    uint64_t last = t0, lastHit = t0, nextFists = 0, outSince = 0, nextAttack = t0 + 1500, stopEnd = 0, nextStrike = t0 + 3500, strikeAt = 0, farSince = 0, lastBooked = 0, nextFlee = 0, guardSince = 0, flatSince = 0, lastAlive = t0, wakeNext = 0, hurtAt = 0, foeOutside = 0;
    int kept = 0;
    V3 alivePos = where(foe);
    // The game's own knockout: seldom. Two in five opponents can have one, once, and not right after the bell.
    bool coldLeft = g_rng.chance(40) && !level.iron;
    uint64_t nextCold = 0;
    float upZ = where(foe).z;
    uint64_t outSeen = 0, reviveNext = 0;
    bool lowSaid = false;
    int hitLogs = 0, swings = 0, landed = 0, orders = 0, strikeWay = 0, fled = 0, misses = 0;
    uint64_t nextGassed = 0, nextStat = t0 + 15000;
    bool swinging = false;
    // Hands up only as long as the difficulty lets him: then he hits back out of it.
    const uint64_t guardMs = static_cast<uint64_t>(std::max(0, 1600 - 14 * (b.dial ? b.dial : S.difficulty.load())));
    struct Unlock { ~Unlock() { g_noPunch = false; } } unlock;
    hud([&](Hud& h) { h.fight = true; h.foe = b.who.name; h.foeRec = b.record; h.foeSub = b.title ? "TITLE FIGHT" : b.main ? "MAIN EVENT" : b.who.rival ? "GRUDGE MATCH" : b.round ? (b.dial ? "HARDCORE ROUND " : "ROUND ") + std::to_string(b.round) + "   " + std::to_string(b.inRound + 1) + " OF 3" : ""; h.you = rankName(rank); h.under = false; h.foeDowns = 0; h.youDowns = you.downs; h.heavyAt = 0; });

    auto knockdown = [&](bool foeDown, bool last2) {
        const Ped d = foeDown ? foe : p;
        const V3 at = where(d);
        if (!foeDown) guardMe(true);  // nobody finishes you off while you're counted
        sound(g_roar, 1, 1.f); cheer();
        N<void>(0xF5B6A5D706FBD80Full, d, last2 ? 9000 : foeDown ? 0 : kDownMs, false);  // 0: stays down until let go of
        if (!foeDown) clearTasks(foe);
        if (S.koCam) {
            // The last one gets three shots, any other one; the camera drifts round, inside the ring.
            const V3 o = where(foeDown ? p : foe);
            const float base = headingTo(o, at), side = g_rng.chance(50) ? 1.f : -1.f;
            struct Shot { float turn, away, up, fov, ms, pace; };
            static const Shot one[] = {{1.2f, 2.6f, 0.5f, 48, 1300, .35f}, {0.5f, 2.2f, 1.7f, 52, 1300, .28f}, {2.3f, 3.0f, 0.35f, 42, 1300, .35f}};
            static const Shot last3[] = {{0.9f, 2.0f, 0.35f, 44, 1300, .16f}, {2.6f, 3.2f, 1.1f, 50, 1200, .28f}, {4.2f, 2.4f, 2.7f, 58, 1500, .4f}};
            const int n = last2 ? 3 : 1, pick = static_cast<int>(g_rng.below(3));
            for (int i = 0; i < n; ++i) {
                const Shot s = last2 ? last3[i] : one[pick];
                const uint64_t from = ffr::now_ms();
                slow(s.pace);
                for (bool first = true;; first = false) {
                    const float part = static_cast<float>(ffr::now_ms() - from) / s.ms;
                    if (part >= 1.f) break;
                    const V3 body = where(d);
                    const float a = base + side * (s.turn + part * 0.5f);
                    V3 c = inside(v, {body.x - std::sin(a) * s.away, body.y + std::cos(a) * s.away, body.z}, 0.95f);
                    c.z = body.z + s.up;
                    const V3 look{body.x, body.y, body.z + 0.15f};
                    if (first) camOn(c, look, s.fov);
                    else if (g_cam) { N<void>(0x611B6219061182BEull, g_cam, vec(c), true); N<void>(0xE3C5BF3D6B74C6CBull, g_cam, vec(look)); }
                    ringWait(v, 0);
                }
            }
            slow(1.f); camOff();
        }
    };
    // Went down on the wrong side of the fence: gets up on the right one.
    auto carryIn = [&] {
        if (insideFence(v, where(foe))) return;
        V3 in = backInside(v, where(p)); in.z = insideFence(v, where(p)) ? where(p).z : upZ;
        placePed(foe, in); foeOutside = 0;
        logf("opponent went down outside the fence: brought in");
    };
    // The count. With a referee it starts when the player is out of the way; hitting somebody who is down costs.
    auto count = [&](const std::string& who, bool foeDown) {
        const uint64_t start = ffr::now_ms();
        uint64_t nextNumber = 0, lastFoul = 0, holdEnd = 0;
        bool hitting = punching(p), told = false;
        int was = health(foe);
        N<void>(0xB23102F044E65382ull, foe);  // forget who hit him last
        struct Free { ~Free() { g_noPunch = false; } } freeHands;
        for (int n = 0; n < 4;) {
            ringWait(v, 0);
            const uint64_t now = ffr::now_ms();
            const V3 dn = where(foeDown ? foe : p), up = where(foeDown ? p : foe);
            const float away = dist2d(dn, up);
            if (foeDown && !g_ref.ped.valid() && health(foe) < foeFull) setHealth(foe, foeFull);  // a knockout takes it down to 10
            if (g_ref.ped.valid()) {
                refereeBetween(dn, up);
                if (foeDown) {
                    // A punch at somebody who is down: seen in his health, or in the punch itself.
                    const bool h = punching(p);
                    const int hp = health(foe);
                    const bool hurtHim = hp < was && now - start > 500 && N<bool>(0xEEBC537984918413ull, foe, p, true, true);
                    if (hp < foeFull) setHealth(foe, foeFull);
                    was = health(foe);
                    if (g_noPunch && now >= holdEnd) g_noPunch = false;
                    if ((hurtHim || (h && !hitting && now - start > 700)) && away < 2.4f && now - lastFoul > 1200) {
                        lastFoul = now; ++res.fouls;
                        // He holds you off: your hands are tied for a moment and he goes in between at once.
                        holdEnd = now + 2500; g_noPunch = true; g_ref.next = 0; clearTasks(p);
                        N<void>(0xF53C7A8EE2256CF5ull, g_ref.ped, vec(up), 1500);
                        nextNumber = std::max(nextNumber, now + 1200);
                        big(res.fouls >= 3 ? "DISQUALIFIED" : "BACK OFF!", res.fouls == 1 ? "WARNING" : "PURSE CUT", 1600, 1.f, .3f, .25f);
                        sound(g_bell, 2, 0.5f);
                        logf("foul %d: hit while the opponent was down", res.fouls);
                        if (res.fouls >= 3) { res.dq = true; return; }
                        say(res.fouls == 1 ? "Hands to yourself while they're on the floor!" : "Again? A quarter of your money is gone!", 3000, "REF");
                        toast("warning.png", res.fouls == 1 ? "Warning" : "Purse cut by a quarter", res.fouls == 1 ? "Don't hit a downed fighter" : "Once more and you're out", 4000);
                    }
                    hitting = h;
                    if (n == 0 && away < 2.f && now - start < 4000) { if (!told) { told = true; info("Step back so the count can start"); big("STEP BACK", "", 1500, 1.f, .72f, .20f); } continue; }
                    if (told) { told = false; info(""); }
                }
            }
            if (n > 0 && now - start > 900 && !lying(foeDown ? foe : p)) break;  // already up again
            if (now < nextNumber) continue;
            nextNumber = now + 750; ++n;
            big(std::to_string(n), who + " IS DOWN", 800);
            if (n > 1 && N<bool>(0x0D0FF113D58B1E2Aull, foeDown ? foe : p)) { ringWait(v, 500); break; }  // beats the count
        }
        info("");
        ringWait(v, 300);
    };

    for (;;) {
        ringTick(v);
        const uint64_t now = ffr::now_ms();
        const float dt = static_cast<float>(now - last) / 1000.f; last = now;
        if (stopEnd && now >= stopEnd) { slow(1.f); stopEnd = 0; }
        if (!exists(foe)) { logf("opponent vanished"); res.won = true; res.seconds = static_cast<double>(now - t0) / 1000.; break; }
        const bool armed = now < g_arms.until;
        if (now >= nextFists) {
            nextFists = now + 700;
            fists(p); foeHands(foe); copsOff();
        }
        if (armed) { fLast = std::max(1, health(foe)); if (!dead(foe)) { setHealth(foe, foeFull); fLast = foeFull; } }  // what a weapon does doesn't count
        // The game's health is only the sensor: read the drop, book it here, fill it up again.
        const int fh = health(foe), ph = health(p);
        const bool foeOut = dead(foe) || N<bool>(0xA912A57F27C6BAF8ull, foe);
        const int raw = std::max(0, fLast - fh);
        // Another mod may give part of a punch back before this looks: what is left still tells a jab from a big one.
        // Counted once: the game can go on calling him dead for a second or more, and none of that is a punch.
        const bool outBefore = foeOut && outSeen && now - outSeen < 600;
        if (foeOut) outSeen = now;
        const Weighed punch = outBefore ? Weighed{} : foeOut ? Weighed{std::max(raw, him.total * 8 / 100), Punch::Solid} : weigh(raw, S.heavy);
        // One punch is one hit: the game takes it off in several steps, a tenth of a second apart.
        const bool same = punch.dmg > 0 && now - lastBooked < 260;
        const bool flat = flatSince && now - flatSince > 300;  // on the floor with health left: not a target
        const int took = same || flat || (armed && !foeOut) ? 0 : punch.dmg;
        if (took > 0) lastBooked = now;
        if ((same || flat) && !foeOut) setHealth(foe, foeFull);
        const int got = std::max(0, pLast - ph);
        if (took > 0 && !foeOut) setHealth(foe, foeFull);
        if (got > 0) setHealth(p, pMax);
        pLast = std::max(health(p), 1);
        if ((took || got) && hitLogs < 60) { ++hitLogs; logf("hit: you->him %d%s%s, him->you %d (his health %d of %d%s%s)", took, punch.kind == Punch::Heavy ? " HEAVY" : punch.kind == Punch::Solid ? " solid" : "", foeOut ? " floored" : "", got, fh, foeFull, dead(foe) ? ", dead" : "", N<bool>(0xA912A57F27C6BAF8ull, foe) ? ", fatally injured" : ""); }

        const float smax = N<float>(0x49EC11AA34BD501Dull, p);
        const float gas = smax > 0.1f ? std::clamp(N<float>(0x76C5574A88A5E358ull, p) / smax, 0.f, 1.f) : 1.f;
        const int hpBefore = him.hp;
        const Hit h1 = him.take(took, gas, punch.kind == Punch::Heavy);
        Hit h2 = Hit::None;
        if (got > 0) {
            you.hp -= std::max(1, static_cast<int>(std::lround(std::min(static_cast<float>(got) * hurt, static_cast<float>(you.total) * 0.3f))));
            h2 = Hit::Hurt;
            if (you.hp <= 0) { you.hp = 0; ++you.downs; h2 = you.downs >= 2 ? Hit::Out : Hit::Down; }
        }
        if (got > 0) ++landed;
        if (took || got) lastHit = now;
        hud([&](Hud& h) { h.foeHp = him.frac(); h.youHp = you.frac(); h.foeGas = ai.gas; h.youGas = gas; h.foeDowns = him.downs; h.youDowns = you.downs; });

        if (punch.kind == Punch::Solid && h1 != Hit::None) sound(g_thud, 0, 0.35f);
        if (punch.kind == Punch::Heavy && h1 != Hit::None) {
            sound(g_thud, 0, 1.f);
            hud([&](Hud& h) { h.heavyAt = now; });
            if (g_rng.chance(50)) sound(g_roar, 1, 0.55f);
            if (S.hitStop && !stopEnd) { slow(0.12f); stopEnd = now + 110; }
            if (g_rng.chance(40)) {
                static const char* l[] = {"Well, that shut the bar up!", "I felt that one over here, sugar!", "Somebody write that one down!"};
                say(l[g_rng.below(3)], 2500);
            }
        }
        if (got * 6 > you.total && g_rng.chance(40)) say("You're eating too many, sugar! Get those arms in!", 2500);
        if (!lowSaid && you.hp > 0 && you.frac() < 0.3f) { lowSaid = true; toast("warning.png", "Low health!", "One more like that and it's over", 3500); }

        if (h1 == Hit::Down || h1 == Hit::Out || h2 == Hit::Down || h2 == Hit::Out) {
            if (stopEnd) { slow(1.f); stopEnd = 0; }
            const bool foeDown = h1 == Hit::Down || h1 == Hit::Out;
            const bool over = foeDown ? h1 == Hit::Out : h2 == Hit::Out;
            logf("%s down (%s), hp before %d", foeDown ? "opponent" : "player", over ? "out" : "gets up", hpBefore);
            if (foeOut) { N<void>(0x74639FCA8E43717Cull, foe); N<void>(0x773266317275327Cull, foe); setHealth(foe, foeFull); }
            const float height = where(foeDown ? foe : p).z;
            knockdown(foeDown, over);
            if (over) {
                res.won = foeDown; res.ko = true;
                res.seconds = static_cast<double>(ffr::now_ms() - t0) / 1000.;
                break;
            }
            count(foeDown ? nick : "YOU", foeDown);
            if (foeDown && !res.dq) carryIn();
            if (res.dq) { res.seconds = static_cast<double>(ffr::now_ms() - t0) / 1000.; break; }
            if (foeDown) { him.getUp(35); say(nick + " is getting up!", 2500); standUp(v, foe, height, "opponent"); }
            else { you.getUp(40); lowSaid = false; say("On your feet!", 2500); standUp(v, p, height, "player"); }
            setHealth(p, pMax);
            foeUpright(foe, p, false);
            ringWait(v, 400);
            nextAttack = 0; nextStrike = ffr::now_ms() + every / 2; strikeAt = farSince = flatSince = 0; lastAlive = ffr::now_ms();
            guardMe(false);
            pLast = health(p); fLast = health(foe); last = lastHit = ffr::now_ms();
            continue;
        }
        if (foeOut) {  // brought back once, then given time: again and again in every frame made him twitch
            if (now < reviveNext) { fLast = std::max(1, health(foe)); wait(); continue; }
            reviveNext = now + 450;
            const float z = where(foe).z;
            foeUpright(foe, p); wait();
            logf("opponent: height %.2f before, %.2f after, health %d", static_cast<double>(z - upZ), static_cast<double>(where(foe).z - upZ), health(foe));
        }
        fLast = std::max(1, health(foe));

        const bool cold = senseless(foe), down = cold || N<bool>(0xA7E3A4AAB81B1688ull, foe) || N<bool>(0x0D0FF113D58B1E2Aull, foe);
        if (!down) upZ = where(foe).z;
        if (now >= nextCold) { nextCold = now + 1000; N<void>(0x2753BEA2BB08AA07ull, foe, coldLeft && now - t0 > 12000); }
        if (cold && !flatSince) {
            if (coldLeft && now - t0 > 12000) {
                coldLeft = false;
                logf("knocked out cold with %d of %d left: counted, then gets up", him.hp, him.total);
                if (stopEnd) { slow(1.f); stopEnd = 0; }
                N<void>(0x2753BEA2BB08AA07ull, foe, false);
                wake(foe); knockdown(true, false); count(nick, true);
                if (!res.dq) carryIn();
                if (res.dq) { res.seconds = static_cast<double>(ffr::now_ms() - t0) / 1000.; break; }
                say(nick + " is getting up!", 2500); standUp(v, foe, upZ, "opponent"); foeUpright(foe, p, false);
                ringWait(v, 700);
                nextStrike = ffr::now_ms() + 1200; strikeAt = farSince = 0;
            } else {  // stays on the feet: caught before the body has gone down
                if (++kept <= 6) logf("knockout by the game turned down (%d of %d left)", him.hp, him.total);
                wake(foe); foeUpright(foe, p);
                nextStrike = std::max(nextStrike, now + 700); strikeAt = 0;
                wait();
            }
            pLast = health(p); fLast = std::max(1, health(foe)); last = lastHit = lastAlive = ffr::now_ms();
            if (senseless(foe)) { flatSince = ffr::now_ms(); wakeNext = flatSince + 1000; }  // didn't work: the watch below takes over
            continue;
        }
        const AiOut o = ai.tick(now, dt, N<bool>(0xE152AEA6B1DF64D3ull, foe), down, took, got, him, g_rng);
        if (o.movement >= 0) movement(foe, o.movement);
        if (o.guard >= 0) N<void>(0x7E61DEB7D20A1709ull, foe, o.guard ? 0xb2cf90aeu : 0x5e5103ddu);
        if (o.desperate) { N<void>(0xC94D0257389DD3F2ull, foe, 2); say(nick + " is throwing everything left!"); }
        if (o.gassed && now >= nextGassed) {
            static const char* l[] = {"'s legs are going!", " wants a chair and a drink!", " is wheezing like my old truck!"};
            nextGassed = now + 25000; say(nick + l[g_rng.below(3)], 2500);
        }
        if (!ai.guarding) guardSince = now;
        // On the floor while the bar still has something in it: the game's own knockout. Nobody stays there - helped up, at the
        // latest stood up. Somebody who neither moves nor swings nor boxes for long counts as lying, whatever the game says.
        {
            const V3 at = where(foe);
            const bool busy = punching(foe) || got > 0 || ai.state != 0 || N<bool>(0xE152AEA6B1DF64D3ull, foe);
            if (busy || dist2d(at, alivePos) > 0.35f) { lastAlive = now; alivePos = at; }
            const bool still = !foeOutside && (down || now - lastAlive > 5000);  // outside is dealt with below
            if (!still) { flatSince = 0; }
            else if (!flatSince) { flatSince = now; wakeNext = now + (!down ? 0 : incapacitated(foe) ? 800 : 2500); }  // only knocked over: he gets up by himself
            else if (now >= wakeNext) {
                wakeNext = now + 1700;
                logf("opponent on the floor with %d of %d left (out cold %d, incapacitated %d, lying %d, knocked out %d, ragdoll %d): %s", him.hp, him.total, cold ? 1 : 0, N<bool>(0x2BFDD4D201674F42ull, foe) ? 1 : 0,
                     N<bool>(0xDD4463DDB0170BA1ull, foe) ? 1 : 0, N<bool>(0x153112DE9E89808Cull, foe) ? 1 : 0, N<bool>(0xA7E3A4AAB81B1688ull, foe) ? 1 : 0, down ? "gets up" : "sent in again");
                if (!down) { wake(foe); clearTasks(foe); attack(foe, p); }  // stands about
                else {
                    standUp(v, foe, upZ, "opponent"); foeUpright(foe, p, false); ringWait(v, 700);
                    pLast = health(p); fLast = std::max(1, health(foe));
                    last = lastAlive = ffr::now_ms(); flatSince = 0; strikeAt = 0; nextStrike = last + 1200;
                    continue;
                }
                strikeAt = 0; nextStrike = now + 900;
            }
        }
        // He is sent into a punch at the pace the difficulty sets. What came of it decides which order is used.
        const bool swing = punching(foe), inCombat = N<bool>(0x9959D871B7A60E03ull, foe, p);
        const float gap = dist2d(where(foe), where(p));
        if (swing && !swinging) { ++swings; if (!strikeAt) nextStrike = std::max(nextStrike, now + every); }
        swinging = swing;
        if (strikeAt && (swing || got > 0 || now - strikeAt > 800)) {
            const bool worked = swing || got > 0;
            if (worked) ++g_ways[strikeWay].worked;
            if (orders <= 20) logf("order %d (%s): %s after %llu ms, %.1f m", orders, g_ways[strikeWay].name, got > 0 ? "landed" : swing ? "swings" : "nothing", static_cast<unsigned long long>(now - strikeAt), static_cast<double>(gap));
            strikeAt = 0;
            // An order takes him out of his own boxing. Seen in play: 14 orders, 19 punches; 51 orders, one. So after one that came
            // to nothing he is left to box, longer each time.
            misses = worked ? 0 : std::min(misses + 1, 4);
            nextStrike = worked ? now + every * (75 + g_rng.below(51)) / 100 : now + 2000 + 2000 * static_cast<uint64_t>(misses);
            if (worked) nextAttack = now + 900; else { nextAttack = now + 2500; movement(foe, 3); attack(foe, p); }
        }
        if (now >= nextFlee && N<bool>(0xC7E07B7D44331FF4ull, foe)) {  // nobody runs out of here
            nextFlee = now + 1000;
            if (++fled <= 5) logf("opponent wanted to run: turned round");
            clearTasks(foe); N<void>(0x837128368F5D2EECull, foe, 0, false); attack(foe, p); nextAttack = now + 1500;
        }
        if (now >= nextStat) {
            nextStat = now + 15000;
            logf("opponent: %d swings, %d landed, %d orders (%s %d/%d, %s %d/%d), gas %.2f, state %d, in melee %d, in combat %d, %.1f m", swings, landed, orders, g_ways[0].name, g_ways[0].worked, g_ways[0].sent,
                 g_ways[1].name, g_ways[1].worked, g_ways[1].sent, static_cast<double>(ai.gas), ai.state, N<bool>(0xE152AEA6B1DF64D3ull, foe) ? 1 : 0, inCombat ? 1 : 0, static_cast<double>(gap));
        }
        if (!down && !swing && !strikeAt) {
            if (gap > 2.6f) {
                if (!farSince) farSince = now;
                if (now - farSince > 5000) { farSince = now; clearTasks(foe); movement(foe, 3); attack(foe, p); nextAttack = now + 1500; }  // stands about
            } else farSince = 0;
            if (took > 0) hurtAt = now;
            // An order given while he takes one himself, or from too far away, comes to nothing (seen in play).
            const float reach = now > nextStrike + 1500 ? 1.9f : 1.5f;
            if (gap <= reach && now - hurtAt > 450 && ai.state == 0 && now >= nextStrike && !armed && (!ai.guarding || now - guardSince > guardMs)) {
                if (ai.guarding) ai.guardEnd = now;
                N<void>(0x7E61DEB7D20A1709ull, foe, 0x5e5103ddu);  // guard down
                strikeWay = pickWay(); strikeAt = now; ++orders;
                strike(foe, p, strikeWay);
            } else if (o.retask || now >= nextAttack) {
                nextAttack = now + 2500;
                if (o.retask || !inCombat) { movement(foe, ai.state ? 1 : 3); attack(foe, p); }
            }
        }
        if (now - lastHit > 20000) { lastHit = now; say("I sold tickets to a fight, not a slow dance!"); }

        const V3 fp = where(foe), pp = where(p);
        refereeWatch(v, fp, pp);
        // Over or through the fence: five seconds to come back alone, then he stands inside again. Far off: at once.
        if (insideFence(v, fp)) foeOutside = 0;
        else {
            if (!foeOutside) { foeOutside = now; logf("opponent outside the fence (%.1f m from the middle)", static_cast<double>(dist2d(fp, v.pos))); }
            if (now - foeOutside >= 5000 || !inRing(v, fp, 1.2f)) {
                V3 in = backInside(v, pp); in.z = insideFence(v, pp) ? pp.z : upZ;
                if (down) { wake(foe); clearTasks(foe); }
                placePed(foe, in); face(foe, headingTo(in, pp)); foeUpright(foe, p);
                logf("opponent was outside for %.1f s, moved in", static_cast<double>(now - foeOutside) / 1000.0);
                foeOutside = flatSince = farSince = 0; strikeAt = 0; nextStrike = now + 1200; lastAlive = now;
                pLast = health(p); fLast = std::max(1, health(foe));
            }
        }
        if (!inRing(v, pp, 1.5f)) {
            if (!outSince) outSince = now;
            const int left = 5 - static_cast<int>((now - outSince) / 1000);
            if (left <= 0) { res.forfeit = true; res.seconds = static_cast<double>(now - t0) / 1000.; break; }
            big("BACK INSIDE", std::to_string(left) + " seconds, then the fight is lost", 300, 1.f, .35f, .3f);
        } else outSince = 0;
        wait();
    }
    if (g_slow) slow(1.f);
    camOff();
    guardMe(false);
    hud([](Hud& h) { h.fight = false; });
    if (exists(p)) setHealth(p, std::clamp(static_cast<int>(static_cast<float>(pMax) * (0.6f + 0.4f * you.frac())), 1, pMax));
    return res;
}

// The opponent comes in through a door and walks to the player. Whoever isn't in the ring in time is put there.
Ped enterFoe(const Venue& v, const Bout& b) {
    const Ped p = me();
    N<void>(0x15882A4EC477D569ull, vec(v.pos), 7.f, 0);
    const V3 pp = where(p);
    float ang = std::atan2(v.pos.y - pp.y, v.pos.x - pp.x);
    if (dist2d(pp, v.pos) < 0.3f) ang = 0.f;
    const V3 spot{v.pos.x + std::cos(ang) * v.radius * 0.6f, v.pos.y + std::sin(ang) * v.radius * 0.6f, pp.z};
    V3 from = spot, door = spot;
    int doorNo = -1;
    static std::set<std::pair<int, int>> stuck;  // doors somebody ran against
    const auto& poly = v.fence.empty() ? v.ring : v.fence;
    bool walk = S.walkIn && poly.size() >= 3;
    if (walk) {
        // the door farthest from the player
        std::vector<int> doors = v.doors;
        if (doors.empty()) doors.push_back(static_cast<int>(poly.size()) - 1);
        float best = -1;
        for (int i : doors) {
            const V3 &a = poly[static_cast<size_t>(i)], &c = poly[(static_cast<size_t>(i) + 1) % poly.size()];
            const V3 m{(a.x + c.x) / 2, (a.y + c.y) / 2, pp.z};
            const float d = std::max(0.5f, dist2d(m, v.pos));
            const float rank = dist2d(m, pp) + (stuck.count({g_scene, i}) ? 0.f : 100.f);
            if (rank <= best) continue;
            best = rank; door = m; doorNo = i;
            from = {m.x + (m.x - v.pos.x) / d * 2.6f, m.y + (m.y - v.pos.y) / d * 2.6f, pp.z};
        }
        if (!groundAt(from)) { walk = false; from = spot; }
    }
    Ped foe{};
    const std::vector<std::string>& pool = b.female && !g_women.empty() ? g_women : g_men;
    for (int i = 0; i < 4 && !foe.valid(); ++i) {
        const std::string m = i == 0 ? b.who.model : pool[g_rng.below(static_cast<uint32_t>(pool.size()))];
        if (!ffr::spawn_ped(modelKey(m), vec(from), headingTo(from, v.pos), &foe)) { logf("opponent %s did not load", m.c_str()); foe = {}; }
        else logf("opponent model %s", m.c_str());
    }
    if (!foe.valid()) return {};
    g_foe = foe; g_foeWeapon = 0;
    prepareFoe(foe);
    if (b.weapon) {
        const bool ok = giveWeapon(foe, b.weapon);
        logf("weapon 0x%08X %s", b.weapon, ok ? "handed over" : "refused: fists");
        if (ok) { g_foeWeapon = b.weapon; prepareFoe(foe); }
    }
    refereeMeets(foe);
    fists(p); copsOff();
    if (walk) {
        cheer(); sound(g_roar, 1, 0.5f); duck(1.f);
        const uint64_t start = ffr::now_ms();
        // Straight through the middle of the doorway, then on to the player. Whoever gets nowhere is helped over the sill.
        uint64_t next = 0, moved = start;
        bool in = false, through = false;
        V3 last = where(foe);
        while (ffr::now_ms() - start < (b.round ? 7000u : 10000u)) {
            const uint64_t now = ffr::now_ms();
            const V3 f = where(foe);
            const float dl = std::max(0.5f, dist2d(door, v.pos));
            const V3 sill{door.x + (v.pos.x - door.x) / dl * 1.3f, door.y + (v.pos.y - door.y) / dl * 1.3f, f.z};
            if (!through && dist2d(f, v.pos) < dist2d(sill, v.pos) + 0.4f) { through = true; next = 0; }
            if (dist2d(f, last) > 0.25f) { last = f; moved = now; }
            if (now >= next) {
                next = now + (through ? 2500 : 1500);
                if (through) N<void>(0x14F2E77D95F8EDBAull, foe, p, -1, 1.8f, b.round ? 2.f : 1.f);
                else N<void>(0x8705C177A43BB734ull, foe, vec({v.pos.x, v.pos.y, f.z}), b.round ? 2.f : 1.f, Entity{}, false, 0, -1.f);
            }
            if (!through && now - moved > 1300) {
                logf("walk-in: held up at door %d, %.1f m from it: put through", doorNo, static_cast<double>(dist2d(f, door)));
                stuck.insert({g_scene, doorNo});
                placePed(foe, {sill.x, sill.y, pp.z}); face(foe, headingTo(sill, pp)); moved = now; through = true; next = 0;
            }
            ringWait(v, 0);
            refereeWatch(v, v.pos, where(p));
            if (dist2d(f, v.pos) < v.radius * 0.6f || (through && dist2d(f, where(p)) < 2.6f)) { in = true; break; }
        }
        duck(0.85f);
        logf("walk-in: %s after %.1f s", in ? "in the ring" : "not there, put in", static_cast<double>(ffr::now_ms() - start) / 1000.0);
        if (!in) { clearTasks(foe); placePed(foe, spot); }
    }
    face(foe, headingTo(where(foe), where(p)));
    N<void>(0xF53C7A8EE2256CF5ull, foe, vec(where(p)), -1);
    return foe;
}
struct Bet { float odds = 0; bool quick = false; };  // the stake itself is in the career, so it survives a crash

// One bout from walking in to the purse. False = the player lost or walked out.
bool bout(const Venue& v, const Bout& b, const std::string& title, const Bet& bet = {}) {
    const Ped p = me();
    // wait for the player to step in
    uint64_t start = ffr::now_ms(), inSince = 0;
    big(title, "VS  " + b.who.name + "   " + b.record, 4000);
    info("Step into the ring   Purse " + money(purse(rankOf(g_career.wins), b)));
    for (;;) {
        ringTick(v);
        const uint64_t now = ffr::now_ms();
        if (dist2d(where(p), v.pos) <= v.radius) { if (!inSince) inSince = now; if (now - inSince > 1200) break; }
        else inSince = 0;
        if (now - start > 180000) { say(g_career.stake ? "Nobody in the cage, so I keep the bet. Your record stays as it is." : "Nobody in the cage. We leave that one out of the book."); info(""); g_career.stake = 0; saveCareer(); return false; }
        wait();
    }
    info("");
    Ped foe = enterFoe(v, b);
    if (!foe.valid()) { stakeBack("no opponent"); say("Your opponent never showed up. No fight."); return true; }
    struct Guard { ~Guard() { hud([](Hud& h) { h.bet.clear(); }); if (!ffr::g_shutting_down) { if (g_foe.valid()) { try { destroy(g_foe, KPed); } catch (...) {} } g_foe = {}; } g_foeWeapon = 0; } } guard;
    big(b.who.name, b.title ? "FOR THE TITLE" : b.record, 2300);
    ringWait(v, 1500);
    for (int i = 3; i > 0; --i) { big(std::to_string(i), "", 900); ringWait(v, 850); }
    big("FIGHT!", "", 1100, .72f, .5f, 1.f);
    sound(g_bell, 2, 1.f);
    if (g_career.stake) hud([&](Hud& h) { h.bet = "BET " + money(g_career.stake) + " AT " + oddsText(bet.odds); });

    const int rankBefore = rankOf(g_career.wins);
    const float floor = where(p).z;
    const Result r = fight(v, b, foe);
    sound(g_bell, 2, 1.f); sound(g_roar, 1, 1.f); cheer();
    int64_t pay = purse(rankBefore, b);
    std::string betNote;
    if (r.won) {
        const int64_t extra = r.ko ? quickBonus(pay, r.seconds) : 0;
        pay += extra;
        if (r.fouls >= 2) pay = pay * 3 / 4;
        ++g_career.wins; ++g_career.seasonWins; ++g_career.streak; if (r.ko) ++g_career.kos;
        g_career.best = std::max(g_career.best, g_career.streak);
        if (b.who.rival) g_career.rival.clear();
        if (b.title && !g_career.champion) { g_career.champion = 1; say("The old boss is down! This cage has a new one!"); }
        big("", "PURSE " + money(pay), 4500, 1, 1, 1, r.ko ? "knockout.png" : "winner.png");
        toast("trophy.png", "You won " + money(pay), extra ? "Early finish: +20%" : "Record " + std::to_string(g_career.wins) + "-" + std::to_string(g_career.losses), 6000);
        static const char* l[] = {"Easy money. You make it look boring.", "Clean finish. I like clean.", "Good night! Mind the step on the way out."};
        if (!b.title) say(l[g_rng.below(3)]);
        if (g_career.stake) {
            const bool quick = bet.quick && r.ko && r.seconds < 60.0;
            // The add-on doubles what is won, and halves it when it took too long.
            const int64_t won = betPays(g_career.stake, bet.odds) - g_career.stake, all = g_career.stake + (bet.quick ? (quick ? won * 2 : won / 2) : won);
            logf("bet won: $%lld at %.2f pays $%lld%s", static_cast<long long>(g_career.stake), static_cast<double>(bet.odds), static_cast<long long>(all), quick ? " (quick knockout)" : "");
            g_career.stake = 0; g_ride = all; owe(all);
            betNote = "Bet paid " + money(all);
        }
    } else {
        ++g_career.losses; ++g_career.seasonLosses; g_career.streak = 0;
        if (g_career.stake) { logf("bet lost: $%lld", static_cast<long long>(g_career.stake)); betNote = "Bet lost: " + money(g_career.stake); g_career.stake = 0; g_ride = 0; }
        if (b.title) g_career.champion = 0;
        if (r.dq) { pay = 0; say("That's it! Disqualified!", 4000, "REF"); big("DISQUALIFIED", "HIT A DOWNED FIGHTER", 4500, 1.f, .3f, .25f); }
        else if (r.forfeit) { pay = 0; say("You left the cage in the middle of it. That goes in the book as a loss."); big("FORFEIT", "", 3500, 1.f, .3f, .25f); }
        else {
            pay = showMoney(pay);
            g_career.injury = std::min(2, g_career.injury + 1);
            if (g_career.rival.empty() && !b.title) g_career.rival = b.who.name;
            big("KNOCKED OUT", "SHOW MONEY " + money(pay), 4500, 1.f, .3f, .25f);
            toast("coins.png", "Loser's share " + money(pay), g_career.injury == 2 ? "Badly hurt" : "Bruised", 6000);
            say("You stood up again. Most don't.");
        }
    }
    owe(pay);
    saveCareer();
    logf("result: %s in %.1f s, pay %lld, record %d-%d", r.won ? "won" : r.dq ? "disqualified" : r.forfeit ? "forfeit" : "lost", r.seconds, static_cast<long long>(pay), g_career.wins, g_career.losses);
    for (const uint64_t end = ffr::now_ms() + 4200, half = end - 2100; ffr::now_ms() < end;) {
        const V3 w = where(r.won ? p : foe), o = where(r.won ? foe : p);
        refereeTo(inside(v, {w.x + 0.9f, w.y + 0.3f, w.z}, 0.9f), o, 1.f, 700);  // beside the winner
        ringWait(v, 0);
        if (!betNote.empty() && ffr::now_ms() > half) { toast("coins.png", betNote, "", 5000); betNote.clear(); }
    }
    clearTasks(foe);
    destroy(foe, KPed); g_foe = {};
    if (!r.won && !r.forfeit && !r.dq) { N<void>(0x1E908484004ADF5Cull, p, 100); standUp(v, p, floor, "player"); }
    if (rankOf(g_career.wins) > rankBefore)
        say(std::string("They ask for you by name now. You're ") + rankName(rankOf(g_career.wins)) + ", and it pays better.", 6000);
    return r.won;
}

bool ask(const Venue& v, const std::string& text, uint32_t ms) {
    const uint64_t end = ffr::now_ms() + ms;
    prompt(text);
    ringTick(v);
    bool yes = false;
    for (;;) {
        wait(); ringTick(v);
        if (g_keys.yes) { yes = true; break; }
        if (g_keys.no || ffr::now_ms() > end) break;
    }
    prompt("");
    return yes;
}
constexpr const char* kNoCash = "NO CASH ON YOU   BUCKME DOESN'T COUNT HERE";
Pools pools() { return {g_men, g_women, S.opponents.load()}; }
// Two buttons are enough: one takes what is shown, the other goes on to the next stake.
Bet placeBet(const Venue& v, const Bout& b) {
    Bet out;
    if (!S.betting) return out;
    out.odds = betOdds(rankOf(g_career.wins), b, g_career.injury, g_career.streak, S.tough * levelOf(S.difficulty).toughPct / 100, static_cast<int>(static_cast<float>(S.damage) * levelOf(S.difficulty).hurt));
    g_ride = std::min<int64_t>(g_ride, static_cast<int64_t>(S.maxBet) * 5);  // letting it ride has an end too
    const int64_t cash = g_cash.load(), again = g_ride > 0 && (cash < 0 || cash >= g_ride) ? g_ride : 0;
    const auto list = stakes(S.maxBet, again, again && cash >= 0 ? std::max<int64_t>(cash, 100) : cash);
    const bool broke = list.size() == 1;
    size_t at = firstStake(list, again > 0);
    const uint64_t end = ffr::now_ms() + 45000;
    struct Clear { ~Clear() { prompt(""); hud([](Hud& h) { h.betLine.clear(); }); } } clear;
    if (broke) { logf("no bet offered: $%lld in the wallet", static_cast<long long>(cash)); say("No cash on you, no bet. Your phone's no good here. " + shortName(b.who.name) + " is next.", 6000); }
    else say("Want to put something on yourself? " + shortName(b.who.name) + " is next.", 5000);
    for (;;) {
        const int64_t s = list[at];
        const bool ride = again > 0 && at == 0;
        hud([&](Hud& h) { h.betLine = s ? std::string(ride ? "LET IT RIDE   " : "YOU AT ") + oddsText(out.odds) + "   WINS BACK " + money(betPays(s, out.odds)) : broke ? kNoCash : "NO BET"; });
        prompt((s ? "E  Bet " + money(s) : std::string("E  Fight without a bet")) + (broke ? "" : "     Q  Change stake"));
        for (;;) {
            wait(); ringTick(v);
            if (g_keys.yes || g_keys.no) break;
            if (ffr::now_ms() > end) return out;
        }
        if (g_keys.no) { at = (at + 1) % list.size(); continue; }
        if (!s) return out;
        prompt("");
        if (!takeMoney(v, s)) { say(g_cash.load() >= 0 && g_cash.load() < s ? "You don't have that on you." : "Your money won't come out. Try again."); continue; }
        g_career.stake = s; saveCareer();
        break;
    }
    hud([&](Hud& h) { h.betLine = "KNOCKOUT INSIDE 60 SECONDS   DOUBLE THE WIN, OR HALF OF IT"; });
    out.quick = ask(v, "E  Add it     Q  No thanks", 15000);
    logf("bet: $%lld at %.2f%s", static_cast<long long>(g_career.stake), static_cast<double>(out.odds), out.quick ? ", quick knockout" : "");
    toast("coins.png", money(g_career.stake) + " on yourself", oddsText(out.odds) + (out.quick ? ", inside 60 seconds" : ""), 4000);
    return out;
}

// Six rounds of three, one after the other, for the pot. The player's bar carries over.
void survival(const Venue& v) {
    bool hard = false;
    struct Tidy { ~Tidy() { hud([](Hud& h) { h.fight = false; h.info.clear(); h.prompt.clear(); h.bet.clear(); }); g_duck = 1.f; g_radioNext = 0; if (!ffr::g_shutting_down) { try { refereeOut(); wallsDown(); restoreWorld(); if (g_foe.valid()) destroy(g_foe, KPed); } catch (...) {} g_foe = {}; } g_foeWeapon = 0; } } tidy;
    stopUndercard();
    {   // which one? No answer = neither.
        struct Clear { ~Clear() { prompt(""); hud([](Hud& h) { h.betLine.clear(); }); } } clear;
        hud([](Hud& h) { h.betLine = "HARDCORE   NO LAST ROUND   MORE HEALTH AND HARDER EVERY ROUND" + (g_career.hardcore ? "   BEST " + std::to_string(g_career.hardcore) : std::string()); });
        prompt("E  Survival ($100)     Q  HARDCORE ($250)");
        ringTick(v);  // the button that brought him here is used up
        for (const uint64_t end = ffr::now_ms() + 20000;;) {
            wait(); ringTick(v);
            if (g_keys.yes) break;
            if (g_keys.no) { hard = true; break; }
            if (ffr::now_ms() > end) { restoreWorld(); return; }
        }
    }
    auto potOf = [&](int cleared) { return hard ? hardcorePot(cleared) : survivalPot(cleared); };
    auto keepBest = [&](int cleared) { int& best = hard ? g_career.hardcore : g_career.survival; best = std::max(best, cleared); saveCareer(); };
    if (!takeMoney(v, hard ? 250 : 100)) { say(hard ? "Two-fifty for hardcore, in cash. Come back when you have it." : "Hundred to get in, in cash. Come back when you have it."); return; }
    copsOff(); limp(0); duck(0.85f);
    if (hard) big("SURVIVAL HARDCORE", "NO LAST ROUND   EVERY ONE WORSE THAN THE ONE BEFORE", 5000, 1.f, .3f, .25f);
    else big("SURVIVAL", "SIX ROUNDS   THREE EACH   " + money(survivalPot(kSurvivalRounds)) + " FOR ALL OF THEM", 5000);
    say(hard ? "Hardcore, huh? They keep coming, and they keep getting bigger. Your funeral." : "Three at a time, one after the other. Later on they bring toys.", 5000);
    if (v.hasCage && !g_set.e.valid() && !g_set.standInTried) { g_set.since = ffr::now_ms() - 10000; g_set.look = 0; g_set.ask = ffr::now_ms() + 20000; setPiece(v, true); }
    wallsUp(v);
    refereeIn(v);
    const Ped p = me();
    info("Step into the ring");
    for (const uint64_t start = ffr::now_ms(); dist2d(where(p), v.pos) > v.radius;) {
        ringWait(v, 0);
        if (ffr::now_ms() - start > 120000) { say("Changed your mind? Fee stays here."); return; }
    }
    info("");
    Body you;
    std::string last;
    for (int round = 1; hard || round <= kSurvivalRounds; ++round) {
        big("ROUND " + std::to_string(round), round == (hard ? 4 : 3) ? "THEY BRING BATS NOW" : round == (hard ? 7 : 5) ? "KNIVES OUT" : hard && round > 1 ? "STRONGER, FASTER, MORE HEALTH" : "", 2200);
        sound(g_bell, 2, 1.f);
        ringWait(v, 1500);
        for (int i = 0; i < 3; ++i) {
            Bout b = makeMixed(g_rng, pools(), last);
            b.record = makeRecord(g_rng, std::min(4, round - 1));
            b.hp = survivalHp(round, i); b.round = round; b.inRound = i; b.weapon = survivalWeapon(round, i);
            if (hard) { b.hp = hardcoreHp(round, i); b.dial = hardcoreDial(S.difficulty, round); b.punch = hardcorePunch(round); b.weapon = hardcoreWeapon(round, i); }
            const Ped foe = enterFoe(v, b);
            if (!foe.valid()) continue;
            hud([&](Hud& h) { h.bet = round > 1 ? "POT " + money(potOf(round - 1)) : ""; });
            const float floor = where(p).z;
            const Result r = fight(v, b, foe, &you);
            sound(g_roar, 1, 0.8f); cheer();
            logf("%s round %d, %d of 3: %s in %.1f s, %d of %d left", hard ? "hardcore" : "survival", round, i + 1, r.won ? "won" : "over", r.seconds, you.hp, you.total);
            if (!r.won) {
                big(r.dq ? "DISQUALIFIED" : r.forfeit ? "FORFEIT" : "KNOCKED OUT", "ROUND " + std::to_string(round), 4500, 1.f, .3f, .25f);
                say(r.dq ? "Hands off when they're down. You're out." : "Good run. Pot stays with me.");
                if (!r.dq && !r.forfeit) g_career.injury = std::min(2, g_career.injury + 1);
                keepBest(round - 1);
                ringWait(v, 2500);
                if (!r.dq && !r.forfeit) standUp(v, p, floor, "player");
                return;
            }
            ringWait(v, 900);
            destroy(foe, KPed); g_foe = {}; g_foeWeapon = 0;
        }
        keepBest(round);
        you.hp = std::min(you.total, you.hp + you.total / 4);  // a quarter back after every round
        const int64_t pot = potOf(round);
        if (!hard && round == kSurvivalRounds) {
            owe(pot); saveCareer();
            big("", "ALL SIX   " + money(pot), 6000, 1, 1, 1, "winner.png");
            toast("trophy.png", "Survival cleared", money(pot), 7000);
            say("I have never seen anybody do that. Never.", 6000);
            return;
        }
        toast("coins.png", "Round " + std::to_string(round) + " cleared", "Pot " + money(pot) + ", next " + money(potOf(round + 1)), 6000);
        if (!ask(v, "E  Round " + std::to_string(round + 1) + "     Q  Take " + money(pot), 45000)) {
            owe(pot); saveCareer();
            big("", "TOOK " + money(pot), 4000, 1, 1, 1, "winner.png");
            return;
        }
    }
}

void evening(const Venue& v) {
    struct Tidy { ~Tidy() { hud([](Hud& h) { h.fight = false; h.info.clear(); h.prompt.clear(); }); g_duck = 1.f; g_radioNext = 0; if (!ffr::g_shutting_down) { try { refereeOut(); wallsDown(); restoreWorld(); } catch (...) {} } } } tidy;
    stopUndercard();
    g_ride = 0;
    const auto card = makeCard(g_rng, g_career, pools(), S.fights);
    logf("card with %zu fights at %s", card.size(), v.name.c_str());
    g_foughtNight = nightOf(dayNow(), hourNow());
    big("CAGE NIGHTS", v.name + "   SEASON " + std::to_string(g_career.season) + "   NIGHT " + std::to_string(g_career.night), 4500);
    copsOff(); limp(0); duck(0.85f);
    ringWait(v, 1500);
    if (v.hasCage && !g_set.e.valid() && !g_set.standInTried) {  // straight in, before the cage had its time
        g_set.since = ffr::now_ms() - 10000; g_set.look = 0; g_set.ask = ffr::now_ms() + 20000;
        setPiece(v, true);
    }
    wallsUp(v);
    refereeIn(v);
    ringWait(v, 2000);
    bool stay = true;
    for (size_t i = 0; i < card.size() && stay; ++i) {
        const std::string t = card[i].title ? "TITLE FIGHT" : card[i].main ? "MAIN EVENT" : "FIGHT " + std::to_string(i + 1) + " OF " + std::to_string(card.size());
        const Bet bet = placeBet(v, card[i]);
        const bool won = bout(v, card[i], t, bet);
        if (i + 1 < card.size()) stay = ask(v, won ? "E  Next fight     Q  Leave" : "E  Go again     Q  Leave", 60000);
    }
    std::string last;
    for (int n = 1; n <= 3 && stay; ++n) {
        if (!ask(v, "E  Late shift (half pay)     Q  Leave", 30000)) break;
        Bout b = makeMixed(g_rng, pools(), last); b.afterHours = n; b.record = makeRecord(g_rng, rankOf(g_career.wins));
        const Bet bet = placeBet(v, b);
        stay = bout(v, b, "LATE SHIFT " + std::to_string(n), bet);
    }
    if (g_career.lastNight != g_foughtNight) {
        g_career.lastNight = g_foughtNight;
        if (++g_career.night > 7) {
            big("SEASON " + std::to_string(g_career.season) + " OVER", std::to_string(g_career.seasonWins) + " - " + std::to_string(g_career.seasonLosses), 5000, 1.f, .85f, .3f, "");
            g_career.night = 1; ++g_career.season; g_career.seasonWins = g_career.seasonLosses = 0;
        }
    }
    saveCareer();
    say("Lights out, folks. You stand at " + std::to_string(g_career.wins) + "-" + std::to_string(g_career.losses) + ".", 6000);
}

// ---------------------------------------------------------------- undercard: two others fight until your night starts
struct Corner { Ped ped; std::string name; Body body; uint64_t outside = 0; int full = 200, last = 200; float strength = 1, odds = 2; };
struct Undercard {
    enum { Off, Pause, Bets, Fight, Down, Over } state = Off;
    int side = -1; size_t at = 1; int64_t stake = 0; bool asking = false;  // the player's bet
    Corner c[2];
    int bouts = 0, floored = 0, venue = -1, night = -999;
    uint64_t next = 0, started = 0, lastHit = 0;
} g_uc;
constexpr int kUnderBouts = 3;
void underHud() {
    hud([](Hud& h) {
        h.under = g_uc.state == Undercard::Fight || g_uc.state == Undercard::Down;
        h.left = g_uc.c[0].name; h.right = g_uc.c[1].name; h.under = h.under || g_uc.state == Undercard::Bets;
        h.bet = g_uc.stake ? "BET " + money(g_uc.stake) + " ON " + shortName(g_uc.c[g_uc.side].name) + " AT " + oddsText(g_uc.c[g_uc.side].odds) : "";
        h.leftHp = g_uc.c[0].body.frac(); h.rightHp = g_uc.c[1].body.frac();
    });
}
void stopUndercard() {
    for (Corner& c : g_uc.c) if (c.ped.valid()) { destroy(c.ped, KPed); c.ped = {}; }
    if (g_uc.state != Undercard::Off && g_uc.state != Undercard::Pause) copsBack();
    if (g_uc.bouts && g_uc.state != Undercard::Off) logf("side fights ended, %d seen", g_uc.bouts);
    if (g_uc.stake) { stakeBack("the undercard was stopped"); g_uc.stake = 0; }
    g_uc.side = -1; g_uc.asking = false;
    g_uc.state = Undercard::Off;
    hud([](Hud& h) { h.under = false; h.bet.clear(); h.betLine.clear(); });
}
void undercard(const Venue& v, const Ped& p) {
    const uint64_t now = ffr::now_ms();
    if (!S.undercard) { if (g_uc.state != Undercard::Off) stopUndercard(); return; }
    const float d = dist2d(where(p), v.pos);
    const int night = nightOf(dayNow(), hourNow());
    if (g_uc.venue != g_scene || g_uc.night != night) { g_uc.venue = g_scene; g_uc.night = night; g_uc.bouts = 0; }
    switch (g_uc.state) {
    case Undercard::Off:
        if (g_uc.bouts >= kUnderBouts || g_foughtNight == night || d > 60.f) return;
        g_uc.state = Undercard::Pause; g_uc.next = now + 6000;
        return;
    case Undercard::Pause: {
        if (d > 80.f) { stopUndercard(); return; }
        if (now < g_uc.next || d < v.radius) return;  // not on top of somebody standing in the ring
        const auto& pool = g_women.size() > 1 && S.opponents != 1 && (S.opponents == 2 || g_rng.chance(40)) ? g_women : g_men;
        const bool f = &pool == &g_women;
        std::string last;
        for (int i = 0; i < 2; ++i) {
            const Bout b = makeBout(g_rng, pool, f, last);
            const float side = i ? 1.f : -1.f;
            const V3 at{v.pos.x + side * std::min(1.6f, v.radius * 0.5f), v.pos.y, v.pos.z};
            Corner& c = g_uc.c[i];
            c = {};
            c.name = b.who.name;
            if (!ffr::spawn_ped(modelKey(b.who.model), vec(at), headingTo(at, v.pos), &c.ped) || !c.ped.valid()) {
                c.ped = {};
                logf("undercard: nobody came, next try in 18 s");
                stopUndercard(); g_uc.state = Undercard::Pause; g_uc.next = ffr::now_ms() + 18000;
                return;
            }
            prepareFoe(c.ped);
            c.full = c.last = fullHealth(c.ped);
            c.strength = 0.8f + static_cast<float>(g_rng.below(46)) / 100.f;
            c.body.total = c.body.hp = static_cast<int>(190.f * c.strength);
        }
        copsOff();
        for (int i = 0; i < 2; ++i) { g_uc.c[i].odds = sideOdds(g_uc.c[i].strength, g_uc.c[1 - i].strength); N<void>(0xF53C7A8EE2256CF5ull, g_uc.c[i].ped, vec(v.pos), -1); }
        g_uc.state = Undercard::Bets; g_uc.side = -1; g_uc.at = 1; g_uc.stake = 0;
        g_uc.next = ffr::now_ms() + (S.betting && d < 30.f ? 25000 : 1500);
        if (S.betting && d < 30.f) say("Undercard's up. Get to the ring if you want some of this.");
        underHud();
        return;
    }
    case Undercard::Bets: {
        if (d > 90.f || !exists(g_uc.c[0].ped) || !exists(g_uc.c[1].ped)) { stopUndercard(); return; }
        N<void>(0xBB7A09AC66EE0B5Dull, true);
        if (now < g_uc.next && S.betting) { g_uc.asking = !g_uc.stake && d < 30.f; return; }
        g_uc.asking = false; hud([](Hud& h) { h.betLine.clear(); });
        for (int i = 0; i < 2; ++i) { movement(g_uc.c[i].ped, 3); attack(g_uc.c[i].ped, g_uc.c[1 - i].ped); }
        g_uc.state = Undercard::Fight; g_uc.started = g_uc.lastHit = ffr::now_ms(); g_uc.next = g_uc.started + 1500;
        if (d < 40.f) sound(g_bell, 2, 0.6f);
        if (!g_uc.bouts++) say("These two warm the floor up. Then it's you.");
        logf("undercard: bout %d, %s vs %s, %d and %d health", g_uc.bouts, g_uc.c[0].name.c_str(), g_uc.c[1].name.c_str(), g_uc.c[0].full, g_uc.c[1].full);
        underHud();
        return;
    }
    case Undercard::Fight:
    case Undercard::Down: {
        if (d > 90.f || !exists(g_uc.c[0].ped) || !exists(g_uc.c[1].ped)) { stopUndercard(); return; }
        N<void>(0xBB7A09AC66EE0B5Dull, true);
        if (g_uc.state == Undercard::Down) {
            if (now < g_uc.next) return;
            Corner& c = g_uc.c[g_uc.floored];
            if (lying(c.ped) && now < g_uc.next + 5000) return;  // still on the way up
            c.body.getUp(35);
            foeUpright(c.ped, g_uc.c[1 - g_uc.floored].ped, now >= g_uc.next + 5000);
            attack(g_uc.c[1 - g_uc.floored].ped, c.ped);
            for (Corner& x : g_uc.c) x.last = health(x.ped);
            g_uc.state = Undercard::Fight; g_uc.lastHit = now; g_uc.next = now + 1500;
            underHud();
            return;
        }
        const bool again = now >= g_uc.next;
        if (again) g_uc.next = now + 1500;
        for (int i = 0; i < 2; ++i) {
            Corner &c = g_uc.c[i], &other = g_uc.c[1 - i];
            const bool out = dead(c.ped) || N<bool>(0xA912A57F27C6BAF8ull, c.ped);
            int took = std::max(0, c.last - health(c.ped));
            if (took > 0) took = std::max(took, 8);
            if (out) took = std::max(took, 20);
            Hit h = c.body.take(took, 1.f);
            if (now - g_uc.started > 100000 && c.body.hp <= other.body.hp) { c.body.hp = 0; h = Hit::Out; }  // the crowd has seen enough
            if (took > 0) { g_uc.lastHit = now; if (!out) setHealth(c.ped, c.full); if (h == Hit::Big && d < 40.f) sound(g_thud, 0, 0.5f); }
            if (out) foeUpright(c.ped, other.ped);
            c.last = std::max(1, health(c.ped));
            if (h == Hit::Down || h == Hit::Out) {
                N<void>(0xF5B6A5D706FBD80Full, c.ped, h == Hit::Out ? 9000 : kDownMs, false);
                clearTasks(other.ped);
                cheer();
                if (d < 40.f) sound(g_roar, 1, 0.6f);
                g_uc.floored = i;
                if (h == Hit::Out) {
                    scenario(other.ped, "stand_cheer");
                    logf("side fight: %s won, %.0f s", other.name.c_str(), static_cast<double>(now - g_uc.started) / 1000.0);
                    if (d < 40.f) toast("fist.png", other.name, "Knockout over " + c.name);
                    if (g_uc.stake) {
                        const bool won = g_uc.side == 1 - i;
                        const int64_t all = won ? betPays(g_uc.stake, other.odds) : 0;
                        logf("undercard bet %s: $%lld, pays $%lld", won ? "won" : "lost", static_cast<long long>(g_uc.stake), static_cast<long long>(all));
                        toast(won ? "trophy.png" : "coins.png", won ? "You won " + money(all) : "Bet lost: " + money(g_uc.stake), other.name + " takes it", 6000);
                        g_career.stake = 0; g_uc.stake = 0; if (all) owe(all); saveCareer();
                    }
                    g_uc.state = Undercard::Over; g_uc.next = now + 6500;
                } else { g_uc.state = Undercard::Down; g_uc.next = now + 4300; }
                break;
            }
            const V3 cp = where(c.ped);
            if (insideFence(v, cp)) c.outside = 0; else if (!c.outside) c.outside = now;
            if (c.outside && (now - c.outside >= 5000 || !inRing(v, cp, 1.0f))) {
                const V3 op = where(other.ped); V3 in = backInside(v, op); if (insideFence(v, op)) in.z = op.z;
                c.outside = 0;
                placePed(c.ped, in); face(c.ped, headingTo(in, op)); attack(c.ped, other.ped);
                logf("side fight: one left the cage, moved in");
            }
            if (again) { fists(c.ped); if (!N<bool>(0x9959D871B7A60E03ull, c.ped, other.ped) || now - g_uc.lastHit > 12000) attack(c.ped, other.ped); }
        }
        underHud();
        return;
    }
    case Undercard::Over:
        if (now < g_uc.next) return;
        for (Corner& c : g_uc.c) { destroy(c.ped, KPed); c.ped = {}; }
        copsBack();
        g_uc.state = g_uc.bouts < kUnderBouts ? Undercard::Pause : Undercard::Off;
        g_uc.next = now + 12000;
        return;
    }
}

// The player's say in it, at the ringside. True while it has the buttons.
bool undercardBet(const Venue& v) {
    if (g_uc.state != Undercard::Bets || !g_uc.asking) return false;
    if (g_uc.side < 0) {
        hud([](Hud& h) { h.betLine = g_uc.c[0].name + "  " + oddsText(g_uc.c[0].odds) + "     " + g_uc.c[1].name + "  " + oddsText(g_uc.c[1].odds); });
        prompt("E  Bet on " + shortName(g_uc.c[1].name) + "     Q  Bet on " + shortName(g_uc.c[0].name));
        if (g_keys.yes || g_keys.no) { g_uc.side = g_keys.yes ? 1 : 0; g_uc.at = firstStake(stakes(S.maxBet, 0, g_cash.load()), false); g_uc.next = std::max(g_uc.next, ffr::now_ms() + 12000); }
        return true;
    }
    const auto list = stakes(S.maxBet, 0, g_cash.load());
    const bool broke = list.size() == 1;
    g_uc.at = std::min(g_uc.at, list.size() - 1);
    const int64_t s = list[g_uc.at];
    const Corner& c = g_uc.c[g_uc.side];
    hud([&](Hud& h) { h.betLine = s ? c.name + " AT " + oddsText(c.odds) + "   WINS BACK " + money(betPays(s, c.odds)) : broke ? kNoCash : "NO BET"; });
    prompt((s ? "E  Bet " + money(s) : std::string("E  Just watch")) + (broke ? "" : "     Q  Change stake"));
    if (g_keys.no) { g_uc.at = (g_uc.at + 1) % list.size(); return true; }
    if (!g_keys.yes) return true;
    prompt(""); hud([](Hud& h) { h.betLine.clear(); });
    if (s && !takeMoney(v, s)) { say("You don't have that on you."); return true; }
    if (s) { g_uc.stake = g_career.stake = s; saveCareer(); logf("undercard bet: $%lld on %s at %.2f", static_cast<long long>(s), c.name.c_str(), static_cast<double>(c.odds)); }
    g_uc.asking = false; g_uc.next = ffr::now_ms() + 1200;
    underHud();
    return true;
}

// ---------------------------------------------------------------- main loop
void step() {
    static uint64_t nextSlow = 0;
    static int near = -1;
    static bool closedNear = false;
    const uint64_t now = ffr::now_ms();
    const Ped p = me();
    if (!S.enabled || !exists(p) || dead(p)) { limp(0); clearScene(); removeBlips(); prompt(""); wait(500); return; }
    if (now >= nextSlow) {
        nextSlow = now + 700;
        settle();
        limp(g_career.injury);
        static int64_t lastClock = -1;
        const int64_t clock = static_cast<int64_t>(dayNow()) * 1440 + hourNow() * 60 + N<int>(0x47DC2440B1E9DDCEull);
        if (lastClock >= 0 && g_career.injury && slept(lastClock, clock)) {
            g_career.injury = 0; saveCareer(); limp(0);
            toast("info.png", "Rested up", "Your injuries are gone.");
        }
        lastClock = clock;
        const bool o = isOpen();
        keepBlips();
        const V3 at = where(p);
        near = -1;
        for (size_t i = 0; i < g_venues.size(); ++i) if (dist2d(at, g_venues[i].pos) < 110.f) near = static_cast<int>(i);
        if (g_scene >= 0 && (farAway(g_venues[g_scene], 180.f) || !o)) clearScene();
        if (g_scene < 0 && near >= 0 && o) buildScene(near);
        closedNear = !o && near >= 0 && dist2d(at, g_venues[near].pos) < 30.f;
    }
    if (g_scene < 0) { info(closedNear ? "The cage is closed. Open from 22:00 to 04:00." : ""); prompt(""); wait(250); return; }
    g_keys.poll();
    keepMusic();
    setPiece(g_venues[g_scene], true);
    undercard(g_venues[g_scene], p);
    const V3 at = where(p);
    const Host* h = nullptr;
    for (const Host& x : g_hosts) if (dist2d(at, x.pos) < (x.doctor ? 2.4f : 5.f) && std::fabs(at.z - x.pos.z) < 2.5f && (!h || dist2d(at, x.pos) < dist2d(at, h->pos))) h = &x;
    const bool inCar = N<Entity>(0xE5D157829F6B52FEull, p, false).valid();
    // Your own fight comes first: bets on the others are taken at the ring only, and never while the host is within reach.
    const Venue& here = g_venues[g_scene];
    if (!h && !inCar && dist2d(at, here.pos) < here.reach() + 4.f && undercardBet(here)) { info(""); wait(); return; }
    std::string hint;  // set once a tick, so it doesn't flicker
    if (!h && !inCar && dist2d(at, here.pos) < 40.f)
        for (const Host& x : g_hosts) if (!x.doctor) { hint = "Want to fight? Talk to " + x.name + "." + (g_uc.asking ? "  Bets on this one: at the ring." : ""); break; }
    info(hint);
    hud([](Hud& x) { x.betLine.clear(); });
    if (!h || inCar) { prompt(""); wait(); return; }
    const int64_t fee = 100 * g_career.injury;
    if (h->doctor) prompt(g_career.injury ? "E  Let Stitches fix you  " + money(fee) : "");
    const bool cardDone = g_foughtNight == nightOf(dayNow(), hourNow()) && !S.anyHour;
    if (!h->doctor) prompt(S.survival ? std::string(cardDone ? "E  Talk to " + h->name : std::string("E  Fight card")) + "     Q  Survival" : "E  Talk to " + h->name);
    const bool wantSurvival = !h->doctor && S.survival && g_keys.no;
    if (!g_keys.yes && !wantSurvival) { wait(); return; }
    prompt("");
    if (h->doctor) {
        if (!g_career.injury) { wait(300); return; }
        if (g_payState != 0) { wait(300); return; }
        const bool paid = payNow(-fee, 2000);
        logf("doc: $%lld %s", static_cast<long long>(fee), paid ? "paid" : "not paid, on the house");
        g_career.injury = 0; saveCareer();
        N<void>(0x5A5BA7E8701DD98Aull, p); setHealth(p, maxHealth(p));
        limp(0); say("Eleven stitches, no charge for the scar.", 4000, "STITCHES");
        return;
    }
    if (cardDone && !wantSurvival) { say("One card a night, house rule. Tomorrow's another."); wait(300); return; }
    if (wantSurvival) {}
    else if (g_career.injury == 2) say("You look like a dropped cake. Let Stitches see to that first.");
    else say("Go on through. I kept your spot warm.");
    try { if (wantSurvival) survival(g_venues[g_scene]); else evening(g_venues[g_scene]); }
    catch (const Left& l) {
        logf("evening ended early");
        if (l.walked) { say(g_career.stake ? "Gone already? The bet stays here." : "Gone already? Suit yourself."); if (g_career.stake) logf("bet lost: $%lld", static_cast<long long>(g_career.stake)); g_career.stake = 0; }
        else stakeBack("the night broke off");
        saveCareer();
    }
}

void fiberMain(uintptr_t) {
    try {
        logf("script fiber running");
        while (!ffr::g_shutting_down) {
            try { step(); }
            catch (const vh::Missing& m) { logf("missing call 0x%016llX, pausing", static_cast<unsigned long long>(m.id)); wait(5000); }
            wait();
        }
    } catch (const ffr::FiberCancelled&) {
    } catch (const std::exception& e) { logf("stopped: %s", e.what()); }
    catch (...) { logf("stopped: unknown error"); }
}

// ---------------------------------------------------------------- overlay drawing
pengvin_utf8_t u8(const std::string& s) { pengvin_utf8_t r{}; r.data = reinterpret_cast<const uint8_t*>(s.data()); r.len = s.size(); return r; }
// The look: slim and out of the way, no boxes in a fight; yellow for him, teal for you. Pictures: design/make.py.
struct Rgb { float r, g, b; };
constexpr Rgb kAccent{1.f, .82f, .11f}, kTeal{.20f, .86f, .80f}, kInk{.045f, .075f, .125f}, kWhite{1, 1, 1}, kGrey{.72f, .72f, .76f}, kRed{.90f, .24f, .26f};
struct Pen {
    const pengvin_overlay_t* o;
    float k;  // 1 = 1080p
    // Text in the mod's own font (images, one per character, white with a dark edge, tinted here). align: 0 left, 1 centre, 2 right.
    float text(const std::string& s, float x, float y, float h, int align, Rgb c, float a, bool measure = false) {
        const bool large = h > 60 * k;
        const char* set = large ? "wL_" : "wS_";
        const float srcH = large ? 334.f : 93.f, f = h / srcH, pad = srcH * 0.10f;
        auto name = [&](unsigned char ch) { char n[16]; std::snprintf(n, sizeof n, "%s%02x.png", set, ch); return std::string(n); };
        float w = 0;
        for (unsigned char ch : s) { const auto it = g_glyph.find(name(ch)); w += it == g_glyph.end() ? srcH * 0.2f * f : (static_cast<float>(it->second) - pad) * f; }
        if (measure) return w;
        if (align == 1) x -= w / 2; else if (align == 2) x -= w;
        for (unsigned char ch : s) {
            const std::string n = name(ch);
            const auto it = g_glyph.find(n);
            if (it == g_glyph.end()) { x += srcH * 0.2f * f; continue; }
            const float gw = static_cast<float>(it->second) * f;
            o->image(o->ctx, u8(g_dir + "/ui/glyphs/" + n), x - pad * f / 2, y, gw, h, c.r, c.g, c.b, a);
            x += gw - pad * f;
        }
        return w;
    }
    float width(const std::string& s, float h) { return text(s, 0, 0, h, 0, kWhite, 0, true); }
    void rect(float x, float y, float w, float h, float round, Rgb c, float a) { if (w > 0 && a > 0) o->rect(o->ctx, x, y, w, h, c.r, c.g, c.b, a, round); }
    void image(const char* file, float x, float y, float w, float h, float a) { o->image(o->ctx, u8(g_dir + "/ui/" + file), x, y, w, h, 1, 1, 1, a); }
    // A bar with the part just lost still showing in red for a moment.
    void bar(float x, float y, float w, float h, float v, float& trail, float dt, Rgb c) {
        v = std::clamp(v, 0.f, 1.f);
        if (trail < v) trail = v; else trail = std::max(v, trail - dt * 0.35f);
        rect(x, y, w, h, 0, kInk, .85f);
        rect(x + w * v, y, w * (trail - v), h, 0, kRed, .95f);
        rect(x, y, w * v, h, 0, c, .97f);
    }
    // One fighter, slim: a stripe, the name and the record, a thin bar and the wind as a hairline under it. No box round it.
    void fighter(float x, float y, float w, const std::string& name, const std::string& sub, float hp, float gas, int downs, float& trail, float dt, Rgb c, float flash) {
        hp = std::clamp(hp, 0.f, 1.f); gas = std::clamp(gas, 0.f, 1.f);
        if (trail < hp) trail = hp; else trail = std::max(hp, trail - dt * 0.35f);
        rect(x - 13 * k, y, 3 * k, 51 * k, 0, c, 1);
        float size = 34 * k; const float room = w - width(sub, 34 * k) - 16 * k;
        if (const float nw = width(name, size); nw > room) size *= room / nw;
        text(name, x, y - 4 * k + (34 * k - size) * .6f, size, 0, kWhite, 1);
        text(sub, x + w, y - 4 * k, 34 * k, 2, kWhite, 1);
        const float by = y + 32 * k, bh = 11 * k;
        rect(x, by, w, bh, 0, kInk, .55f);
        rect(x, by, w * trail, bh, 0, kRed, .9f);
        rect(x, by, w * hp, bh, 0, hp < 0.25f ? Rgb{1.f, .45f, .25f} : c, 1);
        if (flash > 0) rect(x, by, w * trail, bh, 0, kWhite, flash);
        rect(x, y + 48 * k, w, 2.5f * k, 0, kInk, .55f);
        rect(x, y + 48 * k, w * gas, 2.5f * k, 0, kWhite, .9f);
        for (int n = 0; n < downs; ++n) rect(x + static_cast<float>(n) * 18 * k, y + 57 * k, 12 * k, 4 * k, 0, kRed, 1);
    }
    // One button: the key, or the pad's cross with the arm to press lit. Green says yes, red says no.
    float button(char key, bool pad, float x, float y, float s) {
        const bool yes = key == 'E';
        const Rgb c = yes ? Rgb{.12f, .70f, .62f} : Rgb{.93f, .30f, .22f}, dark = kInk;
        rect(x - s * .07f, y - s * .07f, s * 1.14f, s * 1.14f, s * .27f, kWhite, .95f);
        rect(x, y, s, s, s * .22f, pad ? dark : c, 1);
        if (!pad) {
            const float h = s * .95f;
            text(std::string(1, key), x + s / 2, y + (s - h) / 2 - s * .02f, h, 1, kWhite, 1);
            return s;
        }
        const float arm = s * .27f, r = s * .06f, mid = (s - arm) / 2, edge = s * .10f;
        const Rgb cross{.60f, .58f, .70f};
        rect(x + mid, y + edge, arm, s - 2 * edge, r, cross, 1);
        rect(x + edge, y + mid, s - 2 * edge, arm, r, cross, 1);
        const float ax = yes ? x + mid + arm * .8f : x + edge * .4f, aw = s - mid - arm * .8f - edge * .4f;
        rect(ax, y + mid - s * .05f, aw, arm + s * .10f, r, c, 1);
        const float cy = y + s / 2, tip = yes ? ax + aw * .86f : ax + aw * .14f, back = yes ? ax + aw * .34f : ax + aw * .66f, hh = s * .12f;
        o->triangle(o->ctx, tip, cy, back, cy - hh, back, cy + hh, 1, 1, 1, 1);
        return s;
    }
};
void draw(const pengvin_overlay_t* o) {
    Hud h; { std::lock_guard<std::mutex> l(g_hudMx); h = g_hud; }
    for (std::string* s : {&h.foe, &h.left, &h.right, &h.big, &h.bigSub}) for (char& c : *s) c = static_cast<char>(std::toupper(static_cast<unsigned char>(c)));
    const uint64_t now = ffr::now_ms();
    static uint64_t last = 0;
    static float trails[4] = {1, 1, 1, 1};
    const float dt = std::min(0.1f, static_cast<float>(now - last) / 1000.f); last = now;
    Pen n{o, o->height / 1080.f * static_cast<float>(S.hudScale) / 100.f};
    const float k = n.k, cx = o->width / 2, W = o->width, H = o->height;
    if (h.fight) {
        const float w = 400 * k, x = cx - w / 2, y = 30 * k;
        const float hit = h.heavyAt && now - h.heavyAt < 650 ? 1.f - static_cast<float>(now - h.heavyAt) / 650.f : 0.f;
        n.fighter(x, y, w, h.foe, h.foeRec, h.foeHp, h.foeGas, h.foeDowns, trails[0], dt, kAccent, hit * .8f);
        if (hit > 0) n.text("HEAVY HIT", x + w + 18 * k, y + 18 * k - (1.f - hit) * 10 * k, 30 * k, 0, {1.f, .45f, .25f}, hit);
        float under = y + 56 * k;
        if (!h.foeSub.empty()) { n.text(h.foeSub, cx, under, 25 * k, 1, kAccent, 1); under += 25 * k; }
        if (!h.bet.empty()) n.text(h.bet, cx, under, 25 * k, 1, kGrey, 1);
        // You: at the bottom, only once there is something to see.
        if (h.youHp < .995f || h.youDowns > 0) {
            const float uw = 260 * k, ux = cx - uw / 2, uy = H - 78 * k;
            n.fighter(ux, uy, uw, "YOU", h.you, h.youHp, h.youGas, h.youDowns, trails[1], dt, kTeal, 0);
        } else trails[1] = h.youHp;
    } else {
        trails[0] = trails[1] = 1;
        if (h.under) {
            const float w = 300 * k, y = 20 * k, lx = cx - w - 34 * k, rx = cx + 34 * k;
            // long names get smaller instead of running into each other
            const auto fit = [&](const std::string& s) { const float nw = n.width(s, 30 * k); return 30 * k * (nw > w ? w / nw : 1.f); };
            const float ls = fit(h.left), rs = fit(h.right);
            n.text(h.left, lx, y + (30 * k - ls) / 2, ls, 0, kWhite, 1); n.text(h.right, rx + w, y + (30 * k - rs) / 2, rs, 2, kWhite, 1);
            n.text("VS", cx, y + 6 * k, 34 * k, 1, kAccent, 1);
            n.bar(lx, y + 31 * k, w, 7 * k, h.leftHp, trails[2], dt, kWhite); n.bar(rx, y + 31 * k, w, 7 * k, h.rightHp, trails[3], dt, kWhite);
            if (h.bet.empty()) n.text("UNDERCARD", cx, y + 42 * k, 24 * k, 1, kGrey, 1);
            else n.text(h.bet, cx, y + 44 * k, 28 * k, 1, {1.f, .80f, .30f}, 1);
        } else trails[2] = trails[3] = 1;
    }
    if (now < h.bigEnd) {
        const float in = std::clamp(static_cast<float>(now - h.bigStart) / 140.f, 0.f, 1.f);
        const float a = in * std::min(1.f, static_cast<float>(h.bigEnd - now) / 300.f), pop = 1.12f - 0.12f * in;
        float y = H * .27f;
        if (!h.bigImage.empty()) {
            if (h.bigImage == "knockout.png") { const float w = 470 * k * pop, ih = w * 247.f / 1100.f; n.image("knockout.png", cx - w / 2, y, w, ih, a); y += ih * .97f; }
            const float w = 390 * k * pop, ih = w * 263.f / 1100.f;
            n.image("winner.png", cx - w / 2, y, w, ih, a);
            y += ih + 14 * k;
        } else if (!h.big.empty()) {
            // long names get smaller instead of running off the screen
            float size = (h.big.size() <= 2 ? 170.f : 104.f) * k * pop;
            if (const float w = n.width(h.big, size); w > W * .8f) size *= W * .8f / w;
            n.text(h.big, cx, y, size, 1, {h.br, h.bg, h.bb}, a);
            y += size + 4 * k;
        }
        if (!h.bigSub.empty()) n.text(h.bigSub, cx, y, 42 * k, 1, h.bigImage.empty() ? kAccent : kWhite, a);
    }
    if (now < h.toastEnd && !h.nToast) {
        const float slide = 1.f - std::clamp(static_cast<float>(now - h.toastStart) / 200.f, 0.f, 1.f), a = (1.f - slide) * std::min(1.f, static_cast<float>(h.toastEnd - now) / 300.f);
        const float tw = std::max(n.width(h.toast, 40 * k), n.width(h.toastSub, 28 * k)), x = W - 48 * k - tw + slide * 60 * k, y = H * .13f;
        const float ch = (h.toastSub.empty() ? 62 : 82) * k;
        n.rect(x - 92 * k, y - 6 * k, tw + 112 * k, ch, 0, kInk, a * .45f);
        n.rect(x + tw + 16 * k, y - 6 * k, 4 * k, ch, 0, kAccent, a);
        n.image(h.toastIcon.c_str(), x - 82 * k, y - 6 * k + (ch - 62 * k) / 2, 62 * k, 62 * k, a);
        n.text(h.toast, x, y, 40 * k, 0, kWhite, a);
        if (!h.toastSub.empty()) n.text(h.toastSub, x, y + 42 * k, 28 * k, 0, kGrey, a);
    }
    const float base = h.fight ? H - 190 * k : H * .885f;
    if (now < h.lineEnd && !h.nLine) {
        const float size = 36 * k, a = std::min(1.f, static_cast<float>(h.lineEnd - now) / 250.f);
        const std::string who = h.who + ":";
        const float ww = n.width(who, size) + 10 * k, x = cx - (ww + n.width(h.line, size)) / 2;
        n.text(who, x, base, size, 0, kAccent, a);
        n.text(h.line, x + ww, base, size, 0, kWhite, a);
    }
    if (!h.betLine.empty()) n.text(h.betLine, cx, base - 52 * k, 42 * k, 1, {1.f, .80f, .30f}, 1);
    // "E  Next fight     Q  Leave" -> buttons with their words
    if (!h.prompt.empty() && !h.nPrompt) {
        const float size = 40 * k, s = 54 * k, gap = 16 * k, between = 44 * k, y = base + 50 * k, small = 23 * k;
        const bool pad = g_keys.pad;
        std::vector<std::pair<char, std::string>> parts;
        for (size_t i = 0; i < h.prompt.size();) {
            size_t e = h.prompt.find("     ", i); if (e == std::string::npos) e = h.prompt.size();
            const std::string one = h.prompt.substr(i, e - i);
            if (one.size() > 3 && one.compare(1, 2, "  ") == 0) parts.push_back({one[0], one.substr(3)}); else parts.push_back({0, one});
            i = e + 5;
        }
        const auto how = [&](char key) { return key == 'E' ? (pad ? std::string("D-PAD RIGHT") : std::string("PRESS E")) : (pad ? std::string("D-PAD LEFT") : std::string("PRESS Q")); };
        const auto wide = [&](char key, const std::string& words) { return key ? std::max(n.width(words, size), n.width(how(key), small)) : n.width(words, size); };
        float w = -between;
        for (const auto& [key, words] : parts) w += (key ? s + gap : 0) + wide(key, words) + between;
        float x = cx - w / 2;
        n.rect(x - 24 * k, y - 14 * k, w + 48 * k, s + 28 * k, 0, kInk, .84f);
        n.rect(x - 24 * k, y + s + 11 * k, w + 48 * k, 3 * k, 0, kAccent, 1);
        for (const auto& [key, words] : parts) {
            const float ww = wide(key, words);
            if (key) {
                x += n.button(key, pad, x, y, s) + gap;
                n.text(how(key), x, y - 4 * k, small, 0, kAccent, 1);
                n.text(words, x, y + 15 * k, size, 0, kWhite, 1);
            } else n.text(words, x, y + 6 * k, size, 0, kWhite, 1);
            x += ww + between;
        }
    } else if (h.prompt.empty() && !h.info.empty() && !h.nInfo) n.text(h.info, cx, base + 50 * k, 34 * k, 1, kWhite, 1);
}

int pngWidth(const fs::path& p) {
    std::ifstream f(p, std::ios::binary); unsigned char b[24]{};
    if (!f.read(reinterpret_cast<char*>(b), 24) || b[1] != 'P') return 0;
    return b[16] << 24 | b[17] << 16 | b[18] << 8 | b[19];
}
bool g_started = false;
}  // namespace

extern "C" {
bool cage_init(const pengvin_host_api_t* h) {
    if (!h || h->abi_version != PENGVIN_MOD_ABI_VERSION || h->size < offsetof(pengvin_host_api_t, draw2d)) return false;
    ffr::set_host(h);
    g_data = ffr::data_dir(); g_dir = ffr::mod_dir() + "/CageNights";
    std::error_code ec; fs::create_directories(g_data, ec);
    g_logFile = std::fopen((g_data + "/cage-nights.log").c_str(), "w");
    g_venues = parseVenues(slurp(g_dir + "/venues.txt"));
    parseFences(slurp(g_dir + "/fences.txt"), g_venues);
    g_men = parseNames(slurp(g_dir + "/opponents_m.txt"));
    g_women = parseNames(slurp(g_dir + "/opponents_f.txt"));
    g_crowdModels = parseNames(slurp(g_dir + "/crowd.txt"));
    g_career = readCareer(slurp(g_data + "/record.ini"));
    g_foughtNight = -1;
    g_rng.s ^= static_cast<uint64_t>(std::time(nullptr)) * 0x2545F4914F6CDD1Dull; if (!g_rng.s) g_rng.s = 1;
    for (const auto& e : fs::directory_iterator(g_dir + "/ui/glyphs", ec)) if (const int w = pngWidth(e.path()); w > 0) g_glyph[e.path().filename().string()] = w;
    makeSounds();
    logf("Cage Nights 0.6.1: %zu venues, %zu/%zu opponents, %zu crowd models, %zu glyphs, title 0x%08X, record %d-%d", g_venues.size(), g_men.size(), g_women.size(),
         g_crowdModels.size(), g_glyph.size(), h->title_timestamp, g_career.wins, g_career.losses);
    return !g_venues.empty() && !g_men.empty();
}
void cage_tick(bool ready) {
    if (g_started || !ready || ffr::g_shutting_down) return;
    const auto* h = ffr::host();
    g_started = true;
    if (h->title_timestamp != ffr::spawner::kBuild1021) { logf("unknown game version, staying off"); return; }
    const uint64_t f = h->fibers.spawn ? h->fibers.spawn(h->fibers.ctx, reinterpret_cast<pengvin_fiber_fn>(fiberMain), 0) : 0;
    ffr::g_patrol_fiber = f;
    if (f) everyFrameOn();
    logf(f ? "fiber started" : "the host refused the script fiber");
}
void cage_overlay(const pengvin_overlay_t* o) { if (o && S.enabled) draw(o); }
// Any thread: may the game book this in the criminal profile?
bool cage_booked(uint32_t event, float amount) {
    const uint64_t until = g_unbooked.load();
    if (!until || !S.cleanSheet || ffr::g_shutting_down || (until != ~0ull && ffr::now_ms() > until)) return true;
    if (++g_unbookedN <= 40) logf("criminal profile: not booked: event %08X, amount %.2f", event, static_cast<double>(amount));
    return false;
}
int64_t cage_pay_ask() { int one = 1; return g_payState.compare_exchange_strong(one, 4) ? g_payAsk.load() : 0; }
void cage_pay_done(bool ok, int64_t paid) { g_paid = paid; g_payState = ok ? 2 : 3; }
void cage_cash(int64_t cash) { g_cash = cash; }
void cage_set(uint32_t what, int v) {
    switch (what) {
        case 0: S.enabled = v != 0; break;
        case 1: S.anyHour = v != 0; break;
        case 2: S.koCam = v != 0; break;
        case 3: S.hitStop = v != 0; break;
        case 10: S.undercard = v != 0; break;
        case 11: S.limp = v != 0; break;
        case 12: S.walls = v != 0; break;
        case 15: S.scaling = v != 0; break;
        case 16: S.betting = v != 0; break;
        case 17: S.referee = v != 0; break;
        case 18: S.walkIn = v != 0; break;
        case 19: S.survival = v != 0; break;
        case 20: S.aggression = std::clamp(v, 30, 300); break;
        case 21: S.heavy = std::clamp(v, 50, 200); break;
        case 23: S.difficulty = std::clamp(v, 1, 100); break;
        case 24: S.opponents = std::clamp(v, 0, 2); break;
        case 25: S.logo = v != 0; break;
        case 27: S.badge = v; break;
        case 32: g_logOn = v != 0; break;
        case 31: S.crowdNoise = v != 0; break;
        case 30: S.gamePrompts = v != 0; break;
        case 29: S.gameUi = v != 0; break;
        case 28: S.cleanSheet = v != 0; break;
        case 26: S.noWeapons = v != 0; break;
        case 22: S.maxBet = std::clamp(v, 100, 100000); break;
        case 14: S.pin = std::clamp(v, 1, 9); break;
        case 13: S.music = std::clamp(v, 0, 100); break;
        case 4: S.crowd = std::clamp(v, 0, 60); break;
        case 5: S.fights = std::clamp(v, 0, 6); break;
        case 6: S.tough = std::clamp(v, 30, 300); break;
        case 7: S.damage = std::clamp(v, 10, 300); break;
        case 8: S.volume = std::clamp(v, 0, 100); break;
        case 9: S.hudScale = std::clamp(v, 50, 160); break;
        default: break;
    }
}
void cage_shutdown() {
    const auto* h = ffr::host();
    everyFrameOff();
    ffr::g_shutting_down = true;
    if (const uint64_t f = ffr::g_patrol_fiber.exchange(0); f && h && h->fibers.cancel) h->fibers.cancel(h->fibers.ctx, f);
    if (ffr::on_script_thread()) { try { guiOff(); guiProven(true); restoreWorld(); if (g_limp) { S.limp = false; limp(0); } removeBlips(); logoOff(); clearScene(); } catch (...) {} }
    saveCareer();
    logf("bye");
    std::lock_guard<std::mutex> l(g_logMx);
    if (g_logFile) { std::fclose(g_logFile); g_logFile = nullptr; }
}
}
