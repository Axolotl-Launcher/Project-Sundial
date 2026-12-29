// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// One compiled snapshot per serial worker. No process receives paths or
// opens an archive. A restarted worker asks the caller to resend its snapshot.
#include "ops.h"
#include "renderer.h"
#include <stdlib.h>

static struct {
    int key, mc, flags;
    DataPack *profile;
} active;

void axl_drop_packs(void) {
    freeDataPack(active.profile);
    active.profile = NULL;
}

// Resolve all selectors in one request, without changing the active snapshot.
// A null decision lets the host report an invalid range against its own path.
cJSON *axl_pack_layout(const cJSON *command, int mc) {
    const char *registry = getDataPackTemplateDirectory(mc);
    const cJSON *entries = cJSON_GetObjectItemCaseSensitive(command, "overlays");
    if (!registry || !cJSON_IsArray(entries)) return NULL;
    int release = number(command, "release");
    cJSON *layout = cJSON_CreateObject();
    cJSON_AddStringToObject(layout, "registry", registry);
    cJSON *active = cJSON_AddArrayToObject(layout, "active");
    const cJSON *entry;
    cJSON_ArrayForEach(entry, entries) {
        int keep = isDataPackOverlayActive(release, entry);
        cJSON_AddItemToArray(active, keep < 0 ? cJSON_CreateNull() : cJSON_CreateBool(keep));
    }
    return layout;
}

static cJSON *catalog(const DataPack *pack) {
    cJSON *result = cJSON_CreateObject();
    cJSON *biomes = cJSON_AddArrayToObject(result, "biomes");
    cJSON *possible = cJSON_AddArrayToObject(result, "possible");
    cJSON *structures = cJSON_AddArrayToObject(result, "structures");
    cJSON_AddNumberToObject(result, "warnings", getDataPackWarnings(pack));
    for (int i = 0; i < 256; i++) {
        const unsigned dims = getDataPackBiomeDims(pack, i);
        cJSON_AddItemToArray(possible, cJSON_CreateNumber(dims));
        uint32_t color;
        const char *name = getDataPackBiomeName(pack, i, &color);
        if (!name) continue;
        cJSON *entry = cJSON_CreateObject();
        cJSON_AddNumberToObject(entry, "id", i);
        cJSON_AddStringToObject(entry, "name", name);
        cJSON_AddNumberToObject(entry, "color", color);
        cJSON_AddNumberToObject(entry, "dimensions", dims);
        cJSON_AddItemToArray(biomes, entry);
    }
    for (int i = 0; i < getDataPackStructureCount(pack); i++) {
        cJSON *entry = cJSON_CreateObject();
        cJSON_AddStringToObject(entry, "name", getDataPackStructureName(pack, i));
        cJSON_AddNumberToObject(entry, "dimensions", getDataPackStructureDims(pack, i));
        cJSON_AddBoolToObject(entry, "estimated", isDataPackStructureEstimated(pack, i));
        cJSON_AddItemToArray(structures, entry);
    }
    return result;
}

// Return a reply for an explicit load, a cache miss or a compilation error.
// A tile with a matching key can use the profile immediately.
cJSON *axl_resolve_packs(const cJSON *command, int mc, int flags, int inspect, DataPack **pack) {
    int key = number(command, "pack");
    const cJSON *snapshot = cJSON_GetObjectItemCaseSensitive(command, "snapshot");
    if (key <= 0 && !inspect) return NULL;
    if (inspect || !active.profile || key != active.key || mc != active.mc || flags != active.flags) {
        if (!snapshot) {
            cJSON *result = cJSON_CreateObject();
            cJSON_AddBoolToObject(result, "need_pack", 1);
            return result;
        }
        char error[384] = "Invalid data pack key";
        DataPack *next = key > 0 ? compileDataPack(mc, flags, snapshot, error, sizeof(error)) : NULL;
        if (!next) {
            cJSON *result = cJSON_CreateObject();
            cJSON_AddStringToObject(result, "error", error);
            return result;
        }
        axl_drop_packs();
        active.key = key;
        active.mc = mc;
        active.flags = flags;
        active.profile = next;
    }
    *pack = active.profile;
    return inspect ? catalog(active.profile) : NULL;
}

size_t axl_pack_starts(DataPack *pack, int structure, int left, int top, int right, int bottom,
                       AxolotlSeedMapFeature *out, size_t capacity) {
    DataPackStart *starts = malloc(capacity * sizeof(*starts));
    if (!starts && capacity) return SIZE_MAX;
    int count = getDataPackStarts(pack, left, top, right, bottom, structure, starts, (int)capacity);
    if (count < 0 || (size_t)count > capacity) {
        free(starts);
        return SIZE_MAX;
    }
    for (int i = 0; i < count; i++) {
        out[i] = (AxolotlSeedMapFeature){
            .x = starts[i].x, .z = starts[i].z, .end_ship = -1,
            .kind = AXOLOTL_FEATURE_DATA_PACK | (uint32_t)starts[i].structure,
        };
    }
    free(starts);
    return (size_t)count;
}
