// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only


import js from "@eslint/js";
import tseslint from "typescript-eslint";

const IGNORED = [
  "node_modules/**",
  "target/**",
  "dist/**",
  ".turbo/**",
  ".codegraph*/**",
];

const projectRules = {
  "max-lines-per-function": [
    "error",
    { max: 60, skipBlankLines: true, skipComments: true },
  ],
  "max-depth": ["error", 3],
  "no-magic-numbers": ["error", { ignore: [0, 1], ignoreArrayIndexes: true }],
  "no-else-return": "error",
  "yoda": ["error", "never", { "exceptRange": true }],
  "eqeqeq": ["error", "always", { "null": "ignore" }],
  "consistent-return": "error",
  "@typescript-eslint/explicit-function-return-type": "error",
};

export default tseslint.config(
  { ignores: IGNORED },
  js.configs.recommended,
  {
    files: ["**/*.ts"],
    extends: [...tseslint.configs.strictTypeChecked],
    languageOptions: {
      parserOptions: {
        projectService: true,
        tsconfigRootDir: import.meta.dirname,
      },
    },
    rules: projectRules,
  },
  {
    files: ["eslint.config.js"],
    languageOptions: {
      sourceType: "module",
    },
  },
);
