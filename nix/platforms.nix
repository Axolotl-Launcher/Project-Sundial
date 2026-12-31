# SPDX-FileCopyrightText: 2026-2027 Axolotl Team
# SPDX-License-Identifier: GPL-3.0-only

{
  "x86_64-linux" = {
    loaderName = "ld-linux-x86-64.so.2";
    interpreter = "/lib64/ld-linux-x86-64.so.2";
    cargoTarget = "X86_64_UNKNOWN_LINUX_GNU";
  };

  "aarch64-linux" = {
    loaderName = "ld-linux-aarch64.so.1";
    interpreter = "/lib/ld-linux-aarch64.so.1";
    cargoTarget = "AARCH64_UNKNOWN_LINUX_GNU";
  };
}
