// King: a stand-in for the title's screen-probe ray generator
// `39f0e9aeb156a61c`, which is left out on AMD (the card is removed seconds
// after its pipeline is made, at any loop budget).
//
// It writes what that shader writes, in the same places and the same way
// (from its translation, `%LOCALAPPDATA%\King\shader-dump\39f0.host.ll`),
// so the title's tracer (`0862cf39720de844`) and the passes after it find
// rays to trace:
// - cb1+416 (R16): 0xFFFF in every probe's slots of each layer (as it does
//   first, for every probe);
// - probes with a negative depth (record word 1) end there, as there;
// - cb1+384 (R32_UINT): per probe 128 ray slots, `g*128 + lane + 32k`. A ray
//   is a direction in the tracer's equal-area octahedral form: bits 0-12 and
//   13-25 are `4095.5*(a+1)` and `4095.5*(b+1)`, bits 26-28 the quadrant and
//   the fold. Unused slots hold 0x81FFEFFF, which the tracer skips;
// - cb1+320: the probe's record, word 0 with bit 31 set, as its usual path;
// - cb1+352: `tile << 8 | rays`, and the ray count added to the tile's
//   counter in cb1+448 (lane 0).
//
// The title picks directions from the probes' history (importance). Here
// they are cosine-weighted around the probe's normal (as its own first ray
// is), stratified on a spiral with a per-probe turn. Every loop has a fixed
// small bound: nothing here can run long.

cbuffer UserData : register(b0, space0) {
    uint4 user0;
    uint4 user1;
};

static const uint RAW = 2097152;     // the heap's raw-view half
static const uint FILLER = 0x81FFEFFFu;
static const float PI = 3.14159265;

uint heap(uint table, uint offset) {
    return min((table + offset) >> 5, 2097151u);
}

uint hash(uint x) {
    x ^= x >> 16; x *= 0x7feb352du;
    x ^= x >> 15; x *= 0x846ca68bu;
    x ^= x >> 16;
    return x;
}

// The tracer's decode (0862cf39720de844, lines 146-203) inverted:
// a in bits 0-12 carries x's sign, b in bits 13-25 y's; |a|+|b| below 1
// is the upper (z >= 0) half.
uint encode(float3 d) {
    float r = sqrt(saturate(1.0 - abs(d.z)));
    float phi = atan2(abs(d.y), abs(d.x));
    float s = r * (phi * (4.0 / PI) - 1.0);
    float sum = d.z >= 0.0 ? r : 2.0 - r;
    float a = (sum - s) * 0.5;
    float b = (sum + s) * 0.5;
    a = d.x < 0.0 ? -a : a;
    b = d.y < 0.0 ? -b : b;
    uint qa = (uint)clamp(floor(4095.5 * (a + 1.0) + 0.5), 0.0, 8191.0);
    uint qb = (uint)clamp(floor(4095.5 * (b + 1.0) + 0.5), 0.0, 8191.0);
    // 39f0's flag bits: the quadrant of (b, a), then the fold.
    bool pb = b > 0.0, nb = b < 0.0, pa = a > 0.0, na = a < 0.0;
    uint quadrant = (pb && pa) ? 1u : (pb && na) ? 2u : (nb && pa) ? 3u : 0u;
    if (abs(a) + abs(b) > 1.0) {
        quadrant |= 4u;
    }
    return qa | (qb << 13) | (quadrant << 26);
}

[numthreads(32, 1, 1)]
void main(uint3 group : SV_GroupID, uint3 thread : SV_GroupThreadID) {
    uint g = group.x;
    uint lane = thread.x;
    uint cb0 = user1.x;
    uint cb1 = user1.y;

    RWByteAddressBuffer records = ResourceDescriptorHeap[heap(cb1, 320) | RAW];
    ByteAddressBuffer frame = ResourceDescriptorHeap[heap(cb1, 512) | RAW];
    ByteAddressBuffer layout = ResourceDescriptorHeap[heap(cb0, 896) | RAW];
    RWBuffer<float4> distances = ResourceDescriptorHeap[heap(cb1, 416)];
    RWBuffer<float4> rays = ResourceDescriptorHeap[heap(cb1, 384)];
    RWBuffer<float4> probes = ResourceDescriptorHeap[heap(cb1, 352)];
    RWByteAddressBuffer tiles = ResourceDescriptorHeap[heap(cb1, 448) | RAW];

    uint3 record = records.Load3(g * 12);
    uint layers = frame.Load(500);

    // Every probe's hit distances start at the most, in each layer.
    if (layers != 0) {
        uint2 step = layout.Load2(1796);
        for (uint i = 0; i < min(layers, 16u); i++) {
            uint at = ((step.x * i * step.y + g) << 7) + lane;
            float most = asfloat(0x0000FFFFu);
            distances[at] = most.xxxx;
            distances[at + 32] = most.xxxx;
            distances[at + 64] = most.xxxx;
            distances[at + 96] = most.xxxx;
        }
    }
    if (asfloat(record.y) < 0.0 || !(asfloat(record.y) == asfloat(record.y))) {
        return;
    }

    uint flags = record.x >> 26;
    uint count = (flags & 1u) != 0 ? 88u : 96u;

    float3 n = float3(record.z & 255u, (record.z >> 8) & 255u, (record.z >> 16) & 255u) * (2.0 / 255.0) - 1.0;
    float len2 = dot(n, n);
    n = len2 > 1e-6 ? n * rsqrt(len2) : float3(0.0, 0.0, 1.0);
    // The branchless orthonormal basis (Duff et al.), as 39f0 builds it.
    float sign_z = n.z >= 0.0 ? 1.0 : -1.0;
    float k = -1.0 / (sign_z + n.z);
    float m = n.x * n.y * k;
    float3 t = float3(1.0 + sign_z * n.x * n.x * k, sign_z * m, -sign_z * n.x);
    float3 bt = float3(m, sign_z + n.y * n.y * k, -n.y);

    uint seed = hash(g * 0x9E3779B9u ^ record.x ^ hash(record.y));
    float turn = (seed & 0xFFFFu) * (2.0 * PI / 65536.0);
    float shift = ((seed >> 16) & 0xFFFFu) * (1.0 / 65536.0);
    for (uint j = 0; j < 4; j++) {
        uint slot = lane + 32 * j;
        uint word = FILLER;
        if (slot < count) {
            float u = (slot + shift) / (float)count;
            float r = sqrt(u);
            float phi = slot * 2.39996323 + turn;
            float3 local = float3(r * cos(phi), r * sin(phi), sqrt(saturate(1.0 - u)));
            float3 d = normalize(local.x * t + local.y * bt + local.z * n);
            word = encode(d);
        }
        rays[(g << 7) + slot] = asfloat(word).xxxx;
    }

    if (lane != 0) {
        return;
    }
    records.Store(g * 12, record.x | 0x80000000u);

    // The tile it falls in: W x H tiles of 16 cells, `cell` pixels each.
    uint4 sizes = frame.Load4(64);
    uint cell = max(sizes.z, 1u);
    uint2 grid = max(frame.Load2(144), uint2(1, 1));
    uint x = record.x & 8191u;
    uint y = (record.x >> 13) & 8191u;
    int tx = clamp((int)floor((x / cell) * (1.0 / 16.0)), 0, (int)grid.x - 1);
    int ty = clamp((int)floor((y / cell) * (1.0 / 16.0)), 0, (int)grid.y - 1);
    uint tile = grid.x * (uint)ty + (uint)tx;
    probes[g] = asfloat(count | (tile << 8)).xxxx;
    uint before;
    tiles.InterlockedAdd(tile * 4, count, before);
}
