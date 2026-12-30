// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#include "layouts.h"

#include <inttypes.h>
#include <stdio.h>
#include <string.h>

cJSON *layout_position(int x, int y, int z) {
    cJSON *value = cJSON_CreateObject();
    cJSON_AddNumberToObject(value, "x", x);
    cJSON_AddNumberToObject(value, "y", y);
    cJSON_AddNumberToObject(value, "z", z);
    return value;
}

// JSON numbers would round the 64-bit Java loot seed before the next worker request.
void layout_seed(cJSON *value, uint64_t seed) {
    char text[21];
    snprintf(text, sizeof(text), "%" PRIu64, seed);
    cJSON_AddStringToObject(value, "lootSeed", text);
}

static const char *const professions[JIGSAW_PROFESSION_COUNT] = {
    [JIGSAW_ARMORER] = "armorer", [JIGSAW_BUTCHER] = "butcher",
    [JIGSAW_CARTOGRAPHER] = "cartographer", [JIGSAW_CLERIC] = "cleric",
    [JIGSAW_FARMER] = "farmer", [JIGSAW_FISHERMAN] = "fisherman",
    [JIGSAW_FLETCHER] = "fletcher", [JIGSAW_LEATHERWORKER] = "leatherworker",
    [JIGSAW_LIBRARIAN] = "librarian", [JIGSAW_MASON] = "mason",
    [JIGSAW_SHEPHERD] = "shepherd", [JIGSAW_TOOLSMITH] = "toolsmith",
    [JIGSAW_WEAPONSMITH] = "weaponsmith",
};

static void add_fixed_items(cJSON *value, const JigsawMarker *marker, int type) {
    cJSON *items = cJSON_AddArrayToObject(value, "fixedItems");
    for (int i = 0; i < marker->itemCount; i++) {
        const JigsawItem *stack = &marker->items[i];
        char name[256];
        snprintf(name, sizeof(name), "minecraft:%s", stack->name);
        cJSON *item = cJSON_CreateObject();
        cJSON_AddStringToObject(item, "id", name);
        cJSON_AddNumberToObject(item, "count", stack->count);
        int level;
        const char *id = type == Mansion ? getMansionEnchantment(stack, &level) : NULL;
        if (id) {
            cJSON *enchantments = cJSON_AddArrayToObject(item, "enchantments");
            cJSON *enchantment = cJSON_CreateObject();
            cJSON_AddStringToObject(enchantment, "id", id);
            cJSON_AddNumberToObject(enchantment, "level", level);
            cJSON_AddItemToArray(enchantments, enchantment);
        }
        cJSON_AddItemToArray(items, item);
    }
}

void layout_markers(cJSON *result, cJSON *containers, const Piece *pieces,
                    const JigsawOptions *options, int type) {
    static const char *const kinds[] = {
        [JIGSAW_CHEST] = "chest", [JIGSAW_BARREL] = "barrel",
        [JIGSAW_DISPENSER] = "dispenser", [JIGSAW_DECORATED_POT] = "decorated_pot",
        [JIGSAW_VAULT] = "vault", [JIGSAW_OMINOUS_VAULT] = "ominous_vault",
        [JIGSAW_TRIAL_SPAWNER] = "trial_spawner", [JIGSAW_SPAWNER] = "spawner",
        [JIGSAW_SUSPICIOUS_GRAVEL] = "suspicious_gravel", [JIGSAW_MOB] = "mob",
        [JIGSAW_TRAPPED_CHEST] = "trapped_chest", [JIGSAW_DIAMOND_BLOCK] = "diamond_block",
        [JIGSAW_LAPIS_BLOCK] = "lapis_block", [JIGSAW_TNT] = "tnt",
    };
    if (type == Village) {
        cJSON *counts = cJSON_AddObjectToObject(result, "professions");
        for (int i = 1; i < JIGSAW_PROFESSION_COUNT; i++) {
            if (options->professions[i])
                cJSON_AddNumberToObject(counts, professions[i], options->professions[i]);
        }
    }
    cJSON *markers = cJSON_AddArrayToObject(result, "markers");
    int id = 0;
    for (int i = 0; i < options->markerCount && i < options->markerCapacity; i++) {
        const JigsawMarker *m = &options->markers[i];
        cJSON *value = layout_position(m->pos.x, m->pos.y, m->pos.z);
        cJSON_AddNumberToObject(value, "piece", m->pieceIndex);
        int unseeded = type == Mansion && m->type == JIGSAW_CHEST && m->lootTable && m->chestIndex < 0;
        cJSON_AddStringToObject(value, "type", unseeded ? "unseeded_chest" : kinds[m->type]);
        if (m->lootTable) cJSON_AddStringToObject(value, "table", m->lootTable);
        if (m->mob) cJSON_AddStringToObject(value, "mob", m->mob);
        // Vault rewards depend on gameplay. Never treat a reward table as a seeded chest.
        if (m->chestIndex < 0 && !m->itemCount && m->type != JIGSAW_SUSPICIOUS_GRAVEL) {
            cJSON_AddItemToArray(markers, value);
            continue;
        }
        cJSON_AddNumberToObject(value, "id", id++);
        if (m->type == JIGSAW_SUSPICIOUS_GRAVEL) {
            layout_seed(value, getTrailRuinsLootSeed(m->pos));
        } else if (m->chestIndex >= 0) {
            const Piece *piece = &pieces[m->pieceIndex];
            layout_seed(value, piece->lootSeeds[m->chestIndex]);
            cJSON_AddBoolToObject(value, "estimated", isJigsawLootSeedEstimated(piece, m->chestIndex));
        }
        if (m->itemCount) add_fixed_items(value, m, type);
        cJSON_AddItemToArray(containers, value);
    }
}

static void landmark(cJSON *markers, const char *kind, int piece, Pos3 at, int amount) {
    cJSON *value = layout_position(at.x, at.y, at.z);
    cJSON_AddStringToObject(value, "type", kind);
    cJSON_AddNumberToObject(value, "piece", piece);
    if (amount >= 0) cJSON_AddNumberToObject(value, "amount", amount);
    cJSON_AddItemToArray(markers, value);
}

// One jump per room, anchored on a sponge when the release provides an exact mask.
static void sponge_room(cJSON *markers, const Piece *piece, int i, const MonumentLayout *layout) {
    const MonumentRoom *room = &layout->rooms[i];
    int count = 0;
    Pos3 at = getMonumentPosition(piece, 3, 2, 3);
    for (int layer = 0; layer < 2; layer++) {
        for (int k = 0; k < 36; k++) {
            if (!(room->sponges[layer] & (UINT64_C(1) << k))) continue;
            if (count++ == 0)
                at = getMonumentPosition(piece, 1 + k % 6, 2 + layer, 1 + k / 6);
        }
    }
    landmark(markers, "sponge_room", i, at, layout->decorated ? count : -1);
}

void monument_details(cJSON *result, const Piece *pieces, int count, const MonumentLayout *layout) {
    cJSON *markers = cJSON_AddArrayToObject(result, "markers");
    cJSON *building = cJSON_AddObjectToObject(result, "monument");
    int openings[MONUMENT_GRID_SIZE];
    for (int i = 0; i < MONUMENT_GRID_SIZE; i++) openings[i] = layout->cells[i].openings;
    cJSON_AddItemToObject(building, "openings", cJSON_CreateIntArray(openings, MONUMENT_GRID_SIZE));
    cJSON *rooms = cJSON_AddArrayToObject(building, "rooms");
    int elder = 0;
    for (int i = 0; i < count; i++) {
        const Piece *piece = &pieces[i];
        const MonumentRoom *room = &layout->rooms[i];
        cJSON *value = cJSON_CreateObject();
        cJSON_AddNumberToObject(value, "cell", room->cell);
        cJSON_AddNumberToObject(value, "design", piece->additionalData);
        cJSON_AddNumberToObject(value, "pillar", room->pillar);
        if (piece->type == MONUMENT_SPONGE) {
            // Each 36-bit occupancy mask fits losslessly in a JSON number.
            cJSON *masks = cJSON_AddArrayToObject(value, "sponges");
            for (int k = 0; k < 2; k++)
                cJSON_AddItemToArray(masks, cJSON_CreateNumber((double)room->sponges[k]));
            sponge_room(markers, piece, i, layout);
        } else if (piece->type == MONUMENT_CORE) {
            landmark(markers, "gold_block", i, layout->gold, 8);
        } else if (piece->type == MONUMENT_WING || piece->type == MONUMENT_PENTHOUSE) {
            landmark(markers, "elder_guardian", i, layout->guardians[elder++], 1);
        }
        cJSON_AddItemToArray(rooms, value);
    }
}

void layout_attributes(cJSON *value, const Piece *piece, int type) {
    if (type == Mansion) {
        static const char *const roles[] = {
            [MANSION_EXTERIOR] = "exterior", [MANSION_CORRIDOR] = "corridor",
            [MANSION_PARTITION] = "partition", [MANSION_ROOM] = "room",
            [MANSION_SECRET] = "secret", [MANSION_STAIRS] = "stairs",
        };
        cJSON_AddNumberToObject(value, "mirror", getMansionMirror(piece));
        cJSON_AddStringToObject(value, "role", roles[piece->type]);
        cJSON_AddNumberToObject(value, "floor", piece->depth + 1);
    } else if (type == Outpost && piece->name && !strcmp(piece->name, "pillager_outpost/watchtower")) {
        // Keep the sparse overlay in ascending world Y, Z, X order.
        cJSON *overlay = cJSON_AddArrayToObject(value, "overgrowth");
        int index = 0;
        for (int y = piece->bb0.y; y <= piece->bb1.y; y++)
            for (int z = piece->bb0.z; z <= piece->bb1.z; z++)
                for (int x = piece->bb0.x; x <= piece->bb1.x; x++, index++)
                    if (isOutpostOvergrown((Pos3){x,y,z}))
                        cJSON_AddItemToArray(overlay, cJSON_CreateNumber(index));
    }
}
