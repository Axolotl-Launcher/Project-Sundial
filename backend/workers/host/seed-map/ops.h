// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#ifndef AXOLOTL_SEED_MAP_OPS_H
#define AXOLOTL_SEED_MAP_OPS_H

#include "loot/cjson/cJSON.h"
#include <stdint.h>
#include "datapack.h"

void axl_drop_packs(void);
cJSON *axl_pack_layout(const cJSON *command, int mc);
cJSON *axl_resolve_packs(const cJSON *command, int mc, int flags, int inspect, DataPack **pack);

typedef struct {
    double id;
    const char *trace;
} AxlRequest;

int send_result(AxlRequest request, cJSON *result);
int send_event(AxlRequest request, const char *field, const char *json);
int number(const cJSON *command, const char *name);
cJSON *axl_named_loot_batch(const cJSON *rolls, int mc);

/* Answers one named request with an {"Event":{"reply":{"result":...}}} frame. */
int axl_dispatch(AxlRequest request, const char *op, const cJSON *command, uint64_t seed, int mc, int flags,
    int dimension);

#endif
