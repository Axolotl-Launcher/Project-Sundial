// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#include "renderer.h"
#include "ops.h"
#include "loot/loot_tables.h"
#include "loot/mc_loot.h"
#include "loot/loot_table_parser.h"
#include "loot/cjson/cJSON.h"
#include <errno.h>
#include <stdlib.h>
#include <string.h>

enum { LOOT_STACK_LIMIT = 27, LOOT_SUBTABLE_LIMIT = 8, LOOT_ENCHANTMENT_LIMIT = 16 };

static void serialize_loot(cJSON *result, const LootTableContext *context, uint64_t seed) {
    LootTableState state = {0};
    set_loot_prng_type(&state, JAVA_RANDOM);
    set_loot_seed(&state, seed);
    generate_loot(context, &state);
    cJSON *items = cJSON_AddArrayToObject(result, "items");
    cJSON *unresolved = cJSON_AddArrayToObject(result, "unresolvedTables");
    int truncated = state.generated_items_truncated || context->unresolved_subtables_truncated ||
                    state.generated_item_count > LOOT_STACK_LIMIT ||
                    context->unresolved_subtable_count > LOOT_SUBTABLE_LIMIT;
    for (int i = 0; i < state.generated_item_count && i < LOOT_STACK_LIMIT; i++) {
        const ItemStack stack = state.generated_items[i];
        if (stack.count <= 0) continue;
        const char *name = get_item_name(context, stack.item);
        if (!name) continue;
        cJSON *item = cJSON_CreateObject();
        cJSON_AddStringToObject(item, "id", name);
        cJSON_AddNumberToObject(item, "count", stack.count);
        cJSON *enchantments = cJSON_AddArrayToObject(item, "enchantments");
        if (stack.enchantment_count > LOOT_ENCHANTMENT_LIMIT) truncated = 1;
        for (int e = 0; e < stack.enchantment_count && e < LOOT_ENCHANTMENT_LIMIT; e++) {
            cJSON *enchantment = cJSON_CreateObject();
            const char *name = get_enchantment_name(stack.enchantments[e].enchantment);
            cJSON_AddStringToObject(enchantment, "id", name ? name : "unknown");
            cJSON_AddNumberToObject(enchantment, "level", stack.enchantments[e].level);
            cJSON_AddItemToArray(enchantments, enchantment);
        }
        if (stack.mob_effect.duration > 0 && stack.mob_effect.effect >= 0 && stack.mob_effect.effect < EFFECT_NUM) {
            cJSON_AddStringToObject(item, "effect", MOB_EFFECTS[stack.mob_effect.effect].effect_name);
            cJSON_AddNumberToObject(item, "duration", stack.mob_effect.duration);
        }
        cJSON_AddItemToArray(items, item);
    }
    const int end = context->subtable_count + context->unresolved_subtable_count;
    for (int i = context->subtable_count; i < end && i < LOOT_SUBTABLE_LIMIT; i++) {
        cJSON_AddItemToArray(unresolved, cJSON_CreateString(context->unresolved_subtable_names[i]));
    }
    if (truncated) cJSON_ReplaceItemInObject(result, "truncated", cJSON_CreateBool(1));
}

static cJSON *roll_named(const char *name, uint64_t seed, int32_t mc) {
    const LootTableContext *context = NULL;
    int supported = init_loot_table_name(&context, name, mc) && context;
    cJSON *result = cJSON_CreateObject();
    cJSON_AddBoolToObject(result, "supported", supported);
    cJSON_AddBoolToObject(result, "truncated", 0);
    if (supported) serialize_loot(result, context, seed);
    return result;
}

char *axolotl_seed_map_named_loot(const char *name, uint64_t seed, int32_t mc) {
    cJSON *result = roll_named(name, seed, mc);
    char *json = cJSON_PrintUnformatted(result);
    cJSON_Delete(result);
    return json;
}

// Match LOOT_BATCH in the Rust owner. Only named tables from the selected
// release are allowed here. Each roll creates its own PRNG state.
cJSON *axl_named_loot_batch(const cJSON *rolls, int mc) {
    int count = cJSON_GetArraySize(rolls);
    if (!cJSON_IsArray(rolls) || count < 1 || count > 64) return NULL;
    cJSON *results = cJSON_CreateArray();
    if (!results) return NULL;
    const cJSON *row;
    cJSON_ArrayForEach(row, rolls) {
        const char *name = cJSON_GetStringValue(cJSON_GetObjectItem(row, "name"));
        const char *text = cJSON_GetStringValue(cJSON_GetObjectItem(row, "loot_seed"));
        if (!name || !*name || strlen(name) > 256 || !text || !*text || strlen(text) > 20 ||
            text[strspn(text, "0123456789")] != '\0') goto invalid;
        errno = 0;
        uint64_t seed = strtoull(text, NULL, 10);
        if (errno == ERANGE) goto invalid;
        cJSON *loot = roll_named(name, seed, mc);
        if (!loot || !cJSON_AddItemToArray(results, loot)) {
            cJSON_Delete(loot);
            goto invalid;
        }
    }
    return results;
invalid:
    cJSON_Delete(results);
    return NULL;
}

char *axolotl_seed_map_generate_loot(
    const char *table_json, size_t table_len, uint64_t seed, int32_t mc
) {
    if (!table_json || !table_len || table_len > 1024 * 1024) return NULL;
    LootTableContext context = {0};
    char *copy = malloc(table_len + 1);
    if (!copy) return NULL;
    memcpy(copy, table_json, table_len);
    copy[table_len] = '\0';
    if (init_loot_table(copy, &context, mc) != 0) {
        free(copy);
        return NULL;
    }
    free(copy);
    cJSON *result = cJSON_CreateObject();
    cJSON_AddBoolToObject(result, "supported", 1);
    cJSON_AddBoolToObject(result, "estimated", 1);
    cJSON_AddBoolToObject(result, "truncated", 0);
    serialize_loot(result, &context, seed);
    free_loot_table(&context);
    char *json = cJSON_PrintUnformatted(result);
    cJSON_Delete(result);
    return json;
}
