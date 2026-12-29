// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Compare the embedded color runs with both Java block-state formats.
//! A local set of server jars extends the check to the complete release history.

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    env,
    error::Error,
    fs,
    io::{Cursor, Read},
    path::Path,
};
use xz2::write::XzEncoder;
use zip::ZipArchive;

use super::{BlockShape, Snapshot, colors};

pub(super) type Result<T> = std::result::Result<T, Box<dyn Error>>;
type Server = ZipArchive<Cursor<Vec<u8>>>;
const VERSIONS: &[(&str, i32)] = &[
    ("1.11.2", 11100),
    ("1.12.2", 11200),
    ("1.13.2", 11300),
    ("1.14.4", 11400),
    ("1.15.2", 11500),
    ("1.16.1", 11601),
    ("1.16.5", 11605),
    ("1.17.1", 11700),
    ("1.18.2", 11800),
    ("1.19.2", 11902),
    ("1.19.4", 11904),
    ("1.20.6", 12000),
    ("1.21.1", 12101),
    ("1.21.3", 12103),
    ("1.21.4", 12104),
    ("1.21.5", 12105),
    ("1.21.6", 12106),
    ("1.21.9", 12109),
    ("1.21.11", 12111),
    ("26.1", 260100),
    ("26.2", 260200),
    ("26.3", 260300),
    ("26.4", 260400),
];

#[derive(Deserialize)]
struct Structure {
    size: [i32; 3],
    palette: Vec<State>,
    blocks: Vec<Block>,
}

#[derive(Deserialize)]
struct State {
    // Block states before Java 26.3 store the ID in Name.
    #[serde(alias = "Name")]
    id: String,
    #[serde(default, alias = "Properties")]
    properties: HashMap<String, String>,
}

#[derive(Deserialize)]
struct Block {
    pos: [i32; 3],
    state: usize,
    nbt: Option<Tag>,
}

#[derive(Deserialize)]
struct Tag {
    final_state: Option<String>,
    metadata: Option<String>,
}

#[derive(Default, Serialize)]
struct Pack {
    colors: Vec<[u8; 3]>,
    shapes: BTreeMap<u16, BlockShape>,
    templates: BTreeMap<String, Vec<Snapshot>>,
    #[serde(skip)]
    indices: HashMap<BlockShape, HashMap<String, u16>>,
}

fn server(file: &Path) -> Result<Server> {
    let mut jar = ZipArchive::new(Cursor::new(fs::read(file)?))?;
    let mut inner = None;
    for name in jar.file_names() {
        let name = name?;
        if name.starts_with("META-INF/versions/") && name.ends_with(".jar") {
            inner = Some(name.into_owned());
            break;
        }
    }
    if let Some(name) = inner {
        let mut bytes = Vec::new();
        jar.by_name(&name)?.read_to_end(&mut bytes)?;
        return Ok(ZipArchive::new(Cursor::new(bytes))?);
    }
    Ok(jar)
}

fn template_path(entry: &str) -> Option<String> {
    if let Some(label) = entry
        .strip_prefix("assets/minecraft/structures/mansion/")
        .and_then(|entry| entry.strip_suffix(".nbt"))
    {
        let suffix = match label {
            "carpet_south" | "carpet_west" | "indoors_door" | "indoors_wall" => "_1",
            _ => "",
        };
        return Some(format!("woodland_mansion/{label}{suffix}"));
    }
    let name = entry
        .strip_prefix("data/minecraft/structure/")
        .or_else(|| entry.strip_prefix("data/minecraft/structures/"))?
        .strip_suffix(".nbt")?;
    let (family, _) = name.split_once('/')?;
    if matches!(
        name,
        "pillager_outpost/base_plate" | "pillager_outpost/feature_plate"
    ) {
        return None;
    }
    matches!(
        family,
        "village"
            | "bastion"
            | "ancient_city"
            | "trial_chambers"
            | "woodland_mansion"
            | "pillager_outpost"
            | "trail_ruins"
    )
    .then(|| name.to_owned())
}

// Before the flattening, wood and textile variants lived in the block state.
fn flatten(state: &mut State) {
    let name = state.id.trim_start_matches("minecraft:");
    let (key, material) = match name {
        "planks" => ("variant", "planks"),
        "log" | "log2" => ("variant", "log"),
        "leaves" | "leaves2" => ("variant", "leaves"),
        "wooden_slab" => ("variant", "slab"),
        "wool" | "carpet" | "stained_glass" => ("color", name),
        _ => return,
    };
    if let Some(variant) = state.properties.get(key) {
        let prefix = if variant == "silver" {
            "light_gray"
        } else {
            variant
        };
        state.id = format!("minecraft:{prefix}_{material}");
    }
}

const DIRECTIONS: [&str; 4] = ["north", "east", "south", "west"];

fn geometry(state: &State) -> BlockShape {
    let name = state.id.trim_start_matches("minecraft:");
    let property = |key: &str| state.properties.get(key).map_or("", String::as_str);
    let connections = || {
        DIRECTIONS
            .iter()
            .enumerate()
            .filter(|(_, side)| property(side) == "true")
            .fold(0, |mask, (i, _)| mask | 1 << i)
    };
    match name {
        "chain" | "iron_chain" if property("axis") == "y" => BlockShape::Chain,
        "iron_bars" => BlockShape::Bars(connections()),
        _ if name.ends_with("_pane") => BlockShape::Pane(connections()),
        _ if name.ends_with("_fence") => BlockShape::Fence(connections()),
        _ if name.ends_with("_carpet") => BlockShape::Carpet,
        _ if name.ends_with("_slab") => match (property("type"), property("half")) {
            ("double", _) => BlockShape::Cube,
            ("top", _) | (_, "top") => BlockShape::UpperSlab,
            _ => BlockShape::LowerSlab,
        },
        _ if name.ends_with("_stairs") => {
            let Some(facing) = DIRECTIONS
                .iter()
                .position(|side| *side == property("facing"))
            else {
                return BlockShape::Cube;
            };
            // A north-facing stair rises along its north-west and north-east quarters.
            let north: u8 = match property("shape") {
                "outer_left" => 0b1000,
                "outer_right" => 0b0001,
                "inner_left" => 0b1101,
                "inner_right" => 0b1011,
                _ => 0b1001,
            };
            let corners = ((north << facing) | (north >> (4 - facing))) & 15;
            BlockShape::Stairs {
                corners,
                inverted: property("half") == "top",
            }
        }
        _ => BlockShape::Cube,
    }
}

impl Pack {
    fn index(
        &mut self,
        block: &str,
        shape: BlockShape,
        ignore_air: bool,
        colors: &colors::Colors,
    ) -> Result<u16> {
        let name = block.trim_start_matches("minecraft:");
        match name {
            "structure_void" | "structure_block" => return Ok(0),
            "air" | "cave_air" | "void_air" => return Ok(u16::from(!ignore_air)),
            _ => {}
        }
        let entries = self.indices.entry(shape).or_default();
        if let Some(&index) = entries.get(name) {
            return Ok(index);
        }
        // Reserve 0 for no change and 1 for clearing previously placed blocks.
        let index = u16::try_from(self.colors.len() + 2)?;
        entries.insert(name.to_owned(), index);
        if shape != BlockShape::Cube {
            self.shapes.insert(index, shape);
        }
        self.colors.push(colors.rgb(name));
        Ok(index)
    }
}

fn record(
    pack: &mut Pack,
    name: &str,
    since: i32,
    mut data: Structure,
    colors: &colors::Colors,
) -> Result<()> {
    let size = data.size;
    if size.iter().any(|n| !(1..=48).contains(n)) {
        return Err(format!("Invalid template size {size:?} for {name}").into());
    }
    let [width, height, depth] = size;
    let mut cells = vec![0; usize::try_from(width * height * depth)?];
    if since < 11300 {
        data.palette.iter_mut().for_each(flatten);
    }
    let palette = &data.palette;
    let shapes: Vec<_> = palette.iter().map(geometry).collect();
    let ignore_air = name.starts_with("village/") || name.starts_with("pillager_outpost/");
    for block in data.blocks {
        let [x, y, z] = block.pos;
        if (0..3).any(|i| !(0..size[i]).contains(&block.pos[i])) {
            return Err(format!("Invalid position in {name}").into());
        }
        let mut id = palette
            .get(block.state)
            .ok_or("Invalid palette index")?
            .id
            .as_str();
        if id == "minecraft:jigsaw" {
            let state = block
                .nbt
                .as_ref()
                .and_then(|tag| tag.final_state.as_deref())
                .unwrap_or("air");
            id = state.split_once('[').map_or(state, |(kind, _)| kind);
        } else if id == "minecraft:structure_block"
            && block
                .nbt
                .as_ref()
                .and_then(|tag| tag.metadata.as_deref())
                .is_some_and(|tag| tag.starts_with("Chest"))
        {
            id = "minecraft:chest";
        }
        let index = usize::try_from(x + width * (z + depth * y))?;
        cells[index] = pack.index(id, shapes[block.state], ignore_air, colors)?;
    }
    let runs = cells
        .chunk_by(|a, b| a == b)
        .map(|group| Ok((u32::try_from(group.len())?, group[0])))
        .collect::<Result<Vec<_>>>()?;
    let snapshots = pack.templates.entry(name.to_owned()).or_default();
    if snapshots
        .last()
        .is_none_or(|last| last.size != size || last.runs != runs)
    {
        snapshots.push(Snapshot { since, size, runs });
    }
    Ok(())
}

fn add_version(
    pack: &mut Pack,
    mut jar: Server,
    version: i32,
    colors: &colors::Colors,
) -> Result<()> {
    let mut entries = Vec::new();
    for entry in jar.file_names() {
        let entry = entry?;
        if let Some(name) = template_path(&entry) {
            entries.push((entry.to_string(), name));
        }
    }
    if entries.is_empty() {
        return Err(format!("No jigsaw structures for {version}").into());
    }
    entries.sort();
    for (entry, name) in entries {
        let mut bytes = Vec::new();
        GzDecoder::new(jar.by_name(&entry)?).read_to_end(&mut bytes)?;
        let data = fastnbt::from_bytes(&bytes).map_err(|error| format!("{entry}: {error}"))?;
        record(pack, &name, version, data, colors)?;
    }
    Ok(())
}

fn verify_sources(folder: &Path, assets: &Path, colors: &colors::Colors) -> Result<()> {
    let mut expected = Pack::default();
    for &(label, version) in VERSIONS {
        let path = folder.join(format!("{label}.jar"));
        add_version(&mut expected, server(&path)?, version, colors)?;
    }
    if env::var_os("AXLAUNCHER_UPDATE_JIGSAW").is_some_and(|v| v == "1") {
        let mut encoder = XzEncoder::new(Vec::new(), 9);
        serde_json::to_writer(&mut encoder, &expected)?;
        fs::write(assets.join("jigsaw.xz"), encoder.finish()?)?;
        return Ok(());
    }
    let actual = super::pack()?;
    assert_eq!(expected.colors, actual.colors);
    assert_eq!(expected.shapes.len(), actual.shapes.len());
    for (index, shape) in expected.shapes {
        assert_eq!(shape, actual.shapes[&index]);
    }
    assert_eq!(expected.templates.len(), actual.templates.len());
    for (name, snapshots) in expected.templates {
        assert_eq!(snapshots, actual.templates[&name], "{name}");
    }
    Ok(())
}

#[test]
fn source_templates_match_the_preview() -> Result<()> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/assets");
    let colors = colors::Colors::load(&assets.join("1.21.11/structures.xz"))?;
    let name = "bastion/blocks/gold";
    let mut sample = Pack::default();
    for (key, version) in [("Name", 11601), ("id", 260300)] {
        let nbt = serde_json::json!({
            "size": [1,1,1],
            "palette": [{(key): "minecraft:gold_block"}],
            "blocks": [{"state":0, "pos":[0,0,0]}]
        });
        let data = fastnbt::from_bytes(&fastnbt::to_bytes(&nbt)?)?;
        record(&mut sample, name, version, data, &colors)?;
    }
    let bundled = super::pack()?;
    let gold = &bundled.templates[name][0];
    assert_eq!(sample.templates[name].len(), 1);
    assert_eq!(sample.templates[name][0].runs, [(1, 2)]);
    assert_eq!(gold.size, [1, 1, 1]);
    assert_eq!(
        sample.colors[0],
        bundled.colors[usize::from(gold.runs[0].1 - 2)]
    );
    if let Some(folder) = env::var_os("AXLAUNCHER_JIGSAW_JARS") {
        verify_sources(Path::new(&folder), &assets, &colors)?;
    }
    Ok(())
}
