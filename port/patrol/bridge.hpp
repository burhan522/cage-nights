#pragma once
#include "../pengvin_native.hpp"
#include "types.h"
#include <array>
#include <cstring>
#include <type_traits>

namespace vh {
struct Missing { uint64_t id; };

struct Runtime {
    static bool exists(uint64_t id) noexcept { return ffr::native_exists(id); }
    static bool wait(uint32_t ms) { return ffr::fiber_wait(ms); }
    static BOOL spawn(uint64_t model, Vector3 pos, float heading, Vehicle* out) {
        return ffr::spawn_vehicle(model, pos, heading, out);
    }
    static BOOL spawnPed(uint64_t model, Vector3 pos, float heading, Ped* out) {
        return ffr::spawn_ped(model, pos, heading, out);
    }
    static BOOL spawnObject(uint64_t model, Vector3 pos, Object* out) {
        return ffr::spawn_object(model, pos, out);
    }
};

inline Runtime runtime{};

namespace detail {
template <class T>
inline void push_arg(std::array<uint64_t, 32>& cells, size_t& count, const T& value) noexcept {
    static_assert(sizeof(T) <= 16);
    uint64_t tmp[2]{};
    std::memcpy(tmp, &value, sizeof(T));
    if (count < cells.size()) cells[count++] = tmp[0];
    if constexpr (sizeof(T) > 8) {
        if (count < cells.size()) cells[count++] = tmp[1];
    }
}
}  // namespace detail

template <class R, class... Args>
R invoke(uint64_t id, Args... args) {
    if (!ffr::native_exists(id)) throw Missing{id};
    std::array<uint64_t, 32> cells{};
    size_t count = 0;
    (detail::push_arg(cells, count, args), ...);
    uint64_t results[16]{};
    const bool ok = ffr::native_invoke(id, cells.data(), count, results, 16);
    if constexpr (!std::is_void_v<R>) {
        R result{};
        if constexpr (std::is_same_v<R, bool>) {
            result = ok && (results[0] & 255u) != 0;
        } else if (ok) {
            std::memcpy(&result, results, sizeof(result));
        }
        return result;
    }
}
}  // namespace vh
