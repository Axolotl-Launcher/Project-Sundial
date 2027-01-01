// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use serde_json::{Value, json};

fn release(id: &str, channel: &str, loader: &str, day: u8) -> Value {
    json!({
        "id": id, "project_id": "dep", "name": id, "version_number": id,
        "version_type": channel, "date_published": format!("2026-02-{day:02}T00:00:00Z"),
        "downloads": 0, "game_versions": ["1.21.1"], "loaders": [loader], "dependencies": [],
        "files": [{"hashes": {"sha1": "a9993e364706816aba3e25717850c26c9cd0d89d"},
            "url": "https://cdn.modrinth.com/mod.jar", "filename": format!("{id}.jar"),
            "primary": true, "size": 3}]
    })
}

pub fn cases() -> Vec<(&'static str, Vec<Value>)> {
    let alpha = release("alpha", "alpha", "quilt", 3);
    let beta = release("beta", "beta", "quilt", 2);
    let fabric = release("fabric", "release", "fabric", 4);
    let native = release("native", "release", "quilt", 1);
    let mut tied = release("z", "release", "quilt", 1);
    tied["date_published"] = json!("2026-02-01T01:00:00+01:00");
    let mut ambiguous = release("a", "release", "quilt", 5);
    ambiguous["files"][0]["primary"] = json!(false);
    let mut sole = native.clone();
    sole["files"][0]["primary"] = json!(false);
    let second = ambiguous["files"][0].clone();
    ambiguous["files"].as_array_mut().unwrap().push(second);
    let mut cases = vec![
        ("beta", vec![alpha.clone(), beta.clone()]),
        ("alpha", vec![alpha]),
        ("fabric", vec![beta, fabric.clone()]),
        ("native", vec![fabric, native.clone()]),
        ("native", vec![native, tied]),
        ("native", vec![sole, ambiguous]),
    ];
    for (id, mut versions) in cases.clone() {
        versions.reverse();
        cases.push((id, versions));
    }
    cases
}
