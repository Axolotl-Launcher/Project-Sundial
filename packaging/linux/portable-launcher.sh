#!/bin/sh
# SPDX-FileCopyrightText: 2026-2027 Axolotl Team
# SPDX-License-Identifier: GPL-3.0-only

set -eu

here=$(dirname "$(readlink -f "$0")")/..

case "$(uname -m)" in
  x86_64)
    loader=ld-linux-x86-64.so.2
    multiarch=x86_64-linux-gnu
    ;;
  aarch64 | arm64)
    loader=ld-linux-aarch64.so.1
    multiarch=aarch64-linux-gnu
    ;;
  *)
    echo "unsupported machine: $(uname -m)" >&2
    exit 1
    ;;
esac

host_paths="/usr/lib/$multiarch:/usr/lib64:/usr/lib:/lib64:/lib"

AXLAUNCHER_EXECUTABLE="$here/bin/axlauncher"
export AXLAUNCHER_EXECUTABLE

if [ -d "$here/share/xkb" ]; then
  XKB_CONFIG_ROOT="$here/share/xkb"
  export XKB_CONFIG_ROOT
fi

exec "$here/lib/$loader" \
  --library-path "$here/lib:$host_paths" \
  "$here/libexec/axlauncher" "$@"
