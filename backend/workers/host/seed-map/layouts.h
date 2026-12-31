// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#ifndef AXOLOTL_SEED_MAP_LAYOUTS_H
#define AXOLOTL_SEED_MAP_LAYOUTS_H

#include "features/mansion.h"
#include "features/monument.h"
#include "loot/cjson/cJSON.h"

cJSON *layout_position(int x, int y, int z);
void layout_seed(cJSON *value, uint64_t seed);

void layout_markers(cJSON *result, cJSON *containers, const Piece *pieces,
                    const JigsawOptions *options, int type);
void monument_details(cJSON *result, const Piece *pieces, int count, const MonumentLayout *layout);
void layout_attributes(cJSON *value, const Piece *piece, int type);

#endif
