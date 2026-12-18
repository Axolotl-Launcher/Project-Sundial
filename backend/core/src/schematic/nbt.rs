// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Typed access to dynamic tags. Unmodelled fields retain their original NBT types.
pub(super) use fastnbt::Value as NbtTag;
use fastnbt::{ByteArray, IntArray, LongArray};
use std::collections::HashMap;
pub(super) type NbtCompound = HashMap<String, NbtTag>;
pub(super) type NbtList = Vec<NbtTag>;

pub(super) fn encode_root(root: &NbtCompound, name: &str) -> Result<Vec<u8>, String> {
    let mut stream = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    fastnbt::to_writer_with_opts(&mut stream, root, fastnbt::SerOpts::new().root_name(name))
        .map_err(|e| e.to_string())?;
    stream.finish().map_err(|e| e.to_string())
}
pub(super) fn int_array(values: Vec<i32>) -> NbtTag {
    NbtTag::IntArray(IntArray::new(values))
}
pub(super) fn long_array(values: Vec<i64>) -> NbtTag {
    NbtTag::LongArray(LongArray::new(values))
}
pub(super) fn byte_array(values: Vec<i8>) -> NbtTag {
    NbtTag::ByteArray(ByteArray::new(values))
}

pub(super) trait Tag {
    fn tag(self) -> NbtTag;
}
impl Tag for NbtList {
    fn tag(self) -> NbtTag {
        NbtTag::List(self)
    }
}
impl Tag for NbtCompound {
    fn tag(self) -> NbtTag {
        NbtTag::Compound(self)
    }
}
macro_rules! scalar {
    ($($ty:ty),*) => {
        $(impl Tag for $ty {
            fn tag(self) -> NbtTag { self.into() }
        })*
    }
}
scalar!(NbtTag, String, &str, i32, i64, i16, i8, f64, f32);
pub(super) trait ListExt {
    fn push_tag(&mut self, value: impl Tag);
}
impl ListExt for NbtList {
    fn push_tag(&mut self, value: impl Tag) {
        self.push(value.tag());
    }
}

pub(super) trait Fields {
    fn put(&mut self, key: impl Into<String>, value: impl Tag);
    fn compound_mut(&mut self, key: &str) -> Result<&mut NbtCompound, ()>;
    fn list_mut(&mut self, key: &str) -> Result<&mut NbtList, ()>;
    fn compound(&self, key: &str) -> Result<&NbtCompound, ()>;
    fn list(&self, key: &str) -> Result<&NbtList, ()>;
    fn text(&self, key: &str) -> Result<&str, ()>;
    fn bytes(&self, key: &str) -> Result<&[i8], ()>;
    fn ints(&self, key: &str) -> Result<&[i32], ()>;
    fn longs(&self, key: &str) -> Result<&[i64], ()>;
    fn int(&self, key: &str) -> Result<i32, ()>;
    fn long(&self, key: &str) -> Result<i64, ()>;
    fn short(&self, key: &str) -> Result<i16, ()>;
    #[cfg(test)]
    fn byte(&self, key: &str) -> Result<i8, ()>;
}
impl Fields for NbtCompound {
    fn put(&mut self, key: impl Into<String>, value: impl Tag) {
        self.insert(key.into(), value.tag());
    }
    fn compound_mut(&mut self, key: &str) -> Result<&mut NbtCompound, ()> {
        match self.get_mut(key) {
            Some(NbtTag::Compound(v)) => Ok(v),
            _ => Err(()),
        }
    }
    fn list_mut(&mut self, key: &str) -> Result<&mut NbtList, ()> {
        match self.get_mut(key) {
            Some(NbtTag::List(v)) => Ok(v),
            _ => Err(()),
        }
    }
    fn compound(&self, key: &str) -> Result<&NbtCompound, ()> {
        match self.get(key) {
            Some(NbtTag::Compound(v)) => Ok(v),
            _ => Err(()),
        }
    }
    fn list(&self, key: &str) -> Result<&NbtList, ()> {
        match self.get(key) {
            Some(NbtTag::List(v)) => Ok(v),
            _ => Err(()),
        }
    }
    fn text(&self, key: &str) -> Result<&str, ()> {
        match self.get(key) {
            Some(NbtTag::String(v)) => Ok(v),
            _ => Err(()),
        }
    }
    fn bytes(&self, key: &str) -> Result<&[i8], ()> {
        match self.get(key) {
            Some(NbtTag::ByteArray(v)) => Ok(v),
            _ => Err(()),
        }
    }
    fn ints(&self, key: &str) -> Result<&[i32], ()> {
        match self.get(key) {
            Some(NbtTag::IntArray(v)) => Ok(v),
            _ => Err(()),
        }
    }
    fn longs(&self, key: &str) -> Result<&[i64], ()> {
        match self.get(key) {
            Some(NbtTag::LongArray(v)) => Ok(v),
            _ => Err(()),
        }
    }
    fn int(&self, key: &str) -> Result<i32, ()> {
        match self.get(key) {
            Some(NbtTag::Int(v)) => Ok(*v),
            _ => Err(()),
        }
    }
    fn long(&self, key: &str) -> Result<i64, ()> {
        match self.get(key) {
            Some(NbtTag::Long(v)) => Ok(*v),
            _ => Err(()),
        }
    }
    fn short(&self, key: &str) -> Result<i16, ()> {
        match self.get(key) {
            Some(NbtTag::Short(v)) => Ok(*v),
            _ => Err(()),
        }
    }
    #[cfg(test)]
    fn byte(&self, key: &str) -> Result<i8, ()> {
        match self.get(key) {
            Some(NbtTag::Byte(v)) => Ok(*v),
            _ => Err(()),
        }
    }
}

/// Counting tag sizes avoids allocating a second copy of the tree.
fn nbt_size(tag: &NbtTag) -> u64 {
    match tag {
        NbtTag::Byte(_) => 1,
        NbtTag::Short(_) => 2,
        NbtTag::Int(_) | NbtTag::Float(_) => 4,
        NbtTag::Long(_) | NbtTag::Double(_) => 8,
        NbtTag::ByteArray(values) => values.len() as u64,
        NbtTag::String(value) => value.len() as u64,
        NbtTag::List(list) => list_size(list),
        NbtTag::Compound(compound) => compound_size(compound),
        NbtTag::IntArray(values) => values.len() as u64 * 4,
        NbtTag::LongArray(values) => values.len() as u64 * 8,
    }
}

pub(super) fn compound_size(compound: &NbtCompound) -> u64 {
    compound
        .iter()
        .map(|(key, tag)| key.len() as u64 + 1 + nbt_size(tag))
        .sum()
}

pub(super) fn list_size(list: &NbtList) -> u64 {
    list.iter().map(nbt_size).sum::<u64>() + 5
}
