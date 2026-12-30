#!/bin/sh
# SPDX-FileCopyrightText: 2026 Axolotl Team
# SPDX-License-Identifier: GPL-3.0-only

set -eu

here=$(dirname "$(readlink -f "$0")")

exec "$here/bin/axlauncher" "$@"
