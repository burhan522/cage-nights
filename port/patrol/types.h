#pragma once
#include <cstdint>

// Native value types of the GTA VI script VM (every native arg/result cell is 8 bytes).
using Any = uint64_t;
using Hash = uint32_t;
using BOOL = int;

#ifndef TRUE
#define TRUE 1
#define FALSE 0
#endif

#pragma pack(push, 1)
struct Entity {
    uint64_t a = 0, b = 0;
    bool valid() const { return a != 0 || b != 0; }
    bool operator==(const Entity& o) const { return a == o.a && b == o.b; }
    bool operator!=(const Entity& o) const { return !(*this == o); }
};
using Ped = Entity;
using Vehicle = Entity;
using Object = Entity;

struct Vector3 {
    float x = 0, y = 0, z = 0;
    float _w = 0;
};
#pragma pack(pop)

static_assert(sizeof(Entity) == 16, "Entity must occupy two 8-byte script cells");
static_assert(sizeof(Vector3) == 16, "Vector3 must occupy two 8-byte script cells");
