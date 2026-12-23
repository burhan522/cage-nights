// The game's own display: button prompts, message cards, subtitles and the line for objectives. Included by
// cage_nights.cpp inside its namespace. How these parts of build 1.0.2.1 are called was worked out by the VISE project
// (MIT, letilav0), ViceNet and larp. Every function is compared byte by byte first, every call is guarded, and
// whatever the game does not take is drawn by the mod itself instead.

struct Site { uint32_t rva; uint8_t bytes[16]; };
bool sitesSame(const Site* s, size_t n) {
    uint8_t b[16];
    for (size_t i = 0; i < n; ++i) if (!ffr::mem_read(ffr::title_base() + s[i].rva, b, 16) || std::memcmp(b, s[i].bytes, 16)) return false;
    return true;
}

// The title's script text: an object whose fourth function gives the characters. It copies them during the call.
struct TextObject { const void* const* vtable; char text[256]; };
FFR_MSABI const char* textOf(const TextObject* o, uint32_t) { return o->text; }
FFR_MSABI const char* noText(const TextObject*, uint32_t) { return nullptr; }
template <class F> void withText(const std::string& s, F f) {
    static const void* const table[8] = {
        reinterpret_cast<const void*>(&noText), reinterpret_cast<const void*>(&noText), reinterpret_cast<const void*>(&noText), reinterpret_cast<const void*>(&textOf),
        reinterpret_cast<const void*>(&noText), reinterpret_cast<const void*>(&noText), reinterpret_cast<const void*>(&noText), reinterpret_cast<const void*>(&noText)};
    TextObject o{table, {}};
    std::snprintf(o.text, sizeof o.text, "%s", s.c_str());
    struct { uint64_t unused[3]; const TextObject* object; } value{{0, 0, 0}, &o};
    f(reinterpret_cast<uint64_t*>(&value));
}

// ---- pictures in the game's texture store
constexpr uint32_t kStore = 0xab42e88u;
constexpr Site kTextureSites[] = {
    {0x34beb0u, {0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x68}},
    {0x1d5a370u, {0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce, 0xe8, 0xb3, 0xbf, 0x04, 0x03, 0x48, 0x8d, 0x05}},
    {0x5c061f0u, {0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x89, 0xcf, 0x89, 0x54, 0x24, 0x24, 0x4c, 0x89}},
    {0x1d5a3e0u, {0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0xcf, 0x48}},
    {0x1d5a310u, {0x44, 0x8b, 0x91, 0x98, 0x00, 0x00, 0x00, 0x49, 0x89, 0xd0, 0x48, 0x89, 0xd0, 0x31, 0xd2, 0x4c}},
    {0x4f97130u, {0xba, 0x10, 0x00, 0x00, 0x00, 0xe9, 0x36, 0x50, 0xe0, 0xff, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc}},
    {0x4fb0380u, {0x56, 0x48, 0x83, 0xec, 0x20, 0x66, 0xb8, 0xff, 0xff, 0x66, 0xf0, 0x0f, 0xc1, 0x41, 0x46, 0x0f}},
};
bool textureCodeSame() {
    uint64_t vt = 0;
    return ffr::mem_read(ffr::title_base() + kStore, &vt, 8) && vt == ffr::title_base() + 0x61cf7c0u && sitesSame(kTextureSites, std::size(kTextureSites));
}
bool pictureStored(uint64_t dict) {
    bool yes = false;
    const uint64_t base = ffr::title_base();
    ffr::run_guarded([&] { yes = reinterpret_cast<bool (FFR_MSABI*)(uint64_t, uint64_t)>(base + 0x1d5a310u)(base + kStore, dict); });
    return yes;
}
// Puts a square picture (RGBA) into the store as a dictionary of its own. False: not possible, and why is in the log.
bool storePicture(uint64_t dictKey, uint32_t texKey, const std::vector<uint8_t>& px, uint16_t side) {
    if (pictureStored(dictKey)) return true;
    const uint64_t base = ffr::title_base(), store = base + kStore;
    const char* stage = "texture";
    bool ok = false;
    const bool ran = ffr::run_guarded([&] {
        alignas(16) uint8_t desc[16]{}, data[0x28]{}, third[0x30]{};
        const uint32_t fmt = 0x1c010001u; const uint64_t at = reinterpret_cast<uint64_t>(px.data()), size = px.size();
        std::memcpy(desc, &side, 2); std::memcpy(desc + 2, &side, 2); std::memcpy(desc + 4, &fmt, 4); desc[8] = 0xff; desc[10] = 1;
        std::memcpy(data, &at, 8); std::memcpy(data + 8, &size, 8);
        const uint64_t tex = reinterpret_cast<uint64_t (FFR_MSABI*)(uint64_t, void*, uint64_t, uint64_t, void*, uint64_t, uint64_t, void*, uint64_t, uint64_t)>(base + 0x34beb0u)(0, desc, 0, 2, data, 8, 0, third, 0, 0);
        if (!tex) return;
        auto dropTex = [&] { reinterpret_cast<void (FFR_MSABI*)(uint64_t)>(base + 0x4fb0380u)(tex); };
        stage = "dictionary";
        const uint64_t dict = reinterpret_cast<uint64_t (FFR_MSABI*)(uint64_t)>(base + 0x4f97130u)(0x40);
        if (!dict) { dropTex(); return; }
        reinterpret_cast<uint64_t (FFR_MSABI*)(uint64_t)>(base + 0x1d5a370u)(dict);
        stage = "entry";
        if (!reinterpret_cast<bool (FFR_MSABI*)(uint64_t, uint32_t, uint64_t)>(base + 0x5c061f0u)(dict, texKey, tex)) { dropTex(); return; }
        stage = "store";
        uint32_t slot = 0x3fffffu; uint64_t s = store;
        reinterpret_cast<void* (FFR_MSABI*)(uint64_t*, uint32_t*, uint64_t, uint64_t)>(base + 0x1d5a3e0u)(&s, &slot, dictKey, dict);
        ok = slot != 0x3fffffu;
    });
    if (!ran || !ok) logf("picture: stopped at the %s%s", stage, ran ? "" : " (fault caught)");
    return ran && ok && pictureStored(dictKey);
}

// ---- the four parts
constexpr Site kCardSites[] = {
    {0x1ca1cd0u, {0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38, 0x4c, 0x89, 0xc6, 0x45, 0x8b, 0x40, 0x34, 0x89}},
    {0xc1b970u, {0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0xce, 0x48, 0x89, 0xd1, 0xba, 0xff, 0xff, 0xff}},
    {0x237f0e0u, {0x56, 0x48, 0x83, 0xec, 0x20, 0xba, 0x0c, 0x00, 0x00, 0x00, 0x48, 0x89, 0xce, 0xe8, 0x4e, 0xc1}},
    {0x1390610u, {0x48, 0x8b, 0x05, 0x99, 0x43, 0xa9, 0x08, 0xc3, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc}},
    {0x4f97130u, {0xba, 0x10, 0x00, 0x00, 0x00, 0xe9, 0x36, 0x50, 0xe0, 0xff, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc}},
};
constexpr Site kLockSites[] = {
    {0x4b40u, {0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x8b, 0x69, 0x1c, 0x48}},
    {0x4d9dab0u, {0x48, 0x8b, 0x01, 0xff, 0x49, 0x10, 0x75, 0x2a, 0x49, 0xb8, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff}},
};
constexpr Site kPromptSites[] = {{0x29e8d30u, {0x56, 0x48, 0x83, 0xec, 0x20, 0xe8, 0x36, 0x38, 0xed, 0xfd, 0x48, 0x85, 0xc0, 0x74, 0x1b, 0x4c}}, {0x508d30u, {0x48, 0x85, 0xc9, 0x74, 0x12, 0x4d, 0x85, 0xc0, 0x75, 0x05, 0xe9, 0x81, 0x01, 0x00, 0x00, 0x4c}}};
constexpr Site kSubtitleSites[] = {
    {0x116f102u, {0x48, 0x8b, 0x0d, 0x97, 0xfb, 0xa0, 0x09, 0x8b, 0x50, 0x10, 0xe8, 0x1f, 0x00, 0x00, 0x00, 0xff}},
    {0x2a91b50u, {0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x8b, 0xac, 0x24, 0x88}},
    {0x1419460u, {0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0xd6, 0x45, 0x84, 0xc0, 0x74, 0x0e, 0x48, 0x89}},
    {0x116f130u, {0x8b, 0x41, 0x6c, 0x44, 0x8b, 0x49, 0x68, 0x44, 0x39, 0xc8, 0x74, 0x1c, 0x44, 0x8d, 0x50, 0x01}},
};
constexpr uint32_t kUiLock = 0xaad44e0u;

// The calls themselves, apart from what decides when to make them.
struct GuiCalls {
    int (*card)(const std::string& title, const std::string& line, const char* icon, float seconds) = nullptr;  // its id, 0 = refused
    void (*cardOff)(int id) = nullptr;
    int (*subtitle)(const std::string& text, uint32_t ms) = nullptr;   // its id, -1 = refused
    void (*subtitleOff)(int id) = nullptr;
    int (*prompt)(const std::string& text, uint32_t action) = nullptr;  // its handle, 0 = refused
    bool (*promptThere)(int handle) = nullptr;
    void (*promptOff)(int handle) = nullptr;
    bool (*line)(const std::string& text, uint32_t ms) = nullptr;       // false: the game has an objective of its own up
    void (*lineOff)(const std::string& text) = nullptr;
};
struct Gui {
    enum { Fresh, On, Off } state = Fresh;
    GuiCalls c;
    uint64_t proven = 0;
    std::string prompt, info;        // what is up now, as the mod wrote it
    bool pad = false;
    int handle[2]{};
    int lost = 0;
    uint64_t check = 0, infoAt = 0, cardEnd = 0, subEnd = 0;
    int card = 0, sub = -1;
    uint64_t toastSeen = 0, lineSeen = 0;
} g_gui;
bool uiLocked(const std::function<void()>& f) {
    const uint64_t base = ffr::title_base();
    if (!ffr::run_guarded([&] { reinterpret_cast<void (FFR_MSABI*)(uint64_t)>(base + 0x4b40u)(base + kUiLock); })) return false;
    const bool ok = ffr::run_guarded([&] { f(); });
    return ffr::run_guarded([&] { reinterpret_cast<void (FFR_MSABI*)(uint64_t)>(base + 0x4d9dab0u)(base + kUiLock); }) && ok;
}
// '~' starts the game's text codes
std::string plain(std::string s) { for (char& c : s) if (c == '~' || static_cast<unsigned char>(c) < 32) c = ' '; return s.substr(0, 250); }

constexpr const char* kCardIcons[] = {"fist", "trophy", "coins", "warning", "info"};
bool cardPicture(const char* icon, uint64_t& dict, uint32_t& tex) {
    static int usable = -1;
    if (usable < 0) usable = textureCodeSame();
    if (!usable) return false;
    for (size_t i = 0; i < std::size(kCardIcons); ++i) {
        const std::string name = kCardIcons[i];
        if (name + ".png" != icon) continue;
        dict = 0x5643414745430001ull + i; tex = joaat(("cage_" + name).c_str());
        if (pictureStored(dict)) return true;
        static std::vector<uint8_t> px[std::size(kCardIcons)];
        if (px[i].empty()) { const std::string raw = slurp(g_dir + "/ui/card_" + name + ".rgba"); px[i].assign(raw.begin(), raw.end()); }
        if (px[i].size() != 128 * 128 * 4) return false;
        if (storePicture(dict, tex, px[i], 128)) return true;
        usable = 0;
        return false;
    }
    return false;
}
int gameCard(const std::string& title, const std::string& line, const char* icon, float seconds) {
    uint64_t dict = 0; uint32_t tex = 0, id = 0;
    const bool pic = cardPicture(icon, dict, tex);
    const uint64_t base = ffr::title_base();
    const bool ok = uiLocked([&] {
        const uint64_t manager = reinterpret_cast<uint64_t (FFR_MSABI*)()>(base + 0x1390610u)();
        if (!manager) return;
        auto* r = reinterpret_cast<uint8_t* (FFR_MSABI*)(uint64_t)>(base + 0x4f97130u)(0xc8);
        if (!r) return;
        reinterpret_cast<void* (FFR_MSABI*)(void*)>(base + 0x237f0e0u)(r);
        const auto put = [&](size_t at, auto v) { std::memcpy(r + at, &v, sizeof v); };
        put(0x34, 0x33104e7cu); put(0x38, 0u); put(0x3c, 0u); put(0x40, 0u); put(0x48, 12u); put(0x4c, seconds);
        const auto words = reinterpret_cast<void (FFR_MSABI*)(void*, const char*)>(base + 0xc1b970u);
        if (!title.empty()) words(r + 0x98, title.c_str());
        if (!line.empty()) words(r + 0xa8, line.c_str());
        if (pic) { put(0x58, uint64_t{0}); put(0x60, dict); put(0x68, tex); }
        id = reinterpret_cast<uint32_t (FFR_MSABI*)(uint64_t, uint32_t, void*)>(base + 0x1ca1cd0u)(manager, 12, r);  // the record is the queue's from here on
    });
    return ok ? static_cast<int>(id) : 0;
}
void gameCardOff(int id) { N<void>(0x028F05B3DB4CB0FAull, 12, id); }
uint64_t subtitles() { uint64_t m = 0; return ffr::mem_read(ffr::title_base() + 0xab7eca0u, &m, 8) ? m : 0; }
int gameSubtitle(const std::string& text, uint32_t ms) {
    const uint64_t base = ffr::title_base(), m = subtitles();
    if (!m) return -1;
    int id = -1;
    alignas(16) uint8_t rec[128]{};
    const bool ok = ffr::run_guarded([&] {
        reinterpret_cast<void* (FFR_MSABI*)(void*, int32_t, int32_t, const char*, uint32_t, uint32_t)>(base + 0x2a91b50u)(rec, 7, static_cast<int32_t>(ms), text.c_str(), 0, 0xb5ee7624u);
        const uint32_t shown = 1, flags = 0x4200;  // no speaker and no place, so it shows whatever the subtitle setting
        std::memcpy(rec + 0x3c, &shown, 4); std::memcpy(rec + 0x4c, &flags, 4);
        id = static_cast<int>(reinterpret_cast<uint32_t (FFR_MSABI*)(uint64_t, void*, uint8_t)>(base + 0x1419460u)(m, rec, 1) & 0x7fffffffu);
    });
    return ok ? id : -1;
}
void gameSubtitleOff(int id) {
    if (const uint64_t m = subtitles()) ffr::run_guarded([&] { reinterpret_cast<void (FFR_MSABI*)(uint64_t, uint32_t, uint32_t)>(ffr::title_base() + 0x116f130u)(m, static_cast<uint32_t>(id), 0); });
}
void gamePromptOff(int h) { N<void>(0xB2EC30A6FF121772ull, h); }
bool gamePromptThere(int h) { return N<bool>(0x22EA7656CB8B9604ull, h); }
int gamePrompt(const std::string& text, uint32_t action) {
    const int h = N<int>(0xA5AE6BE6FB06821Bull);
    if (!h) return 0;
    N<void>(0x6406DC4E0B5A3BAFull, h, 7); N<void>(0x6406DC4E0B5A3BAFull, h, 17);  // as the game's own "Leave": shows anywhere
    const int took = N<int>(0x6B5F7DA74ACAD48Bull, h, action);
    N<void>(0x66888BE43399A986ull, h, 0);
    bool set = false;
    const uint64_t base = ffr::title_base();
    const bool ok = uiLocked([&] {
        const uint64_t p = reinterpret_cast<uint64_t (FFR_MSABI*)(int32_t)>(base + 0x29e8d30u)(h);
        if (!p) return;
        reinterpret_cast<void (FFR_MSABI*)(uint64_t, uint32_t, const char*)>(base + 0x508d30u)(p, 0, text.c_str());
        set = true;
    });
    if (!ok || !set) { gamePromptOff(h); return 0; }
    N<void>(0x5DD527460855D969ull, h);
    logf("game display: prompt %d for action %08X, answer %d: %s", h, action, took, text.c_str());
    return h;
}
// What the objective line holds now. An objective of the game's is never touched.
bool lineHolds(std::string& s) {
    uint64_t log = 0; char b[256]{};
    if (!ffr::mem_read(ffr::title_base() + 0x9e24de8u, &log, 8) || !log || !ffr::mem_read(log + 0x130, b, sizeof b - 1)) return false;
    s = b;
    return true;
}
bool gameLine(const std::string& text, uint32_t ms) {
    std::string now;
    if (!lineHolds(now) || (!now.empty() && now != text)) return false;
    withText(text, [](uint64_t* v) { N<void>(0xBB8C275AF34A2E1Eull, v); });
    N<void>(0x2138E9FF1666FAADull, ms);
    return true;
}
void gameLineOff(const std::string& text) { std::string now; if (lineHolds(now) && now == text) N<void>(0xD884BE07200F2BE8ull); }

void guiCheck() {
    if (g_gui.state != Gui::Fresh || !ffr::on_script_thread()) return;
    const std::string mark = g_data + "/game-ui.try";
    std::error_code ec;
    if (fs::exists(mark, ec)) { logf("game display: the last try never came back, the mod draws everything itself (delete game-ui.try to try again)"); g_gui.state = Gui::Off; return; }
    const bool lock = sitesSame(kLockSites, std::size(kLockSites));
    GuiCalls& c = g_gui.c;
    if (lock && sitesSame(kCardSites, std::size(kCardSites))) { c.card = gameCard; c.cardOff = gameCardOff; }
    if (lock && sitesSame(kPromptSites, std::size(kPromptSites)) && ffr::native_exists(0xA5AE6BE6FB06821Bull) && ffr::native_exists(0x5DD527460855D969ull)) { c.prompt = gamePrompt; c.promptThere = gamePromptThere; c.promptOff = gamePromptOff; }
    if (sitesSame(kSubtitleSites, std::size(kSubtitleSites))) { c.subtitle = gameSubtitle; c.subtitleOff = gameSubtitleOff; }
    if (lock && ffr::native_exists(0xBB8C275AF34A2E1Eull) && ffr::native_exists(0x2138E9FF1666FAADull)) { c.line = gameLine; c.lineOff = gameLineOff; }
    logf("game display: cards %s, prompts %s, subtitles %s, line %s", c.card ? "yes" : "no", c.prompt ? "yes" : "no", c.subtitle ? "yes" : "no", c.line ? "yes" : "no");
    g_gui.state = c.card || c.prompt || c.subtitle || c.line ? Gui::On : Gui::Off;
}
// Before the first calls of a run a mark goes on the disk; it is taken away when the game is still there 10 s later.
void guiTried() {
    if (g_gui.proven) return;
    g_gui.proven = ffr::now_ms() + 10000;
    std::ofstream(g_data + "/game-ui.try") << "1";
}
void guiProven(bool atOnce) {
    if (!g_gui.proven || g_gui.proven == ~0ull || (!atOnce && ffr::now_ms() < g_gui.proven)) return;
    std::error_code ec; fs::remove(g_data + "/game-ui.try", ec);
    g_gui.proven = ~0ull;
}
void promptsOff() {
    for (int& h : g_gui.handle) { if (h && g_gui.c.promptThere(h)) g_gui.c.promptOff(h); h = 0; }
    g_gui.prompt.clear();
}
// "E  Next fight     Q  Leave" -> its choices; false when there is anything without a key in it
bool promptParts(const std::string& s, std::string (&t)[2]) {
    for (size_t i = 0; i < s.size();) {
        size_t e = s.find("     ", i); if (e == std::string::npos) e = s.size();
        const std::string one = s.substr(i, e - i);
        if (one.size() < 4 || (one[0] != 'E' && one[0] != 'Q') || one.compare(1, 2, "  ") != 0) return false;
        t[one[0] == 'Q'] = plain(one.substr(3));
        i = e + 5;
    }
    return !t[0].empty() || !t[1].empty();
}
void guiOff() {
    if (g_gui.state != Gui::On) return;
    if (!g_gui.prompt.empty()) promptsOff();
    if (!g_gui.info.empty() && g_gui.c.lineOff) g_gui.c.lineOff(plain(g_gui.info));
    g_gui.info.clear();
    if (g_gui.sub >= 0 && ffr::now_ms() < g_gui.subEnd) g_gui.c.subtitleOff(g_gui.sub);
    if (g_gui.card && ffr::now_ms() < g_gui.cardEnd) g_gui.c.cardOff(g_gui.card);
    g_gui.sub = -1; g_gui.card = 0;
}
// Every script tick: brings the game's display in line with what the mod has to say.
void guiTick() {
    if (ffr::g_shutting_down) return;
    const uint64_t now = ffr::now_ms();
    if (!S.gameUi) {
        guiOff(); guiProven(true);
        hud([](Hud& h) { h.nPrompt = h.nInfo = h.nToast = h.nLine = false; });
        return;
    }
    guiCheck();
    if (g_gui.state != Gui::On) return;
    guiProven(false);
    Hud h; { std::lock_guard<std::mutex> l(g_hudMx); h = g_hud; }
    const GuiCalls& c = g_gui.c;
    if (c.subtitle && h.lineEnd != g_gui.lineSeen) {
        g_gui.lineSeen = h.lineEnd;
        if (g_gui.sub >= 0 && now < g_gui.subEnd) c.subtitleOff(g_gui.sub);
        g_gui.sub = -1;
        if (h.lineEnd > now && !h.line.empty()) {
            guiTried();
            std::string who = h.who;
            for (size_t i = 1; i < who.size(); ++i) if (who != "REF" || i > 2) who[i] = static_cast<char>(std::tolower(static_cast<unsigned char>(who[i])));
            g_gui.sub = c.subtitle(plain(who + ": " + h.line), static_cast<uint32_t>(h.lineEnd - now)); g_gui.subEnd = h.lineEnd;
            if (g_gui.sub < 0) logf("game display: a subtitle was refused");
        }
        hud([](Hud& s) { s.nLine = g_gui.sub >= 0; });
    }
    if (c.card && h.toastStart != g_gui.toastSeen) {
        g_gui.toastSeen = h.toastStart;
        if (g_gui.card && now < g_gui.cardEnd) c.cardOff(g_gui.card);
        g_gui.card = 0;
        if (h.toastEnd > now) {
            guiTried();
            g_gui.card = c.card(plain(h.toast), plain(h.toastSub), h.toastIcon.c_str(), static_cast<float>(h.toastEnd - now) / 1000.f); g_gui.cardEnd = h.toastEnd;
            logf("game display: card %d", g_gui.card);
        }
        hud([](Hud& s) { s.nToast = g_gui.card != 0; });
    }
    // Taken by the game but seen without a picture in play (0.5.0), so the mod's own buttons are the rule.
    if (!S.gamePrompts && c.prompt && (!g_gui.prompt.empty() || h.nPrompt)) { promptsOff(); hud([](Hud& s) { s.nPrompt = false; }); h.nPrompt = false; }
    if (c.prompt && S.gamePrompts && !g_gui.prompt.empty() && h.nPrompt && now > g_gui.check) {
        // gone with the title script it was made on (a load): made again at once; three times in a row, and the mod draws them
        g_gui.check = now + 1000;
        bool there = true;
        for (const int p : g_gui.handle) there = there && (!p || c.promptThere(p));
        if (there) g_gui.lost = 0;
        else {
            logf("game display: a prompt is gone");
            promptsOff();
            if (++g_gui.lost > 2) { logf("game display: prompts don't stay, the mod draws them"); g_gui.c.prompt = nullptr; hud([](Hud& s) { s.nPrompt = false; }); }
        }
    }
    if (c.prompt && S.gamePrompts) {
        const bool pad = g_padLast;
        if (h.prompt != g_gui.prompt || (pad != g_gui.pad && !h.prompt.empty())) {
            promptsOff();
            g_gui.pad = pad;
            bool ok = false;
            std::string t[2];
            if (!h.prompt.empty() && promptParts(h.prompt, t)) {
                // the actions that sit on the very buttons the mod listens to: E and Q, or left and right of the pad's cross
                static const uint32_t actions[2][2] = {{joaat("INPUT_CONTEXT"), joaat("INPUT_CONTEXT_SECONDARY")}, {joaat("INPUT_SCRIPT_PAD_RIGHT"), joaat("INPUT_SCRIPT_PAD_LEFT")}};
                guiTried();
                ok = true;
                for (int i = 0; i < 2 && ok; ++i) if (!t[i].empty()) ok = (g_gui.handle[i] = c.prompt(t[i], actions[pad][i])) != 0;
                if (!ok) { promptsOff(); logf("game display: a prompt was refused"); }
            }
            g_gui.prompt = h.prompt; g_gui.check = now + 1000;
            hud([&](Hud& s) { s.nPrompt = ok; });
        }
    }
    if (c.line) {
        if (h.info != g_gui.info) {
            if (!g_gui.info.empty()) c.lineOff(plain(g_gui.info));
            g_gui.info = h.info; g_gui.infoAt = 0;
        }
        if (!h.info.empty() && now >= g_gui.infoAt) {
            guiTried();
            const bool ok = c.line(plain(h.info), 5000);
            g_gui.infoAt = now + 4000;
            hud([&](Hud& s) { s.nInfo = ok; });
        }
    }
}
