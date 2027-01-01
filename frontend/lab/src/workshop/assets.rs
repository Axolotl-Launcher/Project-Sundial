// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::containers::{self, SIDES, plane};
use super::{State, camera::*};
use axlauncher_render::structure::Face;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, Weak};

pub(super) struct Assets {
    atlas: image::RgbaImage,
    states: Value,
    models: Value,
    layout: Value,
    names: Value,
    defaults: Value,
    blocks: Vec<State>,
}
fn short(s: &str) -> &str {
    s.strip_prefix("minecraft:").unwrap_or(s)
}
fn number(v: &Value) -> f32 {
    v.as_f64().unwrap_or_default() as f32
}
fn point(v: &Value) -> V {
    std::array::from_fn(|i| number(&v[i]) / 16.)
}
fn matches(state: &State, k: &str, values: &str) -> bool {
    state
        .properties
        .get(k)
        .is_some_and(|s| values.split('|').any(|v| s == v))
}
fn applies(state: &State, when: &Value) -> bool {
    when.as_object().is_none_or(|map| {
        map.iter().all(|(key, v)| match key.as_str() {
            "OR" => v
                .as_array()
                .is_some_and(|a| a.iter().any(|x| applies(state, x))),
            "AND" => v
                .as_array()
                .is_some_and(|a| a.iter().all(|x| applies(state, x))),
            _ => matches(state, key, v.as_str().unwrap_or_default()),
        })
    })
}
impl Assets {
    #[cfg(test)]
    pub fn atlas(&self) -> &image::RgbaImage {
        &self.atlas
    }
    pub fn gpu(&self) -> Option<axlauncher_render::structure::Structure> {
        axlauncher_render::structure::Structure::new(self.atlas.width(), &self.atlas)
    }
    pub fn replacements<'a>(&'a self, palette: &'a [State]) -> impl Iterator<Item = &'a State> {
        let mut seen = BTreeSet::new();
        palette
            .iter()
            .chain(&self.blocks)
            .filter(move |s| !s.name.ends_with(":air") && seen.insert(s.key()))
    }
    pub fn raster<'a>(
        &self,
        size: [u32; 2],
        view: axlauncher_render::structure::View,
        faces: impl Iterator<Item = &'a Face>,
    ) -> Vec<u8> {
        super::software::render(size, view, faces, &self.atlas)
    }
    pub fn opaque(&self, face: Face, u: f32, v: f32) -> bool {
        super::software::sample(&self.atlas, face, u, v).is_some()
    }
    pub(super) fn get() -> Result<Arc<Self>, String> {
        static LIVE: Mutex<Weak<Assets>> = Mutex::new(Weak::new());
        let mut live = LIVE.lock().map_err(|e| e.to_string())?;
        if let Some(assets) = live.upgrade() {
            return Ok(assets);
        }
        let assets = Arc::new(Self::load()?);
        *live = Arc::downgrade(&assets);
        Ok(assets)
    }
    fn load() -> Result<Self, String> {
        let json = |bytes: &[u8]| {
            serde_json::from_reader::<_, Value>(xz2::read::XzDecoder::new(bytes))
                .map_err(|e| e.to_string())
        };
        let states = json(include_bytes!(env!("LAB_WORKSHOP_STATE_INDEX")))?;
        let defaults = json(include_bytes!(env!("LAB_WORKSHOP_PROPERTY_DEFAULTS")))?;
        let blocks = states
            .as_object()
            .into_iter()
            .flat_map(|m| m.keys())
            .map(|id| State {
                name: format!("minecraft:{id}"),
                properties: properties(&defaults[id]),
            })
            .collect();
        let mut atlas = image::load_from_memory(include_bytes!("assets/texture-atlas.webp"))
            .map_err(|e| e.to_string())?
            .into_rgba8();
        let bubble = image::load_from_memory(include_bytes!("assets/particle-bubble.png"))
            .map_err(|e| e.to_string())?
            .into_rgba8();
        let (width, height) = atlas.dimensions();
        let mut bytes = atlas.into_raw();
        bytes.resize((width * (height + bubble.height()) * 4) as usize, 0);
        atlas = image::RgbaImage::from_raw(width, height + bubble.height(), bytes)
            .ok_or("Invalid atlas dimensions")?;
        image::imageops::replace(&mut atlas, &bubble, 0, height.into());
        Ok(Self {
            atlas,
            blocks,
            states,
            defaults,
            models: json(include_bytes!(env!("LAB_WORKSHOP_MODEL_INDEX")))?,
            layout: json(include_bytes!(env!("LAB_WORKSHOP_TEXTURE_LAYOUT")))?,
            names: json(include_bytes!(env!("LAB_WORKSHOP_NAME_INDEX")))?,
        })
    }
    pub fn name<'a>(&'a self, id: &'a str, chinese: bool) -> &'a str {
        let locale = if chinese { "zh_cn" } else { "en_us" };
        self.names[locale][format!("block.{}", id.replace(':', "."))]
            .as_str()
            .unwrap_or(id)
    }
    pub fn values(&self, state: &State, key: &str) -> BTreeSet<String> {
        match (short(&state.name), key) {
            ("redstone_wire", "power") => return (0..=15).map(|n| n.to_string()).collect(),
            ("redstone_wire", "east" | "west" | "south" | "north") => {
                return ["none", "side", "up"].map(String::from).into();
            }
            ("chest" | "trapped_chest" | "ender_chest", "facing") => {
                return ["east", "west", "south", "north"].map(String::from).into();
            }
            _ => {}
        }
        let definition = &self.states[short(&state.name)];
        let mut choices = property_values(definition, key);
        if let Some(value) = state.properties.get(key) {
            choices.insert(value.clone());
        }
        if matches!(
            state.properties.get(key).map(String::as_str),
            Some("true" | "false")
        ) {
            choices.extend(["true".into(), "false".into()]);
        }
        choices
    }
    pub fn geometry(&self, state: &State) -> Vec<Face> {
        let id = short(&state.name);
        if matches!(
            state.name.as_str(),
            "minecraft:light" | "minecraft:barrier" | "minecraft:structure_void"
        ) {
            return Vec::new();
        }
        if matches!(id, "end_portal" | "end_gateway") {
            return self.portal(id);
        }
        let definition = &self.states[id];
        let mut result = Vec::new();
        let mut complete = State {
            name: state.name.clone(),
            properties: properties(&self.defaults[id]),
        };
        complete.properties.extend(state.properties.clone());
        if let Some(variants) = definition["variants"].as_object()
            && let Some((_, variant)) = variants.iter().find(|(key, _)| {
                key.split(',')
                    .filter_map(|s| s.split_once('='))
                    .all(|(k, v)| matches(&complete, k, v))
            })
        {
            self.model(variant, id, &mut result);
        }
        for part in definition["multipart"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| applies(&complete, &p["when"]))
        {
            self.model(&part["apply"], id, &mut result);
        }
        if result.is_empty() {
            result = containers::geometry(id, &complete.properties, &self.layout);
        }
        if result.is_empty() {
            self.cube(id, &mut result);
        }
        if id == "redstone_wire" {
            tint_dust(&complete, &mut result);
        }
        if state
            .properties
            .get("waterlogged")
            .is_some_and(|s| s == "true")
        {
            self.cube("water", &mut result);
        }
        result
    }
    fn portal(&self, id: &str) -> Vec<Face> {
        let (sides, bottom, top) = if id == "end_gateway" {
            (SIDES.as_slice(), 0., 1.)
        } else {
            (["up", "down"].as_slice(), 6. / 16., 13. / 16.)
        };
        let rect = &self.layout["entity/end_portal/end_portal"];
        sides
            .iter()
            .map(|side| {
                let mut face = plane(side, [0., bottom, 0.], [1., top, 1.]);
                face.portal = 1;
                face.uv = texture_rect(rect, &Value::Null);
                face
            })
            .collect()
    }
    fn cube(&self, id: &str, out: &mut Vec<Face>) {
        let texture = match id {
            "water" | "bubble_column" => "water_still",
            "lava" => "lava_still",
            _ => id,
        };
        for side in SIDES {
            let mut face = plane(side, [0.; 3], [1.; 3]);
            self.paint(&mut face, id, &format!("block/{texture}"), &Value::Null);
            out.push(face);
        }
    }
    fn model(&self, variant: &Value, id: &str, out: &mut Vec<Face>) {
        let variant = variant.get(0).unwrap_or(variant);
        let (textures, elements) = resolve_model(&self.models, variant);
        for element in elements {
            add_element(self, element, &textures, id, variant, out);
        }
    }
    fn paint(&self, face: &mut Face, id: &str, texture: &str, desc: &Value) {
        let rect = &self.layout[texture];
        let mut tint = [255; 4];
        if rect.is_null() {
            tint = [172, 136, 193, 255];
            face.uv = [-1.; 4];
        } else {
            face.uv = texture_rect(rect, desc);
        }
        if texture.contains("water_") {
            tint = [72, 137, 244, 155];
        } else if id.contains("glass") || id == "ice" {
            tint[3] = 165;
        } else if desc["tintindex"].is_number() {
            tint = [133, 190, 81, 255];
        }
        face.tint = tint;
        for _ in 0..number(&desc["rotation"]) as usize / 90 {
            let a = face.across;
            face.origin = add(face.origin, a);
            face.across = face.down;
            face.down = mul(a, -1.);
        }
    }
}
fn properties(v: &Value) -> BTreeMap<String, String> {
    v.as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
        .collect()
}
fn rotate(face: &mut Face, variant: &Value, rot: &Value) {
    let axis = match rot["axis"].as_str() {
        Some("x") => 0,
        Some("y") => 1,
        _ => 2,
    };
    for (axis, degrees, pivot) in [
        (axis, number(&rot["angle"]), point(&rot["origin"])),
        (0, -number(&variant["x"]), [0.5; 3]),
        (1, -number(&variant["y"]), [0.5; 3]),
    ] {
        if degrees == 0. {
            continue;
        }
        let (s, c) = degrees.to_radians().sin_cos();
        let a = (axis + 1) % 3;
        let b = (axis + 2) % 3;
        let turn = |mut v: V| {
            (v[a], v[b]) = (v[a] * c - v[b] * s, v[b] * c + v[a] * s);
            v
        };
        face.origin = add(pivot, turn(sub(face.origin, pivot)));
        face.across = turn(face.across);
        face.down = turn(face.down);
    }
}

fn tint_dust(state: &State, faces: &mut [Face]) {
    let power = state
        .properties
        .get("power")
        .and_then(|v| v.parse::<u8>().ok())
        .unwrap_or_default();
    let level = f32::from(power.min(15)) / 15.;
    let red = if power == 0 { 0.3 } else { 0.4 + 0.6 * level };
    let green = level * level * 0.7 - 0.5;
    for face in faces {
        face.tint = [(red * 255.) as u8, (green * 255.) as u8, 0, 255];
    }
}
fn texture_rect(rect: &Value, desc: &Value) -> [f32; 4] {
    let [u, v, r, b] = if desc["uv"].is_array() {
        std::array::from_fn(|i| number(&desc["uv"][i]))
    } else {
        [0., 0., 16., 16.]
    };
    let scale = number(&rect[2]) / 16.;
    [
        number(&rect[0]) + u * scale,
        number(&rect[1]) + v * scale,
        (r - u) * scale,
        (b - v) * scale,
    ]
}
fn property_values(definition: &Value, key: &str) -> BTreeSet<String> {
    let mut choices: BTreeSet<_> = definition["variants"]
        .as_object()
        .into_iter()
        .flat_map(|v| v.keys())
        .flat_map(|variant| variant.split(','))
        .filter_map(|p| p.split_once('='))
        .filter(|(property, _)| *property == key)
        .map(|(_, value)| value.to_owned())
        .collect();
    for part in definition["multipart"].as_array().into_iter().flatten() {
        if let Some(v) = part["when"][key].as_str() {
            choices.extend(v.split('|').map(str::to_owned));
        }
    }
    choices
}
fn resolve_model<'a>(
    models: &'a Value,
    variant: &'a Value,
) -> (BTreeMap<&'a str, &'a str>, &'a [Value]) {
    let mut name = variant["model"].as_str();
    let mut textures = BTreeMap::new();
    let mut elements = None;
    for _ in 0..16 {
        let Some(key) = name else { break };
        let model = &models[short(key)];
        for (key, value) in model["textures"].as_object().into_iter().flatten() {
            textures.entry(key.as_str()).or_insert(
                value
                    .as_str()
                    .or_else(|| value["sprite"].as_str())
                    .unwrap_or_default(),
            );
        }
        elements = elements.or_else(|| model["elements"].as_array());
        name = model["parent"].as_str();
    }
    (textures, elements.map_or(&[][..], Vec::as_slice))
}
fn add_element(
    assets: &Assets,
    element: &Value,
    textures: &BTreeMap<&str, &str>,
    id: &str,
    variant: &Value,
    out: &mut Vec<Face>,
) {
    for side in SIDES {
        let desc = &element["faces"][side];
        let Some(mut texture) = desc["texture"].as_str() else {
            continue;
        };
        texture = resolve_texture(texture, textures);
        if short(texture) == "block/redstone_dust_overlay" {
            continue;
        }
        let mut face = plane(side, point(&element["from"]), point(&element["to"]));
        assets.paint(&mut face, id, short(texture), desc);
        rotate(&mut face, variant, &element["rotation"]);
        out.push(face);
    }
}
fn resolve_texture<'a>(mut texture: &'a str, textures: &BTreeMap<&str, &'a str>) -> &'a str {
    for _ in 0..12 {
        let Some(key) = texture.strip_prefix('#') else {
            break;
        };
        texture = textures.get(key).copied().unwrap_or_default();
    }
    texture
}
