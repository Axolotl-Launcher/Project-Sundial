// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Named worker operations beyond map tiles: version profiles, ores, loot and underground slices.

#include "ops.h"
#include "renderer.h"
#include "biomes.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { ORE_KINDS = 25, ORE_CAPACITY = 16384, MAX_UNDERGROUND = 64 };

int send_result(AxlRequest request, cJSON *result) {
    char *json = cJSON_PrintUnformatted(result);
    cJSON_Delete(result);
    if (!json) return 0;
    int sent = send_event(request, "result", json);
    cJSON_free(json);
    return sent;
}

static int send_text(AxlRequest request, char *json) {
    if (!json) return 0;
    cJSON *parsed = cJSON_Parse(json);
    axolotl_seed_map_free_result(json);
    return parsed && send_result(request, parsed);
}

static char *hex(const uint8_t *bytes, size_t length) {
    static const char digits[] = "0123456789abcdef";
    char *text = malloc(length * 2 + 1);
    if (!text) return NULL;
    for (size_t i = 0; i < length; i++) {
        text[i * 2] = digits[bytes[i] >> 4];
        text[i * 2 + 1] = digits[bytes[i] & 15];
    }
    text[length * 2] = 0;
    return text;
}

static cJSON *masks(int mc, int capability) {
    cJSON *list = cJSON_CreateArray();
    const int dimensions[3] = {0, -1, 1};
    for (int i = 0; i < 3; i++)
        cJSON_AddItemToArray(list, cJSON_CreateNumber(axolotl_seed_map_capability(mc, capability, dimensions[i])));
    return list;
}

static int profile(AxlRequest request, int mc) {
    cJSON *result = cJSON_CreateObject();
    cJSON_AddItemToObject(result, "features", masks(mc, 1));
    cJSON_AddItemToObject(result, "underground", masks(mc, 3));
    cJSON *biomes = cJSON_AddArrayToObject(result, "biomes");
    for (int biome = 0; biome < 256; biome++)
        if (axolotl_seed_map_capability(mc, 0, biome)) cJSON_AddItemToArray(biomes, cJSON_CreateNumber(biome));
    cJSON *ores = cJSON_AddArrayToObject(result, "ores");
    for (int kind = 0; kind < ORE_KINDS; kind++)
        if (axolotl_seed_map_capability(mc, 2, kind)) cJSON_AddItemToArray(ores, cJSON_CreateNumber(kind));
    return send_result(request, result);
}

static int ores(AxlRequest request, const cJSON *command, uint64_t seed, int mc, int flags, int dimension) {
    const cJSON *kinds = cJSON_GetObjectItem(command, "kinds");
    int cx = number(command, "cx"), cz = number(command, "cz");
    int count = cJSON_GetArraySize(kinds);
    if (!cJSON_IsArray(kinds) || count < 1 || count > ORE_KINDS || cx < -1875000 || cx > 1875000
        || cz < -1875000 || cz > 1875000) return 0;
    /* Map scans share 4096 results; underground volumes ask for a per-kind budget. */
    int per_kind = number(command, "per_kind");
    size_t capacity = per_kind > 0 && per_kind <= ORE_CAPACITY ? (size_t)per_kind : (size_t)(4096 / count);
    if (capacity < 1) capacity = 1;
    int32_t *xyz = malloc(capacity * 3 * sizeof(int32_t));
    if (!xyz) return 0;
    cJSON *result = cJSON_CreateObject();
    cJSON *hits = cJSON_AddArrayToObject(result, "hits");
    int truncated = 0;
    const cJSON *kind;
    cJSON_ArrayForEach(kind, kinds) {
        if (!cJSON_IsNumber(kind)) continue;
        size_t found = axolotl_seed_map_scan_ores(seed, mc, flags, dimension, cx, cz, kind->valueint, xyz, capacity);
        truncated |= found == capacity;
        for (size_t i = 0; i < found; i++) {
            cJSON *hit = cJSON_CreateIntArray((const int[]){kind->valueint, xyz[i * 3], xyz[i * 3 + 1], xyz[i * 3 + 2]}, 4);
            cJSON_AddItemToArray(hits, hit);
        }
    }
    free(xyz);
    cJSON_AddBoolToObject(result, "truncated", truncated);
    return send_result(request, result);
}

static int loot(AxlRequest request, const cJSON *command, int mc) {
    const char *table = cJSON_GetStringValue(cJSON_GetObjectItem(command, "table"));
    const char *loot_seed = cJSON_GetStringValue(cJSON_GetObjectItem(command, "loot_seed"));
    const char *name = cJSON_GetStringValue(cJSON_GetObjectItem(command, "name"));
    if (!loot_seed) return 0;
    if (name) return send_text(request, axolotl_seed_map_named_loot(name, strtoull(loot_seed, NULL, 10), mc));
    if (!table) return 0;
    return send_text(request, axolotl_seed_map_generate_loot(table, strlen(table), strtoull(loot_seed, NULL, 10), mc));
}

static int underground(AxlRequest request, const cJSON *command, uint64_t seed, int mc, int flags, int dimension) {
    int x = number(command, "x"), z = number(command, "z"), scale = number(command, "scale");
    int width = number(command, "width"), height = number(command, "height"), y = number(command, "y");
    int layers = number(command, "layers");
    if (width < 1 || height < 1 || width > MAX_UNDERGROUND || height > MAX_UNDERGROUND || layers < 0) return 0;
    size_t length = (size_t)width * height * 4;
    uint8_t *rgba = calloc(length, 1);
    if (!rgba) return 0;
    int status = axolotl_seed_map_underground(seed, mc, flags, dimension, x, z, scale, width, height, y,
        (uint32_t)layers, rgba, length);
    char *pixels = status == 0 ? hex(rgba, length) : NULL;
    free(rgba);
    if (!pixels) return 0;
    cJSON *result = cJSON_CreateObject();
    cJSON_AddStringToObject(result, "pixels", pixels);
    free(pixels);
    return send_result(request, result);
}

static int biome(AxlRequest request, const cJSON *command, uint64_t seed, int mc, int flags, int dimension) {
    cJSON *result = cJSON_CreateObject();
    int value = axolotl_seed_map_biome_at(seed, mc, flags, dimension, number(command, "x"), number(command, "y"),
        number(command, "z"));
    cJSON_AddNumberToObject(result, "biome", value);
    return send_result(request, result);
}

static int32_t never_canceled(uint64_t request) {
    (void)request;
    return 0;
}

/* One full-height column block with a one-block halo, plus surface heights. */
static int chunk(AxlRequest request, const cJSON *command, uint64_t seed, int mc, int flags, int dimension) {
    int x = number(command, "x"), z = number(command, "z"), height = number(command, "height");
    if (height < 8 || height > 384) return 0;
    size_t length = (size_t)18 * 18 * height;
    uint8_t *blocks = calloc(length, 1);
    int32_t heights[18 * 18] = {0};
    if (!blocks) return 0;
    int status = axolotl_seed_map_underground_chunk(seed, mc, flags, dimension, x, z, blocks, length, heights,
        1, never_canceled);
    char *encoded = status == 0 ? hex(blocks, length) : NULL;
    free(blocks);
    if (!encoded) return 0;
    cJSON *result = cJSON_CreateObject();
    cJSON_AddStringToObject(result, "blocks", encoded);
    cJSON_AddItemToObject(result, "heights", cJSON_CreateIntArray(heights, 18 * 18));
    free(encoded);
    return send_result(request, result);
}

int axl_dispatch(AxlRequest request, const char *op, const cJSON *command, uint64_t seed, int mc, int flags,
    int dimension) {
    if (!mc || dimension < -1 || dimension > 1) return 0;
    if (!strcmp(op, "data_pack_layout")) {
        cJSON *layout = axl_pack_layout(command, mc);
        return layout && send_result(request, layout);
    }
    if (!strcmp(op, "profile")) return profile(request, mc);
    if (!strcmp(op, "ores")) return ores(request, command, seed, mc, flags, dimension);
    if (!strcmp(op, "loot")) return loot(request, command, mc);
    if (!strcmp(op, "loot_batch")) {
        cJSON *result = axl_named_loot_batch(cJSON_GetObjectItem(command, "rolls"), mc);
        return result && send_result(request, result);
    }
    if (!strcmp(op, "underground")) return underground(request, command, seed, mc, flags, dimension);
    if (!strcmp(op, "biome")) return biome(request, command, seed, mc, flags, dimension);
    if (!strcmp(op, "chunk")) return chunk(request, command, seed, mc, flags, dimension);
    return 0;
}
