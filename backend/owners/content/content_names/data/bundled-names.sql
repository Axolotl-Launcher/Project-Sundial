-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team
-- SPDX-License-Identifier: GPL-3.0-only

INSERT INTO name (id, zh, en, abbreviations) VALUES (1, '机械动力', 'Create', '');
INSERT INTO project (reference, name_id) VALUES ('modrinth:LNytGWDc', 1), ('curseforge:328085', 1);

INSERT INTO name (id, zh, en, abbreviations) VALUES (2, '机械动力 (Fabric)', 'Create Fabric', '');
INSERT INTO project (reference, name_id) VALUES ('modrinth:Xbc0uyRg', 2), ('curseforge:624165', 2);

INSERT INTO project_pair VALUES ('modrinth:LNytGWDc', 'curseforge:328085'), ('modrinth:Xbc0uyRg', 'curseforge:624165');
