// SPDX-License-Identifier: GPL-3.0-or-later
//! MSTS terrain tile metadata and sample-grid reader, ported from Open Rails
//! TerrainFile.cs, TerrainAltitudeFile.cs and TerrainFlagsFile.cs.

#![forbid(unsafe_code)]

use openrails_sbr::{SbrFile, SbrPayload};
use std::error::Error;
use std::fmt;

const MAX_RECORDS: usize = 1_000_000;
const TERRAIN: u32 = 136;
const ERR_THRESHOLD_SCALE: u32 = 137;
const ALWAYS_SELECT_MAX_DISTANCE: u32 = 138;
const SAMPLES: u32 = 139;
const NSAMPLES: u32 = 140;
const SAMPLE_ROTATION: u32 = 141;
const SAMPLE_FLOOR: u32 = 142;
const SAMPLE_SCALE: u32 = 143;
const SAMPLE_SIZE: u32 = 144;
const SAMPLE_YBUFFER: u32 = 146;
const SAMPLE_EBUFFER: u32 = 147;
const SAMPLE_NBUFFER: u32 = 148;
const SHADERS: u32 = 151;
const SHADER: u32 = 152;
const TEXSLOTS: u32 = 153;
const TEXSLOT: u32 = 154;
const UVCALCS: u32 = 155;
const UVCALC: u32 = 156;
const PATCHES: u32 = 157;
const PATCHSETS: u32 = 158;
const PATCHSET: u32 = 159;
const PATCHSET_DISTANCE: u32 = 160;
const PATCHSET_NPATCHES: u32 = 161;
const PATCHSET_PATCHES: u32 = 163;
const PATCHSET_PATCH: u32 = 164;
const WATER_HEIGHT_OFFSET: u32 = 251;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TerrainError {
    pub file_name: String,
    pub byte_offset: usize,
    pub message: String,
}
impl fmt::Display for TerrainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:byte {}: {}",
            self.file_name, self.byte_offset, self.message
        )
    }
}
impl Error for TerrainError {}

#[derive(Clone, Debug, PartialEq)]
pub struct TerrainFile {
    pub error_threshold_scale: f32,
    pub water_height_offset: Option<[f32; 4]>,
    pub always_select_max_distance: f32,
    pub samples: Option<TerrainSamples>,
    pub shaders: Vec<TerrainShader>,
    pub patch_sets: Vec<TerrainPatchSet>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainSamples {
    pub sample_count: usize,
    pub rotation: f32,
    pub floor: f32,
    pub scale: f32,
    pub size: f32,
    pub y_buffer: Option<String>,
    pub e_buffer: Option<String>,
    pub n_buffer: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainShader {
    pub name: String,
    pub texture_slots: Vec<TerrainTextureSlot>,
    pub uv_calculations: Vec<TerrainUvCalculation>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TerrainTextureSlot {
    pub file_name: String,
    pub a: i32,
    pub b: i32,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TerrainUvCalculation {
    pub a: i32,
    pub b: i32,
    pub c: i32,
    pub d: i32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainPatchSet {
    pub distance: i32,
    pub patches_per_side: usize,
    pub patches: Vec<TerrainPatch>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainPatch {
    pub flags: u32,
    pub center_x: f32,
    pub average_y: f32,
    pub center_z: f32,
    pub factor_y: f32,
    pub range_y: f32,
    pub radius_m: f32,
    pub shader_index: i32,
    pub texture_x: f32,
    pub texture_y: f32,
    pub texture_w: f32,
    pub texture_b: f32,
    pub texture_c: f32,
    pub texture_h: f32,
    pub error_bias: f32,
}
impl TerrainPatch {
    pub fn water_enabled(&self) -> bool {
        self.flags & 0xC0 != 0
    }
    pub fn drawing_enabled(&self) -> bool {
        self.flags & 1 == 0
    }
}
impl TerrainPatchSet {
    pub fn patch(&self, x: usize, z: usize) -> Option<&TerrainPatch> {
        if x >= self.patches_per_side || z >= self.patches_per_side {
            return None;
        }
        self.patches
            .get(z.checked_mul(self.patches_per_side)?.checked_add(x)?)
    }
}

impl TerrainFile {
    pub fn parse(
        bytes: impl Into<Vec<u8>>,
        file_name: impl Into<String>,
    ) -> Result<Self, TerrainError> {
        Self::parse_shared(std::sync::Arc::from(bytes.into()), file_name)
    }

    pub fn parse_shared(
        bytes: std::sync::Arc<[u8]>,
        file_name: impl Into<String>,
    ) -> Result<Self, TerrainError> {
        let file_name = file_name.into();
        let file =
            SbrFile::open_shared(bytes, file_name.clone()).map_err(|e| from_sbr(&file_name, e))?;
        let SbrPayload::Binary(mut root) = file.payload else {
            return Err(error(
                &file_name,
                0,
                "terrain file must use SIMISA binary content",
            ));
        };
        let mut terrain = root.read_sub_block().map_err(|e| from_sbr(&file_name, e))?;
        expect(&file_name, &terrain, TERRAIN, "terrain")?;
        let mut parsed = Self {
            error_threshold_scale: 1.0,
            water_height_offset: None,
            always_select_max_distance: 0.0,
            samples: None,
            shaders: Vec::new(),
            patch_sets: Vec::new(),
        };
        while !terrain.end_of_block() {
            let mut block = terrain
                .read_sub_block()
                .map_err(|e| from_sbr(&file_name, e))?;
            match block.id() {
                Some(ERR_THRESHOLD_SCALE) => {
                    parsed.error_threshold_scale =
                        block.read_f32().map_err(|e| from_sbr(&file_name, e))?
                }
                Some(WATER_HEIGHT_OFFSET) => {
                    let mut values = [0.0; 4];
                    for value in &mut values {
                        if !block.end_of_block() {
                            *value = block.read_f32().map_err(|e| from_sbr(&file_name, e))?;
                        }
                    }
                    parsed.water_height_offset = Some(values);
                }
                Some(ALWAYS_SELECT_MAX_DISTANCE) => {
                    parsed.always_select_max_distance =
                        block.read_f32().map_err(|e| from_sbr(&file_name, e))?
                }
                Some(SAMPLES) => parsed.samples = Some(read_samples(&file_name, &mut block)?),
                Some(SHADERS) => parsed.shaders = read_shaders(&file_name, &mut block)?,
                Some(PATCHES) => parsed.patch_sets = read_patch_sets(&file_name, &mut block)?,
                _ => block.skip(),
            }
        }
        terrain.verify_end_of_block();
        root.verify_end_of_block();
        Ok(parsed)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TerrainTile {
    pub metadata: TerrainFile,
    pub elevation: Option<ElevationGrid>,
    pub flags: Option<TerrainFlagsGrid>,
}
impl TerrainTile {
    /// Convert a raw Y-buffer sample to world-space elevation in metres.
    pub fn elevation_meters(&self, x: usize, z: usize) -> Option<f32> {
        let raw = self.elevation.as_ref()?.get(x, z)?;
        let samples = self.metadata.samples.as_ref()?;
        Some(f32::from(raw) * samples.scale + samples.floor)
    }

    /// Missing F-buffers mean all vertices remain visible, matching Open Rails.
    pub fn is_vertex_hidden(&self, x: usize, z: usize) -> bool {
        self.flags
            .as_ref()
            .and_then(|flags| flags.is_vertex_hidden(x, z))
            .unwrap_or(false)
    }

    pub fn from_buffers(
        metadata: TerrainFile,
        y_buffer: Option<&[u8]>,
        e_buffer: Option<&[u8]>,
    ) -> Result<Self, TerrainError> {
        let sample_count = metadata
            .samples
            .as_ref()
            .map_or(0, |samples| samples.sample_count);
        let elevation = y_buffer
            .map(|bytes| ElevationGrid::parse(bytes, sample_count))
            .transpose()?;
        let flags = e_buffer
            .map(|bytes| TerrainFlagsGrid::parse(bytes, sample_count))
            .transpose()?;
        Ok(Self {
            metadata,
            elevation,
            flags,
        })
    }
}

fn read_count(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<usize, TerrainError> {
    let offset = block.position();
    let n = block.read_i32().map_err(|e| from_sbr(file, e))?;
    if n < 0 || n as usize > MAX_RECORDS {
        return Err(error(
            file,
            offset,
            format!("invalid terrain record count {n}"),
        ));
    }
    Ok(n as usize)
}
fn read_u32_count(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<usize, TerrainError> {
    let offset = block.position();
    let n = block.read_u32().map_err(|e| from_sbr(file, e))?;
    if n as usize > MAX_RECORDS {
        return Err(error(
            file,
            offset,
            format!("invalid terrain record count {n}"),
        ));
    }
    Ok(n as usize)
}
fn expect(
    file: &str,
    block: &openrails_sbr::BinaryBlockReader,
    id: u32,
    name: &str,
) -> Result<(), TerrainError> {
    if block.id() != Some(id) {
        return Err(error(
            file,
            block.position(),
            format!("expected {name} token {id}, got {:?}", block.id()),
        ));
    }
    Ok(())
}
fn read_samples(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<TerrainSamples, TerrainError> {
    expect(file, block, SAMPLES, "terrain samples")?;
    let mut samples = TerrainSamples {
        sample_count: 0,
        rotation: 0.0,
        floor: 0.0,
        scale: 1.0,
        size: 0.0,
        y_buffer: None,
        e_buffer: None,
        n_buffer: None,
    };
    while !block.end_of_block() {
        let mut b = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        match b.id() {
            Some(NSAMPLES) => samples.sample_count = read_count(file, &mut b)?,
            Some(SAMPLE_ROTATION) => {
                samples.rotation = b.read_f32().map_err(|e| from_sbr(file, e))?
            }
            Some(SAMPLE_FLOOR) => samples.floor = b.read_f32().map_err(|e| from_sbr(file, e))?,
            Some(SAMPLE_SCALE) => samples.scale = b.read_f32().map_err(|e| from_sbr(file, e))?,
            Some(SAMPLE_SIZE) => samples.size = b.read_f32().map_err(|e| from_sbr(file, e))?,
            Some(SAMPLE_YBUFFER) => {
                samples.y_buffer = Some(b.read_string().map_err(|e| from_sbr(file, e))?)
            }
            Some(SAMPLE_EBUFFER) => {
                samples.e_buffer = Some(b.read_string().map_err(|e| from_sbr(file, e))?)
            }
            Some(SAMPLE_NBUFFER) => {
                samples.n_buffer = Some(b.read_string().map_err(|e| from_sbr(file, e))?)
            }
            _ => b.skip(),
        }
    }
    Ok(samples)
}
fn read_shaders(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<Vec<TerrainShader>, TerrainError> {
    expect(file, block, SHADERS, "terrain shaders")?;
    let n = read_count(file, block)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let mut b = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        out.push(read_shader(file, &mut b)?);
    }
    Ok(out)
}
fn read_shader(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<TerrainShader, TerrainError> {
    expect(file, block, SHADER, "terrain shader")?;
    let name = block.read_string().map_err(|e| from_sbr(file, e))?;
    let mut texture_slots = Vec::new();
    let mut uv_calculations = Vec::new();
    while !block.end_of_block() {
        let mut b = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        match b.id() {
            Some(TEXSLOTS) => {
                let n = read_u32_count(file, &mut b)?;
                for _ in 0..n {
                    let mut t = b.read_sub_block().map_err(|e| from_sbr(file, e))?;
                    expect(file, &t, TEXSLOT, "terrain texture slot")?;
                    texture_slots.push(TerrainTextureSlot {
                        file_name: t.read_string().map_err(|e| from_sbr(file, e))?,
                        a: t.read_i32().map_err(|e| from_sbr(file, e))?,
                        b: t.read_i32().map_err(|e| from_sbr(file, e))?,
                    });
                }
            }
            Some(UVCALCS) => {
                let n = read_u32_count(file, &mut b)?;
                for _ in 0..n {
                    let mut u = b.read_sub_block().map_err(|e| from_sbr(file, e))?;
                    expect(file, &u, UVCALC, "terrain UV calculation")?;
                    uv_calculations.push(TerrainUvCalculation {
                        a: u.read_i32().map_err(|e| from_sbr(file, e))?,
                        b: u.read_i32().map_err(|e| from_sbr(file, e))?,
                        c: u.read_i32().map_err(|e| from_sbr(file, e))?,
                        d: u.read_f32().map_err(|e| from_sbr(file, e))? as i32,
                    });
                }
            }
            _ => b.skip(),
        }
    }
    Ok(TerrainShader {
        name,
        texture_slots,
        uv_calculations,
    })
}
fn read_patch_sets(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<Vec<TerrainPatchSet>, TerrainError> {
    expect(file, block, PATCHES, "terrain patches")?;
    let mut set_container = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
    expect(file, &set_container, PATCHSETS, "terrain patch sets")?;
    let n = read_count(file, &mut set_container)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let mut b = set_container
            .read_sub_block()
            .map_err(|e| from_sbr(file, e))?;
        out.push(read_patch_set(file, &mut b)?);
    }
    Ok(out)
}
fn read_patch_set(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<TerrainPatchSet, TerrainError> {
    expect(file, block, PATCHSET, "terrain patch set")?;
    let mut distance = 0;
    let mut patches_per_side = 0;
    let mut patches = Vec::new();
    while !block.end_of_block() {
        let mut b = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        match b.id() {
            Some(PATCHSET_DISTANCE) => distance = b.read_i32().map_err(|e| from_sbr(file, e))?,
            Some(PATCHSET_NPATCHES) => patches_per_side = read_count(file, &mut b)?,
            Some(PATCHSET_PATCHES) => {
                let count = patches_per_side
                    .checked_mul(patches_per_side)
                    .ok_or_else(|| error(file, b.position(), "terrain patch count overflow"))?;
                if count > MAX_RECORDS {
                    return Err(error(
                        file,
                        b.position(),
                        "terrain patch count exceeds safety limit",
                    ));
                }
                for _ in 0..count {
                    let mut p = b.read_sub_block().map_err(|e| from_sbr(file, e))?;
                    expect(file, &p, PATCHSET_PATCH, "terrain patch")?;
                    patches.push(TerrainPatch {
                        flags: p.read_flags().map_err(|e| from_sbr(file, e))?,
                        center_x: p.read_f32().map_err(|e| from_sbr(file, e))?,
                        average_y: p.read_f32().map_err(|e| from_sbr(file, e))?,
                        center_z: p.read_f32().map_err(|e| from_sbr(file, e))?,
                        factor_y: p.read_f32().map_err(|e| from_sbr(file, e))?,
                        range_y: p.read_f32().map_err(|e| from_sbr(file, e))?,
                        radius_m: p.read_f32().map_err(|e| from_sbr(file, e))?,
                        shader_index: p.read_i32().map_err(|e| from_sbr(file, e))?,
                        texture_x: p.read_f32().map_err(|e| from_sbr(file, e))?,
                        texture_y: p.read_f32().map_err(|e| from_sbr(file, e))?,
                        texture_w: p.read_f32().map_err(|e| from_sbr(file, e))?,
                        texture_b: p.read_f32().map_err(|e| from_sbr(file, e))?,
                        texture_c: p.read_f32().map_err(|e| from_sbr(file, e))?,
                        texture_h: p.read_f32().map_err(|e| from_sbr(file, e))?,
                        error_bias: p.read_f32().map_err(|e| from_sbr(file, e))?,
                    });
                }
            }
            _ => b.skip(),
        }
    }
    Ok(TerrainPatchSet {
        distance,
        patches_per_side,
        patches,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ElevationGrid {
    pub sample_count: usize,
    pub values: Vec<u16>,
    pub trailing_bytes: usize,
}
impl ElevationGrid {
    pub fn parse(bytes: &[u8], sample_count: usize) -> Result<Self, TerrainError> {
        let count = sample_count
            .checked_mul(sample_count)
            .ok_or_else(|| error("<y-buffer>", 0, "terrain sample count overflow"))?;
        let required = count
            .checked_mul(2)
            .ok_or_else(|| error("<y-buffer>", 0, "terrain elevation byte count overflow"))?;
        if bytes.len() < required {
            return Err(error(
                "<y-buffer>",
                bytes.len(),
                format!(
                    "truncated elevation buffer: need {required} bytes, found {}",
                    bytes.len()
                ),
            ));
        }
        let values = bytes[..required]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        Ok(Self {
            sample_count,
            values,
            trailing_bytes: bytes.len() - required,
        })
    }
    pub fn get(&self, x: usize, z: usize) -> Option<u16> {
        if x >= self.sample_count || z >= self.sample_count {
            return None;
        }
        self.values.get(z * self.sample_count + x).copied()
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TerrainFlagsGrid {
    pub sample_count: usize,
    pub values: Vec<u8>,
    pub trailing_bytes: usize,
}
impl TerrainFlagsGrid {
    pub fn parse(bytes: &[u8], sample_count: usize) -> Result<Self, TerrainError> {
        let count = sample_count
            .checked_mul(sample_count)
            .ok_or_else(|| error("<e-buffer>", 0, "terrain sample count overflow"))?;
        if bytes.len() < count {
            return Err(error(
                "<e-buffer>",
                bytes.len(),
                format!(
                    "truncated flags buffer: need {count} bytes, found {}",
                    bytes.len()
                ),
            ));
        }
        Ok(Self {
            sample_count,
            values: bytes[..count].to_vec(),
            trailing_bytes: bytes.len() - count,
        })
    }
    pub fn is_vertex_hidden(&self, x: usize, z: usize) -> Option<bool> {
        if x >= self.sample_count || z >= self.sample_count {
            return None;
        }
        Some(self.values[z * self.sample_count + x] & 0x04 != 0)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TileZoom {
    DmLarge = 11,
    DmSmall = 12,
    Large = 14,
    Small = 15,
}
pub fn tile_name_from_xz(tile_x: i32, tile_z: i32, zoom: TileZoom) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let zoom = zoom as i32;
    let (mut rx, mut rz, mut rw, mut rh) = (-16384_i32, -16384_i32, 16384_i32, 16384_i32);
    let mut name = String::new();
    let mut partial = 0_i32;
    if zoom % 2 == 1 {
        name.push('-');
    } else {
        name.push('_');
    }
    for level in 0..zoom {
        let east = tile_x >= rx + rw;
        let north = tile_z >= rz + rh;
        partial <<= 2;
        partial += (if north { 0 } else { 2 }) + if east ^ north { 0 } else { 1 };
        if level % 2 == 1 {
            name.push(HEX[partial as usize] as char);
            partial = 0;
        }
        if east {
            rx += rw;
        }
        if north {
            rz += rh;
        }
        rw /= 2;
        rh /= 2;
    }
    if zoom % 2 == 1 {
        name.push(HEX[(partial << 2) as usize] as char);
    }
    name
}
pub fn snap_tile(tile_x: &mut i32, tile_z: &mut i32, zoom: TileZoom) {
    let shift = 15 - zoom as u32;
    *tile_x = (*tile_x >> shift) << shift;
    *tile_z = (*tile_z >> shift) << shift;
}

fn error(file: &str, offset: usize, message: impl Into<String>) -> TerrainError {
    TerrainError {
        file_name: file.to_owned(),
        byte_offset: offset,
        message: message.into(),
    }
}
fn from_sbr(file: &str, e: openrails_sbr::SbrError) -> TerrainError {
    error(file, e.byte_offset, e.message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(id: u16, payload: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend(id.to_le_bytes());
        bytes.extend(0_u16.to_le_bytes());
        bytes.extend((payload.len() as u32 + 1).to_le_bytes());
        bytes.push(0);
        bytes.extend(payload);
        bytes
    }

    fn header() -> Vec<u8> {
        let mut bytes = b"SIMISA@@@@@@@@@@".to_vec();
        let mut subheader = [0_u8; 16];
        subheader[..8].copy_from_slice(b"JINX0b1b");
        bytes.extend(subheader);
        bytes
    }

    fn string_payload(value: &str) -> Vec<u8> {
        let units: Vec<u16> = value.encode_utf16().collect();
        let mut bytes = (units.len() as u16).to_le_bytes().to_vec();
        for unit in units {
            bytes.extend(unit.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn parses_terrain_sample_metadata_and_buffer_names() {
        let mut samples = Vec::new();
        samples.extend(block(NSAMPLES as u16, &16_i32.to_le_bytes()));
        samples.extend(block(SAMPLE_ROTATION as u16, &0.25_f32.to_le_bytes()));
        samples.extend(block(SAMPLE_FLOOR as u16, &100.0_f32.to_le_bytes()));
        samples.extend(block(SAMPLE_SCALE as u16, &2.0_f32.to_le_bytes()));
        samples.extend(block(SAMPLE_SIZE as u16, &2048.0_f32.to_le_bytes()));
        samples.extend(block(SAMPLE_YBUFFER as u16, &string_payload("tile.y")));
        samples.extend(block(SAMPLE_EBUFFER as u16, &string_payload("tile.e")));

        let mut bytes = header();
        bytes.extend(block(TERRAIN as u16, &block(SAMPLES as u16, &samples)));
        let terrain = TerrainFile::parse(bytes, "tile.t").unwrap();
        let sample = terrain.samples.unwrap();
        assert_eq!(sample.sample_count, 16);
        assert_eq!(sample.floor, 100.0);
        assert_eq!(sample.y_buffer.as_deref(), Some("tile.y"));
        assert_eq!(sample.e_buffer.as_deref(), Some("tile.e"));
    }

    #[test]
    fn parses_patch_set_lod_and_water_flags() {
        let mut patch_payload = 0xC1_u32.to_le_bytes().to_vec();
        for value in [32.0_f32, 100.0, 64.0, 1.0, 5.0, 64.0] {
            patch_payload.extend(value.to_le_bytes());
        }
        patch_payload.extend(3_i32.to_le_bytes());
        for value in [0.1_f32, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7] {
            patch_payload.extend(value.to_le_bytes());
        }
        let patch = block(PATCHSET_PATCH as u16, &patch_payload);
        let patches = block(PATCHSET_PATCHES as u16, &patch);
        let distance = block(PATCHSET_DISTANCE as u16, &10_i32.to_le_bytes());
        let count = block(PATCHSET_NPATCHES as u16, &1_i32.to_le_bytes());
        let mut patch_set_payload = distance;
        patch_set_payload.extend(count);
        patch_set_payload.extend(patches);
        let patch_set = block(PATCHSET as u16, &patch_set_payload);
        let mut patch_sets_payload = 1_i32.to_le_bytes().to_vec();
        patch_sets_payload.extend(patch_set);
        let patch_sets = block(PATCHSETS as u16, &patch_sets_payload);
        let terrain_patches = block(PATCHES as u16, &patch_sets);
        let mut bytes = header();
        bytes.extend(block(TERRAIN as u16, &terrain_patches));

        let terrain = TerrainFile::parse(bytes, "patches.t").unwrap();
        let patch_set = &terrain.patch_sets[0];
        let patch = patch_set.patch(0, 0).unwrap();
        assert_eq!(patch_set.distance, 10);
        assert!(patch.water_enabled());
        assert!(!patch.drawing_enabled());
        assert_eq!(patch.shader_index, 3);
        assert_eq!(patch.error_bias, 0.7);
    }

    #[test]
    fn converts_raw_terrain_samples_to_world_elevation() {
        let metadata = TerrainFile {
            error_threshold_scale: 1.0,
            water_height_offset: None,
            always_select_max_distance: 0.0,
            samples: Some(TerrainSamples {
                sample_count: 2,
                rotation: 0.0,
                floor: 100.0,
                scale: 0.5,
                size: 1.0,
                y_buffer: None,
                e_buffer: None,
                n_buffer: None,
            }),
            shaders: Vec::new(),
            patch_sets: Vec::new(),
        };
        let tile = TerrainTile::from_buffers(
            metadata,
            Some(&[2, 0, 4, 0, 6, 0, 8, 0]),
            None,
        )
        .unwrap();
        assert_eq!(tile.elevation_meters(1, 1), Some(104.0));
        assert!(!tile.is_vertex_hidden(1, 1));
    }

    #[test]
    fn reads_little_endian_elevation_grid() {
        let grid = ElevationGrid::parse(&[1, 0, 2, 0, 3, 0, 4, 0], 2).unwrap();
        assert_eq!(grid.get(0, 0), Some(1));
        assert_eq!(grid.get(1, 0), Some(2));
        assert_eq!(grid.get(0, 1), Some(3));
        assert_eq!(grid.get(1, 1), Some(4));
    }

    #[test]
    fn reads_vertex_hidden_flags() {
        let flags = TerrainFlagsGrid::parse(&[0, 4, 1, 4], 2).unwrap();
        assert_eq!(flags.is_vertex_hidden(0, 0), Some(false));
        assert_eq!(flags.is_vertex_hidden(1, 0), Some(true));
        assert_eq!(flags.is_vertex_hidden(0, 1), Some(false));
        assert_eq!(flags.is_vertex_hidden(1, 1), Some(true));
    }

    #[test]
    fn rejects_truncated_terrain_buffers() {
        assert!(ElevationGrid::parse(&[1, 0], 2).is_err());
        assert!(TerrainFlagsGrid::parse(&[1, 2], 2).is_err());
    }

    #[test]
    fn decodes_tile_name_and_snaps_tile_coordinates() {
        assert_eq!(tile_name_from_xz(0, 0, TileZoom::Small), "-7FFFFFFC");
        let (mut x, mut z) = (1234, -987);
        snap_tile(&mut x, &mut z, TileZoom::DmLarge);
        assert_eq!(x, 1232);
        assert_eq!(z, -992);
    }

    #[test]
    fn parses_empty_terrain_root() {
        let mut bytes = header();
        bytes.extend(block(TERRAIN as u16, &[]));
        let terrain = TerrainFile::parse(bytes, "empty.t").unwrap();
        assert_eq!(terrain.error_threshold_scale, 1.0);
        assert!(terrain.samples.is_none());
    }
}
