// SPDX-License-Identifier: GPL-3.0-or-later
// Pure rules of the cage: no game calls in here, so everything can be tested outside the game.
// Values: gas, guard, hit caps, ranks, purses.
#pragma once
#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <map>
#include <sstream>
#include <string>
#include <vector>

namespace fc {

// ---- hashes ----
inline uint32_t joaat(const std::string& s) {
    uint32_t h = 0;
    for (char ch : s) {
        h += static_cast<uint8_t>(std::tolower(static_cast<unsigned char>(ch)));
        h += h << 10; h ^= h >> 6;
    }
    h += h << 3; h ^= h >> 11; h += h << 15;
    return h;
}
inline uint64_t rotl64(uint64_t x, int r) { return (x << r) | (x >> (64 - r)); }
inline uint64_t fmix64(uint64_t k) {
    k ^= k >> 33; k *= 0xff51afd7ed558ccdULL; k ^= k >> 33; k *= 0xc4ceb9fe1a85ec53ULL; k ^= k >> 33;
    return k;
}
// 64-bit model key: low half of MurmurHash3_x64_128 over the lower-case name.
inline uint64_t modelKey(const std::string& name) {
    if (name.size() > 2 && name[0] == '0' && (name[1] == 'x' || name[1] == 'X'))
        return std::strtoull(name.c_str() + 2, nullptr, 16);
    std::string s = name;
    for (char& c : s) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    const uint64_t c1 = 0x87c37b91114253d5ULL, c2 = 0x4cf5ad432745937fULL;
    uint64_t h1 = 0, h2 = 0;
    const size_t len = s.size(), blocks = len / 16;
    for (size_t i = 0; i < blocks; ++i) {
        uint64_t k1, k2;
        std::memcpy(&k1, s.data() + i * 16, 8);
        std::memcpy(&k2, s.data() + i * 16 + 8, 8);
        k1 *= c1; k1 = rotl64(k1, 31); k1 *= c2; h1 ^= k1;
        h1 = rotl64(h1, 27); h1 += h2; h1 = h1 * 5 + 0x52dce729;
        k2 *= c2; k2 = rotl64(k2, 33); k2 *= c1; h2 ^= k2;
        h2 = rotl64(h2, 31); h2 += h1; h2 = h2 * 5 + 0x38495ab5;
    }
    uint8_t t[16]{};
    const size_t rest = len & 15;
    std::memcpy(t, s.data() + blocks * 16, rest);
    uint64_t k1, k2;
    std::memcpy(&k1, t, 8);
    std::memcpy(&k2, t + 8, 8);
    if (rest > 8) { k2 *= c2; k2 = rotl64(k2, 33); k2 *= c1; h2 ^= k2; }
    if (rest > 0) { k1 *= c1; k1 = rotl64(k1, 31); k1 *= c2; h1 ^= k1; }
    h1 ^= len; h2 ^= len;
    h1 += h2; h2 += h1;
    h1 = fmix64(h1); h2 = fmix64(h2);
    return h1 + h2;
}

struct Rng {
    uint64_t s = 0x9E3779B97F4A7C15ULL;
    uint32_t next() {
        s ^= s << 13; s ^= s >> 7; s ^= s << 17;
        return static_cast<uint32_t>(s >> 16);
    }
    uint32_t below(uint32_t n) { return n ? next() % n : 0; }
    bool chance(uint32_t pct) { return below(100) < pct; }
};

// ---- data files ----
struct V3 { float x = 0, y = 0, z = 0; };
struct Person { std::string model, name; V3 pos; float heading = 0; };
struct Placed { std::string model; V3 pos; float yaw = 0; bool hasYaw = false; };
struct Venue {
    std::string name;
    V3 pos;
    float radius = 3.5f;
    Placed cage; bool hasCage = false;
    bool ownCage = false;  // eight sides of the game's chain-link, put up by the mod
    std::vector<Person> hosts, extras, doctors;
    std::vector<V3> ring, lights, speakers;
    std::vector<Placed> cars, props;
    std::vector<V3> fence;
    int door = -1;
    std::vector<int> doors;  // the sides that stay open
    float walls = 0;
    int crowd = 0;
    // Farthest the fighters can stand from the middle.
    float reach() const {
        float r = radius;
        const auto& poly = fence.empty() ? ring : fence;
        for (const auto& p : poly) r = std::max(r, std::hypot(p.x - pos.x, p.y - pos.y));
        return r;
    }
};
// On the right side of the fence (or the ropes): inside the corners, whatever shape the place has.
inline bool insideFence(const Venue& v, const V3& p) {
    const auto& c = v.fence.size() >= 3 ? v.fence : v.ring;
    if (c.size() < 3) return std::hypot(p.x - v.pos.x, p.y - v.pos.y) <= v.radius;
    bool in = false;
    for (size_t i = 0, j = c.size() - 1; i < c.size(); j = i++)
        if ((c[i].y > p.y) != (c[j].y > p.y) && p.x < (c[j].x - c[i].x) * (p.y - c[i].y) / (c[j].y - c[i].y) + c[i].x) in = !in;
    return in;
}
// Where somebody is put back in: near the middle, on the side away from the other one, and never outside.
inline V3 backInside(const Venue& v, const V3& other) {
    V3 best = v.pos; float far = -1;
    for (int i = 0; i < 12; ++i) {
        const float a = static_cast<float>(i) * 0.5236f;
        const V3 q{v.pos.x + 1.3f * std::cos(a), v.pos.y + 1.3f * std::sin(a), v.pos.z};
        const float d = std::hypot(q.x - other.x, q.y - other.y);
        if (insideFence(v, q) && d > far) { far = d; best = q; }
    }
    return best;
}
inline std::string trim(const std::string& s) {
    const size_t a = s.find_first_not_of(" \t\r\n");
    if (a == std::string::npos) return {};
    return s.substr(a, s.find_last_not_of(" \t\r\n") - a + 1);
}
inline std::vector<std::string> split(const std::string& s, char sep) {
    std::vector<std::string> out; std::string cur; std::stringstream ss(s);
    while (std::getline(ss, cur, sep)) out.push_back(trim(cur));
    return out;
}
inline float num(const std::vector<std::string>& f, size_t i) {
    return i < f.size() ? std::strtof(f[i].c_str(), nullptr) : 0.f;
}
inline Venue* findVenue(std::vector<Venue>& v, const std::string& n) {
    for (auto& x : v) if (x.name == n) return &x;
    return nullptr;
}
inline std::vector<Venue> parseVenues(const std::string& text) {
    std::vector<Venue> out;
    std::stringstream ss(text); std::string line;
    while (std::getline(ss, line)) {
        line = trim(line);
        if (line.empty() || line[0] == '#') continue;
        const auto f = split(line, '|');
        if (line[0] != '@') {
            if (f.size() < 5) continue;
            Venue v; v.name = f[0]; v.pos = {num(f, 1), num(f, 2), num(f, 3)}; v.radius = num(f, 4);
            if (f.size() >= 9) {
                v.hasCage = true;
                v.cage = {f[5], {num(f, 6), num(f, 7), num(f, 8)}, num(f, 9), true};
            }
            out.push_back(v);
            continue;
        }
        Venue* v = f.size() > 1 ? findVenue(out, f[1]) : nullptr;
        if (!v) continue;
        const std::string& k = f[0];
        if ((k == "@host" || k == "@extra" || k == "@doctor") && f.size() >= 8) {
            Person p{f[2], f[3], {num(f, 4), num(f, 5), num(f, 6)}, num(f, 7)};
            (k == "@host" ? v->hosts : k == "@extra" ? v->extras : v->doctors).push_back(p);
        } else if (k == "@ring") {
            for (size_t i = 2; i < f.size(); ++i) {
                const auto c = split(f[i], ',');
                v->ring.push_back({num(c, 0), num(c, 1), num(c, 2)});
            }
        } else if (k == "@light" && f.size() >= 5) v->lights.push_back({num(f, 2), num(f, 3), num(f, 4)});
        else if ((k == "@music" || k == "@speaker") && f.size() >= 5) v->speakers.push_back({num(f, 2), num(f, 3), num(f, 4)});
        else if (k == "@octagon" && f.size() >= 4) {  // @octagon | venue | post radius | way the door looks (degrees)
            v->ownCage = true;
            const float r = num(f, 2), turn = num(f, 3) * 0.0174533f - 0.3926991f;
            for (int i = 0; i < 8; ++i) {
                const float w = turn + 0.7853982f * static_cast<float>(i);
                v->fence.push_back({v->pos.x + r * std::cos(w), v->pos.y + r * std::sin(w), v->pos.z});
            }
            v->door = 0; v->doors = {0};
        }
        else if (k == "@walls") v->walls = num(f, 2);
        else if (k == "@crowd") v->crowd = static_cast<int>(num(f, 2));
        else if ((k == "@car" || k == "@prop") && f.size() >= 6)
            (k == "@car" ? v->cars : v->props).push_back({f[2], {num(f, 3), num(f, 4), num(f, 5)}, num(f, 6), f.size() > 6});
    }
    return out;
}
inline void parseFences(const std::string& text, std::vector<Venue>& venues) {
    std::stringstream ss(text); std::string line;
    while (std::getline(ss, line)) {
        line = trim(line);
        if (line.empty() || line[0] == '#') continue;
        const auto f = split(line, '|');
        Venue* v = findVenue(venues, f[0]);
        if (!v) continue;
        v->fence.clear(); v->doors.clear();
        for (size_t i = 1; i < f.size(); ++i) {
            const auto c = split(f[i], ',');
            if (c.size() < 2) continue;
            v->fence.push_back({num(c, 0), num(c, 1), v->pos.z});
            if (f[i].find("door") != std::string::npos) { v->door = static_cast<int>(v->fence.size()) - 1; v->doors.push_back(v->door); }
        }
    }
}
inline std::vector<std::string> parseNames(const std::string& text) {
    std::vector<std::string> out; std::stringstream ss(text); std::string line;
    while (std::getline(ss, line)) {
        line = trim(line);
        if (!line.empty() && line[0] != '#') out.push_back(line);
    }
    return out;
}

// ---- directions: heading 0 looks along +y, radians, counter-clockwise ----
inline float headingTo(const V3& from, const V3& to) { return std::atan2(-(to.x - from.x), to.y - from.y); }
inline float dist2d(const V3& a, const V3& b) { return std::hypot(a.x - b.x, a.y - b.y); }

// ---- names ----
constexpr const char* kWomen[] = {"Odessa","Priya","Marisol","Frankie","Inga","Yolanda","Sunny","Greta","Paloma","Roxanne","Teodora","Blythe"};
constexpr const char* kMen[] = {"Cliff","Osvaldo","Terrence","Wendell","Ignacio","Bo","Leopold","Curtis","Yuri","Emeka","Gus","Rafferty","Stellan","Omar","Clyde","Fabian"};
inline bool womansName(const std::string& n) { for (const char* w : kWomen) if (n.rfind(std::string(w) + " ", 0) == 0) return true; return false; }
inline bool knownName(const std::string& n) { if (womansName(n)) return true; for (const char* m : kMen) if (n.rfind(std::string(m) + " ", 0) == 0) return true; return false; }

// ---- career ----
struct Career {
    int wins = 0, losses = 0, kos = 0, streak = 0, best = 0;
    int season = 1, night = 1, injury = 0, champion = 0;
    int seasonWins = 0, seasonLosses = 0;
    int64_t owed = 0, earned = 0;
    int lastNight = -1;
    int64_t stake = 0;      // on the table right now: given back if the game goes away meanwhile
    int survival = 0;       // most survival rounds cleared
    int hardcore = 0;       // the same, hardcore
    std::string rival;
};
inline std::string writeCareer(const Career& c) {
    std::ostringstream o;
    o << "wins=" << c.wins << "\nlosses=" << c.losses << "\nkos=" << c.kos << "\nstreak=" << c.streak
      << "\nbest=" << c.best << "\nseason=" << c.season << "\nnight=" << c.night << "\ninjury=" << c.injury
      << "\nchampion=" << c.champion << "\nseason_wins=" << c.seasonWins << "\nseason_losses=" << c.seasonLosses
      << "\nowed=" << c.owed << "\nearned=" << c.earned << "\nlast_night=" << c.lastNight
      << "\nstake=" << c.stake << "\nsurvival=" << c.survival << "\nhardcore=" << c.hardcore
      << "\nrival=" << c.rival << "\n";
    return o.str();
}
inline Career readCareer(const std::string& text) {
    std::map<std::string, std::string> m; std::stringstream ss(text); std::string l;
    while (std::getline(ss, l)) {
        const size_t e = l.find('=');
        if (e != std::string::npos) m[trim(l.substr(0, e))] = trim(l.substr(e + 1));
    }
    Career c;
    auto i = [&](const char* k, int d) { return m.count(k) ? std::atoi(m[k].c_str()) : d; };
    c.wins = std::max(0, i("wins", 0)); c.losses = std::max(0, i("losses", 0)); c.kos = i("kos", 0);
    c.streak = i("streak", 0); c.best = i("best", 0); c.season = std::max(1, i("season", 1));
    c.night = std::clamp(i("night", 1), 1, 7); c.injury = std::clamp(i("injury", 0), 0, 2);
    c.champion = i("champion", 0) != 0; c.seasonWins = i("season_wins", 0); c.seasonLosses = i("season_losses", 0);
    c.owed = m.count("owed") ? std::max<int64_t>(0, std::atoll(m["owed"].c_str())) : 0;
    c.earned = m.count("earned") ? std::atoll(m["earned"].c_str()) : 0;
    if (m.count("stake")) c.owed += std::max<int64_t>(0, std::atoll(m["stake"].c_str()));
    c.survival = std::clamp(i("survival", 0), 0, 6); c.hardcore = std::clamp(i("hardcore", 0), 0, 9999);
    c.lastNight = i("last_night", -1); c.rival = knownName(m["rival"]) ? m["rival"] : "";  // a name from an older version is let go
    return c;
}
inline int rankOf(int wins) { return wins >= 30 ? 4 : wins >= 18 ? 3 : wins >= 10 ? 2 : wins >= 4 ? 1 : 0; }
inline const char* rankName(int r) {
    static const char* n[] = {"WALK-IN", "SLUGGER", "REGULAR", "TOP DRAW", "CAGE BOSS"};
    return n[std::clamp(r, 0, 4)];
}
// How hard the opponents hit, by rank.
inline float hurtFactor(int rank) {
    static const float f[] = {1.4f, 1.5f, 1.6f, 1.7f, 1.8f};
    return f[std::clamp(rank, 0, 4)];
}

// The same, steeper, when opponents grow with your rank.
struct Hardness { float hurt; int toughPct; uint64_t idleMs; float wind; int guardPlus; };
inline Hardness hardness(int rank, bool scaling, int aggressionPct) {
    static const float hurt[] = {1.45f, 1.62f, 1.8f, 2.05f, 2.3f};
    static const int idle[] = {3600, 3100, 2650, 2200, 1800};
    const int r = scaling ? std::clamp(rank, 0, 4) : 0;
    const float a = static_cast<float>(std::clamp(aggressionPct, 30, 300)) / 100.f;
    return {hurt[r], 100 + 7 * r, static_cast<uint64_t>(std::clamp(static_cast<float>(idle[r]) / a, 700.f, 12000.f)), std::clamp(1.f / ((1.f + 0.12f * static_cast<float>(r)) * a), 0.25f, 3.f), 4 * r};
}
// One dial, 1..100: how often and how hard they hit you first, how much they take second. 50 = as it was meant to be, 100 = can't be beaten.
struct Level { float hurt; int toughPct; uint64_t attackMs; float wind; int guardPlus; bool iron; };
inline Level levelOf(int dial) {
    const int d = std::clamp(dial, 1, 100);
    const float low = static_cast<float>(d) / 50.f, high = static_cast<float>(d - 50) / 50.f;
    if (d <= 50) return {0.4f + 0.6f * low, static_cast<int>(60.f + 40.f * low), static_cast<uint64_t>(4500.f - 2800.f * low), 1.6f - 0.6f * low, 0, false};
    return {1.f + 1.6f * high, static_cast<int>(100.f + 90.f * high), static_cast<uint64_t>(1700.f - 1250.f * high), 1.f - 0.75f * high, static_cast<int>(-14.f * high), d == 100};
}
// Time between two punches he is sent into.
inline uint64_t attackEvery(const Level& l, int rank, bool scaling, int aggressionPct) {
    const float r = scaling ? static_cast<float>(std::clamp(rank, 0, 4)) : 0.f, a = static_cast<float>(std::clamp(aggressionPct, 30, 300)) / 100.f;
    return static_cast<uint64_t>(std::clamp(static_cast<float>(l.attackMs) * (1.f - 0.07f * r) / a, 350.f, 9000.f));
}
// What a punch counts for. raw = what the game took (another mod may have given a part back already).
enum class Punch { None, Light, Solid, Heavy };
struct Weighed { int dmg = 0; Punch kind = Punch::None; };
inline Weighed weigh(int raw, int heavyPct) {
    if (raw <= 0) return {};
    if (raw < 12) return {9, Punch::Light};
    if (raw < 35) return {raw * 6 / 5, Punch::Solid};
    return {std::max(42, raw * 3 / 2 * std::clamp(heavyPct, 50, 200) / 100), Punch::Heavy};
}

// ---- the card ----
struct Fighter { std::string name, model; int style = 0; bool rival = false; };
struct Bout { Fighter who; bool female = false; std::string record; bool main = false, title = false; int afterHours = 0; int hp = 0; uint32_t weapon = 0; int dial = 0; float punch = 1.f; int round = 0, inRound = 0; };
inline std::string makeRecord(Rng& r, int rank) { return std::to_string(2 + rank * 3 + static_cast<int>(r.below(6))) + " - " + std::to_string(r.below(static_cast<uint32_t>(6 - std::min(rank, 4)))); }
inline std::string money(int64_t v) {
    std::string s = std::to_string(v < 0 ? -v : v);
    for (int i = static_cast<int>(s.size()) - 3; i > 0; i -= 3) s.insert(static_cast<size_t>(i), ",");
    return (v < 0 ? "-$" : "$") + s;
}
inline int64_t purse(int rank, const Bout& b) {
    static const int64_t base[] = {300, 420, 560, 700, 900};
    int64_t p = base[std::clamp(rank, 0, 4)];
    if (b.who.rival) p = p * 5 / 4;
    p >>= std::min(b.afterHours, 4);
    if (b.title) return p * 2;
    if (b.main) return p + p / 2;
    return p;
}
inline int64_t quickBonus(int64_t p, double seconds) { return seconds < 40.0 ? p / 5 : 0; }
inline int64_t showMoney(int64_t p) { return std::max<int64_t>(40, p / 4); }

inline std::string makeName(Rng& r, bool female) {
    static const char* nick[] = {"Low Tide","Forklift","Snapper","Night Shift","Mosquito","Overtime","Hurricane","Tow Truck","Gator Bait","Speed Bump","Cannonball","Last Call","Sandbag","Swamp Fox","Diesel","Potluck"};
    static const char* last[] = {"Okafor","Lindqvist","Barrow","Quintero","Haskell","Marchetti","Dupree","Novak","Salcedo","Whitlock","Fontaine","Tran"};
    const std::string first = female ? kWomen[r.below(12)] : kMen[r.below(16)];
    const std::string n = nick[r.below(16)];
    return first + " \"" + n + "\" " + last[r.below(12)];
}
inline std::string shortName(const std::string& n) {
    const size_t q = n.find(" \"");
    return q == std::string::npos ? n : n.substr(0, q);
}
inline Bout makeBout(Rng& r, const std::vector<std::string>& models, bool female, std::string& lastModel) {
    Bout b;
    b.female = female;
    b.who.name = makeName(r, female);
    b.who.style = static_cast<int>(r.below(3));
    for (int i = 0; i < 6 && !models.empty(); ++i) {
        b.who.model = models[r.below(static_cast<uint32_t>(models.size()))];
        if (b.who.model != lastModel) break;
    }
    lastModel = b.who.model;
    return b;
}
// Who may come: 0 both, 1 men, 2 women.
struct Pools { const std::vector<std::string>& men; const std::vector<std::string>& women; int mode = 0; };
inline Bout makeMixed(Rng& r, const Pools& p, std::string& last, int forced = 0) {
    const int m = forced ? forced : p.mode;
    bool f = m == 2 || (m == 0 && r.chance(40));
    if (p.women.empty()) f = false; else if (p.men.empty()) f = true;
    return makeBout(r, f ? p.women : p.men, f, last);
}
inline std::vector<Bout> makeCard(Rng& r, const Career& c, const Pools& pools, int wanted) {
    const int rank = rankOf(c.wins);
    int n = wanted > 0 ? wanted : 3 + static_cast<int>(r.below(2)) + rank / 2;
    n = std::clamp(n, wanted > 0 ? 1 : 3, 6);
    std::vector<Bout> card; std::string last;
    // A night with both has both: the second one is never the same as the first.
    for (int i = 0; i < n; ++i) card.push_back(makeMixed(r, pools, last, pools.mode == 0 && i == 1 ? (card[0].female ? 1 : 2) : 0));
    auto rival = [&](Bout& b) {  // an old acquaintance keeps name and sex
        const bool f = womansName(c.rival);
        if (f != b.female && !(f ? pools.women : pools.men).empty()) { const Bout n2 = makeBout(r, f ? pools.women : pools.men, f, last); b.who.model = n2.who.model; b.female = f; }
        b.who.name = c.rival; b.who.rival = true;
    };
    for (Bout& b : card) b.record = makeRecord(r, rank);
    Bout& m = card.back();
    m.main = true;
    if (rank >= 3) {
        m.title = true;
        if (!c.champion) m.who.name = m.female ? "Roxanne \"High Water\" Dupree" : "Emeka \"Landfall\" Okafor";
    }
    if (!c.rival.empty() && !m.title) rival(m);
    else if (!c.rival.empty() && n > 1) rival(card[static_cast<size_t>(n - 2)]);
    return card;
}

// ---- bets ----
// Pays times the stake. Favourites pay little, somebody hurt against a champion a lot; easier settings pay less.
inline float betOdds(int rank, const Bout& b, int injury, int streak, int toughPct, int damagePct) {
    float o = 1.55f + (b.main ? 0.35f : 0.f) + (b.title ? 0.9f : 0.f) + (b.who.rival ? 0.3f : 0.f) + 0.45f * static_cast<float>(injury) + 0.06f * static_cast<float>(rank) - 0.05f * static_cast<float>(std::clamp(streak, 0, 6));
    o = 1.f + (o - 1.f) * std::clamp(static_cast<float>(toughPct + damagePct) / 200.f, 0.4f, 1.8f);
    return std::round(std::clamp(o, 1.15f, 4.f) * 20.f) / 20.f;
}
inline int64_t betPays(int64_t stake, float odds) { return static_cast<int64_t>(std::llround(static_cast<double>(stake) * std::round(static_cast<double>(odds) * 100.0) / 100.0)); }
inline std::string oddsText(float o) { char s[16]; std::snprintf(s, sizeof s, "%.2fx", static_cast<double>(o)); return s; }
// The stakes to choose from: the usual steps up to the limit, the limit itself, and what the last bet paid.
inline std::vector<int64_t> stakes(int64_t limit, int64_t ride) {
    std::vector<int64_t> s;
    for (int64_t v : {100, 250, 500, 1000, 2500, 5000, 10000, 25000, 50000, 100000}) if (v <= limit) s.push_back(v);
    if (s.empty() || s.back() != limit) s.push_back(limit);
    if (ride > 0) s.insert(s.begin(), ride);
    s.push_back(0);
    return s;
}
// Two others: odds from how strong they are, with the house's cut.
inline float sideOdds(float mine, float other) {
    const float a = std::pow(mine, 4.f), b = std::pow(other, 4.f), chance = a / (a + b);
    return std::round(std::clamp(0.92f / chance, 1.1f, 5.f) * 20.f) / 20.f;
}

// ---- survival: six rounds of three ----
constexpr int kSurvivalRounds = 6;
inline int64_t survivalPot(int cleared) { static const int64_t p[] = {0, 150, 400, 800, 1400, 2300, 4000}; return p[std::clamp(cleared, 0, 6)]; }
inline int survivalHp(int round, int in) { return 100 + 14 * round + 8 * in; }
// Bats from round three, knives from round five.
inline uint32_t survivalWeapon(int round, int in) { return round < 3 ? 0u : round < 5 ? (in >= 3 - (round - 2) ? 0x29E48687u : 0u) : in == 2 ? 0x4969611Cu : 0x29E48687u; }

// Hardcore: no last round. Every round they have a good fifth more health, hit harder and come faster.
inline int64_t hardcorePot(int cleared) {
    static const int64_t p[] = {0, 300, 700, 1300, 2200, 3500, 5500, 8500, 12500};
    return cleared <= 8 ? p[std::max(cleared, 0)] : 12500 + 5000ll * (std::min(cleared, 60) - 8);
}
inline int hardcoreHp(int round, int in) { return static_cast<int>(std::min(170.f * std::pow(1.22f, static_cast<float>(std::max(round, 1) - 1)) * (1.f + 0.08f * static_cast<float>(in)), 6000.f)); }
inline int hardcoreDial(int base, int round) { return std::clamp(std::max(base, 60) + 5 * (round - 1), 1, 99); }  // never the unbeatable one
inline float hardcorePunch(int round) { return std::min(1.f + 0.09f * static_cast<float>(round - 1), 3.f); }
inline uint32_t hardcoreWeapon(int round, int in) { return round < 4 ? 0u : round < 7 ? (in == 2 ? 0x29E48687u : 0u) : in == 2 ? 0x4969611Cu : in == 1 ? 0x29E48687u : 0u; }

// ---- hits ----
// No single hit decides a bout: a seventh at most, a heavy one a fifth. A throw the game counts huge (over a third) is worth a tenth.
inline int capHit(int total, int dmg, bool heavy = false) {
    if (heavy) return std::min(dmg, std::max(1, total / 5));
    if (dmg > total / 3) return std::max(1, total / 10);
    return std::min(dmg, std::max(1, total / 7));
}
enum class Hit { None, Hurt, Big, Down, Out };
struct Body {
    int total = 300, hp = 300, downs = 0;
    bool held = false;
    int lives = 2;  // down this often and it is over
    bool iron = false;  // never goes down
    float frac() const { return total > 0 ? std::clamp(static_cast<float>(hp) / total, 0.f, 1.f) : 0.f; }
    // gas = the puncher's stamina, 0..1: under half of it the punches land soft.
    Hit take(int dmg, float gas, bool heavy = false) {
        if (dmg <= 0 || hp <= 0) return Hit::None;
        int d = capHit(total, dmg, heavy);
        if (gas < 0.5f) d = std::max(1, d - static_cast<int>((0.5f - gas) * d));
        const int before = hp;
        hp -= d;
        if (iron) { hp = std::max(hp, std::max(1, total * 30 / 100)); return d * 100 >= total * 8 ? Hit::Big : Hit::Hurt; }
        if (!held && before >= total * 35 / 100 && hp < total * 5 / 100) { hp = total * 12 / 100; held = true; }
        if (hp <= 0) { hp = 0; ++downs; return downs >= lives ? Hit::Out : Hit::Down; }
        return d * 100 >= total * 8 ? Hit::Big : Hit::Hurt;
    }
    void getUp(int pct) { hp = std::max(1, total * pct / 100); }
};

// ---- how the opponent fights ----
enum Style { Brawler = 0, Boxer = 1, Scrapper = 2 };
struct AiOut {
    int movement = -1;       // SET_PED_COMBAT_MOVEMENT
    int guard = -1;          // 1 = guard up, 0 = guard down
    bool retask = false;     // send him in again
    bool desperate = false;  // turned desperate this tick
    bool gassed = false;     // ran out of gas this tick
};
struct Ai {
    int style = Brawler;
    float gas = 1.f, restUntil = 0.6f;
    float wind = 1.f;        // under 1: tires more slowly
    int guardPlus = 0;
    int state = 0;           // 0 pressing, 1 breathing, 2 backing off
    bool desperate = false, guarding = false;
    uint64_t stateEnd = 0, guardEnd = 0, guardNext = 0;
    void start(int s, uint64_t now) { *this = Ai{}; style = std::clamp(s, 0, 2); guardNext = now + 3500; }
    AiOut tick(uint64_t now, float dt, bool melee, bool down, int took, int landed, const Body& b, Rng& r) {
        static const float drain[] = {0.057f, 0.036f, 0.045f};
        static const uint32_t guardPct[] = {18, 42, 28};
        AiOut o;
        dt = std::min(dt, 0.5f);
        if (state == 1) {
            gas += dt * 0.2f;
            if (gas >= restUntil) stateEnd = std::min(stateEnd, now);
        } else if (state == 2) gas += dt * 0.09f;
        else if (melee) gas -= dt * drain[style] * wind * (desperate ? 0.6f : 1.f);
        else gas += dt * 0.05f;
        const bool heavy = took * 100 > b.total * 8;
        if (landed > 0) gas -= 0.03f;
        if (took > 0) gas -= heavy ? 0.04f : 0.01f;
        gas = std::clamp(gas, 0.f, 1.f);
        const float f = b.frac();
        if (!desperate && b.hp > 0 && f < 0.27f) { desperate = true; o.desperate = true; o.movement = 3; }
        if (down) return o;
        if (guarding) {
            if (now >= guardEnd) {
                guarding = false; o.guard = 0; o.movement = 3;
                guardNext = now + 3200 + r.below(3400);
            }
        } else if (!desperate && (now >= guardNext || (style == Boxer && heavy))) {
            guardNext = now + 4000;
            if (heavy || r.chance(guardPct[style] + static_cast<uint32_t>(guardPlus))) { guarding = true; guardEnd = now + 2200 + r.below(1700); o.guard = 1; }
        }
        if (state != 0) {
            if (now >= stateEnd) { state = 0; o.movement = (desperate || style != Boxer) ? 3 : 2; o.retask = true; }
        } else if (gas < 0.15f) {
            state = 1; restUntil = 0.55f + static_cast<float>(r.below(100)) * 0.002f;
            stateEnd = now + 1200; o.movement = 1; o.gassed = true;
        } else if (style == Boxer && f < 0.65f && took * 100 > b.total * 7 && r.chance(30)) {
            state = 2; stateEnd = now + 900; o.movement = 1;
        } else if (style == Scrapper && landed > 0 && r.chance(15)) {
            state = 2; stateEnd = now + 650; o.movement = 1;
        }
        return o;
    }
};

// ---- the invisible walls ----
struct Wall { V3 pos; float yaw = 0; };
// Boards along the fence, post to post; doors stay open. lo/hi = the board's own box, yaw in radians.
inline std::vector<Wall> wallPlan(const Venue& v, const V3& lo, const V3& hi) {
    std::vector<Wall> out;
    const auto& poly = v.fence.empty() ? v.ring : v.fence;
    if (poly.size() < 3) return out;
    const float lx = hi.x - lo.x, ly = hi.y - lo.y, len = std::max(lx, ly);
    if (len < 0.3f || hi.z - lo.z < 0.3f) return out;
    const V3 mid{(lo.x + hi.x) / 2, (lo.y + hi.y) / 2, 0};
    for (size_t i = 0; i < poly.size(); ++i) {
        const bool open = v.doors.empty() ? i + 1 == poly.size() : std::find(v.doors.begin(), v.doors.end(), static_cast<int>(i)) != v.doors.end();
        if (open) continue;
        const V3 &a = poly[i], &b = poly[(i + 1) % poly.size()];
        const float side = dist2d(a, b), dir = std::atan2(b.y - a.y, b.x - a.x);
        const float yaw = lx >= ly ? dir : dir - 1.5707963f, c = std::cos(yaw), s = std::sin(yaw);
        const int n = std::max(1, static_cast<int>(std::ceil(side / len - 0.08f)));
        for (int k = 0; k < n; ++k) {
            // the outer boards end at the posts, so nothing sticks out into a door
            const float half = std::min(len, side) / 2, first = half / side, last = 1.f - first;
            const float f = n == 1 ? 0.5f : first + (last - first) * static_cast<float>(k) / static_cast<float>(n - 1);
            const V3 at{a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f, a.z + (b.z - a.z) * f - lo.z};
            out.push_back({{at.x - (mid.x * c - mid.y * s), at.y - (mid.x * s + mid.y * c), at.z}, yaw});
        }
    }
    return out;
}

// ---- hurt after a lost bout ----
inline float limpStrength(int injury) { return injury <= 0 ? 0.f : injury == 1 ? 0.45f : 1.f; }
// Slept: the game's clock went on by hours between two looks at it.
inline bool slept(int64_t before, int64_t after) { const int64_t d = after - before; return d >= 180 || d < -1440; }

inline bool isNight(int hour) { return hour >= 22 || hour < 4; }
// The night a card belongs to: after midnight it is still last evening's.
inline int nightOf(int day, int hour) { return hour < 12 ? day * 2 - 1 : day * 2 + 1; }

}  // namespace fc
