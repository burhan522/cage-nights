#ifndef VISE_COMPAT_VICEHOOK_DISPATCH_H
#define VISE_COMPAT_VICEHOOK_DISPATCH_H

/*
 * PengVIn port: how a ViceHook plugin rebuilt as a Linux .so reaches libvise.so.
 *
 * On Windows a plugin imports its ViceHook calls from ViceHook.dll. On PengVIn the plugin links
 * vicehook_shim.cpp (next to this header), which defines every ViceHook export as a hidden
 * function that calls through the table below; libvise.so hands the table to the plugin's
 * vise_vh_shim_bind before it calls the plugin's attach entry (what its DllMain does on
 * DLL_PROCESS_ATTACH). The plugin's ViceHook calls stay as they are.
 *
 * The table lists the exports in upstream's order (exports0170.inc, then exports0200.inc). It
 * only grows: a field is used when `size` covers it and it is not null.
 */

#include <vise/compat/vicehook_v020.h>

#include <stddef.h>

#define VISE_VH_DISPATCH_V1(X) \
    X(void, scriptRegister, (HMODULE module, void (*main)(void)), (module, main)) \
    X(void, scriptUnregister, (HMODULE module), (module)) \
    X(void, scriptRegisterAdditionalThread, (HMODULE module, void (*main)(void)), (module, main)) \
    X(void, scriptWait, (DWORD ms), (ms)) \
    X(void, nativeInit, (uint64_t id), (id)) \
    X(void, nativePush64, (uint64_t cell), (cell)) \
    X(uint64_t*, nativeCall, (void), ()) \
    X(BOOL, nativeExists, (uint64_t id), (id)) \
    X(void, keyboardHandlerRegister, (KeyboardHandler handler), (handler)) \
    X(void, keyboardHandlerUnregister, (KeyboardHandler handler), (handler)) \
    X(void, blockGameInput, (uint32_t what), (what)) \
    X(void, blockGameKey, (int vk), (vk)) \
    X(int, keyToText, (DWORD vk, char* out, int cap), (vk, out, cap)) \
    X(BOOL, getPadState, (VhPad* out), (out)) \
    X(int, getPadKind, (void), ()) \
    X(BOOL, getMouseState, (VhMouse* out), (out)) \
    X(void, drawRect, (float x, float y, float w, float h, uint32_t rgba), (x, y, w, h, rgba)) \
    X(void, drawText, (const char* utf8, float x, float y, float size, uint32_t rgba, int align), (utf8, x, y, size, rgba, align)) \
    X(float, getTextWidth, (const char* utf8, float size), (utf8, size)) \
    X(int, createTexture, (const char* utf8Path), (utf8Path)) \
    X(void, drawImage, (int texture, float x, float y, float w, float h, float opacity), (texture, x, y, w, h, opacity)) \
    X(int, createTextureFromPixels, (const uint32_t* bgra, int width, int height), (bgra, width, height)) \
    X(BOOL, setTexturePixels, (int texture, const uint32_t* bgra, int width, int height), (texture, bgra, width, height)) \
    X(void, showNotification, (const char* utf8), (utf8)) \
    X(void, drawTextFont, (const char* utf8, float x, float y, float size, uint32_t rgba, int align, int font), (utf8, x, y, size, rgba, align, font)) \
    X(void, drawPoly, (const float* xy, int n, uint32_t rgba), (xy, n, rgba)) \
    X(void, drawLine, (float x1, float y1, float x2, float y2, float width, uint32_t rgba), (x1, y1, x2, y2, width, rgba)) \
    X(void, beginMask, (const uint8_t* alpha, int w, int h), (alpha, w, h)) \
    X(void, endMask, (void), ()) \
    X(void, drawImageAdd, (int texture, float x, float y, float w, float h, uint32_t tint), (texture, x, y, w, h, tint)) \
    X(void, preloadTextures, (const int* ids, int n), (ids, n)) \
    X(void, releaseTexture, (int texture), (texture)) \
    X(int, createFont, (const char* utf8PathOrFamily, int weight, BOOL italic), (utf8PathOrFamily, weight, italic)) \
    X(float, getTextWidthFont, (const char* utf8, float size, int font), (utf8, size, font)) \
    X(BOOL, getImageInfo, (int texture, int* width, int* height, int* frames, int* durationMs), (texture, width, height, frames, durationMs)) \
    X(void, drawImageFrame, (int texture, int frame, float x, float y, float w, float h, float opacity), (texture, frame, x, y, w, h, opacity)) \
    X(BOOL, spawnObject, (uint64_t modelKey, Vector3 pos, Object* out), (modelKey, pos, out)) \
    X(BOOL, spawnVehicle, (uint64_t modelKey, Vector3 pos, float heading, Vehicle* out), (modelKey, pos, heading, out)) \
    X(BOOL, spawnPed, (uint64_t modelKey, Vector3 pos, float heading, Ped* out), (modelKey, pos, heading, out)) \
    X(int, mapMarkerAdd, (Vector3 pos, uint32_t style), (pos, style)) \
    X(int, mapMarkerAddForEntity, (Entity entity, uint32_t style), (entity, style)) \
    X(BOOL, mapMarkerMove, (int id, Vector3 pos), (id, pos)) \
    X(BOOL, mapMarkerRemove, (int id), (id)) \
    X(BOOL, mapMarkerName, (int id, uint32_t label), (id, label)) \
    X(BOOL, mapMarkerSprite, (int id, uint32_t sprite), (id, sprite)) \
    X(BOOL, mapMarkerColour, (int id, uint32_t colour), (id, colour)) \
    X(BOOL, mapMarkerScale, (int id, float scale), (id, scale)) \
    X(BOOL, mapMarkerInfo, (int id, VhMarkerInfo* out), (id, out)) \
    X(BOOL, giveWeapon, (Ped ped, uint32_t weaponKey), (ped, weaponKey)) \
    X(BOOL, giveItem, (Ped ped, uint32_t itemKey, int count), (ped, itemKey, count)) \
    X(int, worldGetAll, (int kind, Entity* out, int cap), (kind, out, cap)) \
    X(BOOL, spawnPedOutfit, (uint64_t modelKey, Vector3 pos, float heading, uint32_t outfit, Ped* out), (modelKey, pos, heading, outfit, out)) \
    X(BOOL, hudObjective, (const char* text, int ms), (text, ms)) \
    X(BOOL, hudObjectiveClear, (void), ()) \
    X(int, hudObjectiveGet, (char* out, int cap), (out, cap)) \
    X(int, hudHint, (const char* title, const char* body, float seconds), (title, body, seconds)) \
    X(void, hudHintClear, (int id), (id)) \
    X(int, hudMessageStatus, (int id), (id)) \
    X(uint32_t, hudSubtitle, (const char* text, int ms), (text, ms)) \
    X(BOOL, hudSubtitleClear, (uint32_t handle), (handle)) \
    X(int, hudSubtitleCount, (void), ()) \
    X(int, hudNotice, (int kind, const char* text, float seconds), (kind, text, seconds)) \
    X(void, hudNoticeClear, (int kind, int id), (kind, id)) \
    X(int, hudPrompt, (const char* text), (text)) \
    X(BOOL, hudPromptPressed, (int handle), (handle)) \
    X(BOOL, hudPromptShown, (int handle), (handle)) \
    X(void, hudPromptDelete, (int handle), (handle)) \
    X(uint32_t, outfitSave, (Ped ped), (ped)) \
    X(BOOL, outfitApply, (Ped ped, uint32_t outfit), (ped, outfit)) \
    X(void, outfitRelease, (uint32_t outfit), (outfit)) \
    X(BOOL, timecycleSet, (uint32_t modifier, float strength), (modifier, strength)) \
    X(void, timecycleClear, (void), ()) \
    X(int64_t, moneyGet, (int which), (which)) \
    X(BOOL, moneyAdd, (int which, int64_t amount), (which, amount)) \
    X(int, getVehicleParts, (Vehicle vehicle, uint32_t* out, int cap), (vehicle, out, cap)) \
    X(BOOL, addVehiclePart, (Vehicle vehicle, uint32_t part), (vehicle, part)) \
    X(BOOL, removeVehiclePart, (Vehicle vehicle, uint32_t part), (vehicle, part)) \
    X(BOOL, addStoryCash, (void), ()) \
    X(int, flowRun, (const char* line, char* out, int cap), (line, out, cap)) \
    X(BOOL, getFlowState, (VhFlow* out), (out)) \
    X(BOOL, setFlowRunning, (BOOL run), (run)) \
    X(int, getFlowActiveNodes, (uint32_t* out, int cap), (out, cap)) \
    X(int, eventSubscribe, (HMODULE module, const char* name, VhEventHandler handler, void* ctx), (module, name, handler, ctx)) \
    X(BOOL, eventUnsubscribe, (int id), (id)) \
    X(BOOL, eventEmit, (const char* name, const char* json), (name, json)) \
    X(int, menuPageAdd, (HMODULE module, const char* title), (module, title)) \
    X(int, menuItemAdd, (int page, const VhMenuItem* item), (page, item)) \
    X(BOOL, menuItemSet, (int page, int item, int value), (page, item, value)) \
    X(BOOL, menuPageOpen, (int page), (page)) \
    X(uint32_t, menuRegistryVersion, (void), ()) \
    X(int, menuPageList, (int* ids, int cap), (ids, cap)) \
    X(int, menuPageInfo, (int page, char* title, int cap), (page, title, cap)) \
    X(int, menuItemInfo, (int page, int item, VhMenuItem* out, char* label, int labelCap, char* options, int optionsCap), (page, item, out, label, labelCap, options, optionsCap)) \
    X(BOOL, menuItemUse, (int page, int item, int value), (page, item, value)) \
    X(int, menuTakeOpen, (void), ()) \
    X(uint32_t, holdGameSaves, (DWORD ms), (ms)) \
    X(void, dropHeldSaves, (uint32_t bits), (bits)) \
    X(int, autosaveRunning, (void), ()) \
    X(BOOL, nativeWatch, (uint64_t id, NativeWatcher watcher), (id, watcher)) \
    X(BOOL, phoneAppAdd, (uint32_t id, uint64_t icon), (id, icon)) \
    X(BOOL, phoneAppRemove, (uint32_t id), (id)) \
    X(int, phoneAppShown, (uint32_t id), (id)) \
    X(int, audioPlay, (const wchar_t* path, float volume, BOOL loop), (path, volume, loop)) \
    X(int, audioPlayAt, (const wchar_t* path, Vector3 pos, float range, float volume, BOOL loop), (path, pos, range, volume, loop)) \
    X(int, audioError, (char* out, int cap), (out, cap)) \
    X(BOOL, audioStop, (int id), (id)) \
    X(BOOL, audioVolume, (int id, float volume), (id, volume)) \
    X(int, audioPlaying, (int id), (id)) \
    X(BOOL, audioState, (int id, uint64_t* samplesPlayed, float* volume), (id, samplesPlayed, volume)) \
    X(int, presentRegister, (VhPresentFn fn, void* ctx), (fn, ctx)) \
    X(BOOL, presentUnregister, (int id), (id)) \
    X(BOOL, presentSeen, (void), ()) \
    X(uint32_t, getGameVersion, (void), ()) \
    X(int, getGameBuildName, (char* out, int cap), (out, cap)) \
    X(bool, gameStoryKnown, (void), ()) \
    X(int, getHookFeature, (const char* name), (name)) \
    X(uint32_t, getHookVersion, (void), ()) \
    X(void, logLine, (const char* utf8), (utf8)) \
    X(void*, getGameBase, (void), ()) \
    X(BOOL, memRead, (const void* address, void* out, size_t size), (address, out, size)) \
    X(BOOL, memWrite, (void* address, const void* in, size_t size), (address, in, size)) \
    X(int, hookInstall, (HMODULE module, void* target, void* detour, void** original, const void* expected, int expectedSize), (module, target, detour, original, expected, expectedSize)) \
    X(BOOL, hookRemove, (int id), (id)) \
    X(void*, patternFind, (const char* pattern, int* count), (pattern, count)) \
    X(void*, getGameImage, (size_t* size), (size)) \
    X(int, getNativeCount, (void), ()) \
    X(int, getLayerName, (char* out, int cap), (out, cap)) \
    X(int, getLogPath, (char* out, int cap), (out, cap)) \
    X(int, getPatterns, (char* out, int cap), (out, cap)) \
    X(void, pluginsReload, (void), ()) \
    X(void, unloadHandlerRegister, (HMODULE module, void (*handler)(void)), (module, handler)) \
    X(int, getPluginCount, (void), ()) \
    X(float, getPluginTime, (int index, float* most), (index, most)) \
    X(int, getPluginInfo, (int index, char* name, int cap, uint32_t* error), (index, name, cap, error)) \
    X(int, getHookBuild, (char* out, int cap), (out, cap)) \
    X(int, getHookKey, (int which), (which)) \
    X(BOOL, setHookKey, (int which, int vk), (which, vk)) \
    X(void, requestPluginReload, (void), ()) \
    X(void, setPerfLog, (BOOL on), (on)) \
    X(BOOL, gameInView, (void), ()) \
    X(int, rpfModInstall, (const char* utf8Path), (utf8Path)) \
    X(int, rpfModUninstall, (const char* utf8Name), (utf8Name)) \
    X(int, rpfModList, (void), ()) \
    X(int, rpfModJobState, (int job), (job)) \
    X(int, rpfModJobOutput, (int job, char* out, int cap), (job, out, cap)) \
    X(int, rpfModInfo, (char* out, int cap), (out, cap)) \
    X(BOOL, textLabelSet, (uint32_t label, const char* text), (label, text)) \
    X(void, textLabelClear, (uint32_t label), (label)) \
    X(int, textLabelGet, (uint32_t label, char* out, int cap), (label, out, cap)) \
    X(BOOL, gameImageSet, (void* base, uint64_t size), (base, size)) \
    X(BOOL, audioMove, (int id, Vector3 pos), (id, pos)) \
    X(int, hudPromptFor, (const char* text, uint32_t controlAction), (text, controlAction)) \
    X(BOOL, timecycleVarGet, (uint32_t var, float* value), (var, value)) \
    X(BOOL, timecycleVarSet, (uint32_t var, float value), (var, value)) \
    X(void, timecycleVarClear, (uint32_t var), (var)) \
    X(void, drawImagePart, (int texture, float sx, float sy, float sw, float sh, float x, float y, float w, float h, float opacity), (texture, sx, sy, sw, sh, x, y, w, h, opacity)) \
    X(int, gameAtlas, (int* texture, int* width, int* height, float* em), (texture, width, height, em)) \
    X(int, gameAtlasError, (char* out, int cap), (out, cap)) \
    X(BOOL, gameAtlasFont, (int index, char* name, int cap, float* ascent, float* descent), (index, name, cap, ascent, descent)) \
    X(BOOL, gameAtlasGlyph, (const char* font, uint32_t code, VhAtlasPlace* out), (font, code, out)) \
    X(BOOL, gameAtlasIcon, (const char* name, VhAtlasPlace* out), (name, out)) \
    X(BOOL, gameAtlasIconName, (int index, char* name, int cap), (index, name, cap)) \
    X(int, itemCount, (Ped ped, uint32_t itemKey), (ped, itemKey)) \
    X(uint32_t, itemAwardGrant, (uint32_t award), (award)) \
    X(BOOL, shopItemAdd, (uint32_t shop, uint32_t item, uint32_t category), (shop, item, category)) \
    X(BOOL, shopItemRemove, (uint32_t shop, uint32_t item, uint32_t category), (shop, item, category)) \
    X(int, shopItems, (uint32_t shop, uint32_t* out, int cap), (shop, out, cap)) \
    X(int, streamFiles, (uint32_t type, VhStreamFile* out, int cap), (type, out, cap)) \
    X(int, scriptList, (uint32_t* ids, uint32_t* hashes, int cap), (ids, hashes, cap)) \
    X(void*, scriptStatics, (uint32_t threadId, uint32_t module), (threadId, module)) \
    X(BOOL, scriptFunctionCall, (uint32_t program, uint32_t offset, const uint64_t* args, int argc, uint64_t* ret, int retc), (program, offset, args, argc, ret, retc)) \
    X(BOOL, scriptNativeAs, (uint32_t threadId, uint64_t native, const uint64_t* args, int argc, uint64_t* ret, int retc), (threadId, native, args, argc, ret, retc)) \
    X(int, gameAtlasAt, (const char* font, float em, int* texture, int* width, int* height), (font, em, texture, width, height)) \
    X(int, gameAtlasAtError, (const char* font, float em, char* out, int cap), (font, em, out, cap)) \
    X(BOOL, gameAtlasAtGlyph, (const char* atlasFont, float em, const char* font, uint32_t code, VhAtlasPlace* out), (atlasFont, em, font, code, out)) \
    X(BOOL, gameAtlasAtIcon, (float em, const char* name, VhAtlasPlace* out), (em, name, out)) \
    X(int, gameAtlasSdf, (const char* font, int* texture, int* width, int* height, float* em, float* spread), (font, texture, width, height, em, spread)) \
    X(int, gameAtlasSdfError, (const char* font, char* out, int cap), (font, out, cap)) \
    X(BOOL, gameAtlasSdfGlyph, (const char* atlasFont, const char* font, uint32_t code, VhAtlasPlace* out), (atlasFont, font, code, out)) \
    X(void, drawImagePartSdf, (int texture, float sx, float sy, float sw, float sh, float x, float y, float w, float h, uint32_t rgba, float spread), (texture, sx, sy, sw, sh, x, y, w, h, rgba, spread)) \
    X(BOOL, pedBoneRotationSet, (Ped ped, int boneTag, float x, float y, float z), (ped, boneTag, x, y, z)) \
    X(void, pedBoneRotationClear, (Ped ped, int boneTag), (ped, boneTag)) \
    X(int, pictureDictionaryLoad, (const char* dictionary), (dictionary)) \
    X(uint32_t, mapSpriteAdd, (const char* dictionary, const char* texture), (dictionary, texture)) \
    X(BOOL, mapSpriteSwap, (uint32_t sprite, const char* dictionary, const char* texture), (sprite, dictionary, texture)) \
    X(void, mapSpriteRestore, (uint32_t sprite), (sprite)) \
    X(BOOL, uiPictureSwap, (uint64_t key, const char* dictionary, const char* texture), (key, dictionary, texture)) \
    X(void, uiPictureRestore, (uint64_t key), (key)) \
    X(void*, gameFn, (const char* name), (name)) \
    X(int, gameFieldInfo, (const char* name, char* out, int cap), (name, out, cap)) \
    X(BOOL, gameFieldGet, (Entity e, const char* name, double* value), (e, name, value)) \
    X(BOOL, gameFieldSet, (Entity e, const char* name, double value), (e, name, value)) \
    X(int, inputClaim, (HMODULE module, const char* owner, const int* keys, int count, const char* label), (module, owner, keys, count, label)) \
    X(void, inputRelease, (int id), (id)) \
    X(int, inputConflicts, (int id, char* out, int cap), (id, out, cap)) \
    X(int, inputClaimsText, (char* out, int cap), (out, cap))

#define VISE_VH_DISPATCH_V1_COUNT 196u

typedef struct vise_vh_dispatch_v1 {
    uint32_t size;  /* sizeof the table libvise.so filled */
    uint32_t count; /* exports it lists */
#define VISE_VH_DISPATCH_FIELD(ret, name, params, args) ret(*name) params;
    VISE_VH_DISPATCH_V1(VISE_VH_DISPATCH_FIELD)
#undef VISE_VH_DISPATCH_FIELD
} vise_vh_dispatch_v1;

/* Entry points a plugin gives VISE when it registers (vise-bridge's ViseBridgeMod::build_vicehook):
   bind stores the table (vicehook_shim.cpp's vise_vh_shim_bind); attach and detach stand in for
   DllMain's DLL_PROCESS_ATTACH and DLL_PROCESS_DETACH and get the plugin's module token, the load
   base of its .so; on_load is its ViceHookOnLoad, or null. */
typedef int (*vise_vh_bind_fn)(const vise_vh_dispatch_v1* table);
typedef void (*vise_vh_module_fn)(HMODULE module);
typedef void (*vise_vh_on_load_entry_fn)(void);

#if defined(__GNUC__)
#  define VISE_VH_SHIM_HIDDEN __attribute__((visibility("hidden")))
#else
#  define VISE_VH_SHIM_HIDDEN
#endif

#ifdef __cplusplus
extern "C" {
#endif
VISE_VH_SHIM_HIDDEN int vise_vh_shim_bind(const vise_vh_dispatch_v1* table);
#ifdef __cplusplus
}
#endif

#endif /* VISE_COMPAT_VICEHOOK_DISPATCH_H */
