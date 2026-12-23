// SPDX-License-Identifier: GPL-3.0-or-later
//! Core MSTS world-tile reader for static and collision scenery objects.
//! Token IDs include the native +300 world-file offset handled by openrails-sbr.

#![forbid(unsafe_code)]

use openrails_sbr::{SbrFile, SbrPayload};
use std::error::Error;
use std::fmt;
use std::sync::Arc;

const TR_WORLDFILE: u32 = 375;
const TR_WATERMARK: u32 = 376;
const STATIC: u32 = 303;
const COLLIDE_OBJECT: u32 = 311;
const TRACK_OBJECT: u32 = 305;
const FOREST: u32 = 308;
const SIGNAL: u32 = 317;
const SPEEDPOST: u32 = 364;
const LEVEL_CROSSING: u32 = 362;
const PLATFORM: u32 = 360;
const SIDING: u32 = 1541;
const CAR_SPAWNER: u32 = 1540;
const DYNAMIC_TRACK: u32 = 1542;
const TRANSFER: u32 = 1543;
const GANTRY: u32 = 1544;
const PICKUP: u32 = 1545;
const HAZARD: u32 = 365;
const UID: u32 = 408;
const FILE_NAME: u32 = 395;
const POSITION: u32 = 397;
const Q_DIRECTION: u32 = 945;
const MATRIX_3X3: u32 = 598;
const VDB_ID: u32 = 583;
const STATIC_FLAGS: u32 = 404;
const MAX_OBJECTS: usize = 1_000_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldError {
    pub file_name: String,
    pub byte_offset: usize,
    pub message: String,
}
impl fmt::Display for WorldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:byte {}: {}",
            self.file_name, self.byte_offset, self.message
        )
    }
}
impl Error for WorldError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorldObjectKind {
    Static,
    Collision,
    Track,
    Forest,
    Signal,
    SpeedPost,
    LevelCrossing,
    Platform,
    Siding,
    CarSpawner,
    DynamicTrack,
    Transfer,
    Gantry,
    Pickup,
    Hazard,
}
#[derive(Clone, Debug, PartialEq)]
pub struct WorldObject {
    pub kind: WorldObjectKind,
    pub uid: Option<u32>,
    pub file_name: Option<String>,
    pub position: Option<[f32; 3]>,
    pub q_direction: Option<[f32; 4]>,
    pub matrix_3x3: Option<[[f32; 3]; 3]>,
    pub vdb_id: Option<u32>,
    pub static_flags: Option<u32>,
    pub detail_level: i32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct WorldTile {
    pub tile_x: i32,
    pub tile_z: i32,
    pub watermark: i32,
    pub objects: Vec<WorldObject>,
    pub unsupported_object_tokens: Vec<u32>,
    pub warnings: Vec<WorldWarning>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldWarning {
    pub token_id: Option<u32>,
    pub message: String,
}

impl WorldTile {
    pub fn parse(
        bytes: impl Into<Vec<u8>>,
        file_name: impl Into<String>,
        tile_x: i32,
        tile_z: i32,
    ) -> Result<Self, WorldError> {
        Self::parse_shared(Arc::from(bytes.into()), file_name, tile_x, tile_z)
    }

    pub fn parse_shared(
        bytes: Arc<[u8]>,
        file_name: impl Into<String>,
        tile_x: i32,
        tile_z: i32,
    ) -> Result<Self, WorldError> {
        let file_name = file_name.into();
        let file =
            SbrFile::open_shared(bytes, file_name.clone()).map_err(|e| from_sbr(&file_name, e))?;
        let SbrPayload::Binary(mut root) = file.payload else {
            return Err(error(
                &file_name,
                0,
                "world tile must use SIMISA binary content",
            ));
        };
        let mut world = root.read_sub_block().map_err(|e| from_sbr(&file_name, e))?;
        expect(&file_name, &world, TR_WORLDFILE, "Tr_Worldfile")?;
        let mut tile = Self {
            tile_x,
            tile_z,
            watermark: 0,
            objects: Vec::new(),
            unsupported_object_tokens: Vec::new(),
            warnings: Vec::new(),
        };
        let mut block_count = 0_usize;
        while !world.end_of_block() {
            block_count += 1;
            if block_count > MAX_OBJECTS {
                return Err(error(
                    &file_name,
                    world.position(),
                    "world tile exceeds block safety limit",
                ));
            }
            let mut block = world
                .read_sub_block()
                .map_err(|e| from_sbr(&file_name, e))?;
            match block.id() {
                Some(TR_WATERMARK) => {
                    tile.watermark = block.read_i32().map_err(|e| from_sbr(&file_name, e))?;
                }
                Some(STATIC) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::Static,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(COLLIDE_OBJECT) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::Collision,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(TRACK_OBJECT) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::Track,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(FOREST) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::Forest,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(SIGNAL) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::Signal,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(SPEEDPOST) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::SpeedPost,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(LEVEL_CROSSING) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::LevelCrossing,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(PLATFORM) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::Platform,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(SIDING) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::Siding,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(CAR_SPAWNER) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::CarSpawner,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(DYNAMIC_TRACK) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::DynamicTrack,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(TRANSFER) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::Transfer,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(GANTRY) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::Gantry,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(PICKUP) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::Pickup,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(HAZARD) => tile.objects.push(read_object(
                    &file_name,
                    &mut block,
                    WorldObjectKind::Hazard,
                    tile.watermark,
                    &mut tile.warnings,
                )?),
                Some(other) => {
                    tile.unsupported_object_tokens.push(other);
                    block.skip();
                }
                None => {
                    return Err(error(
                        &file_name,
                        block.position(),
                        "world object has no token ID",
                    ));
                }
            }
        }
        world.verify_end_of_block();
        root.verify_end_of_block();
        Ok(tile)
    }
}

fn read_object(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
    kind: WorldObjectKind,
    detail_level: i32,
    warnings: &mut Vec<WorldWarning>,
) -> Result<WorldObject, WorldError> {
    let mut object = WorldObject {
        kind,
        uid: None,
        file_name: None,
        position: None,
        q_direction: None,
        matrix_3x3: None,
        vdb_id: None,
        static_flags: None,
        detail_level,
    };
    while !block.end_of_block() {
        let mut child = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        match child.id() {
            Some(UID) => object.uid = Some(child.read_u32().map_err(|e| from_sbr(file, e))?),
            Some(FILE_NAME) => {
                object.file_name = Some(child.read_string().map_err(|e| from_sbr(file, e))?)
            }
            Some(POSITION) => {
                object.position = Some([
                    child.read_f32().map_err(|e| from_sbr(file, e))?,
                    child.read_f32().map_err(|e| from_sbr(file, e))?,
                    child.read_f32().map_err(|e| from_sbr(file, e))?,
                ]);
            }
            Some(Q_DIRECTION) => {
                object.q_direction = Some([
                    child.read_f32().map_err(|e| from_sbr(file, e))?,
                    child.read_f32().map_err(|e| from_sbr(file, e))?,
                    child.read_f32().map_err(|e| from_sbr(file, e))?,
                    child.read_f32().map_err(|e| from_sbr(file, e))?,
                ]);
            }
            Some(MATRIX_3X3) => {
                let mut matrix = [[0.0; 3]; 3];
                for row in &mut matrix {
                    for value in row {
                        *value = child.read_f32().map_err(|e| from_sbr(file, e))?;
                    }
                }
                object.matrix_3x3 = Some(matrix);
            }
            Some(VDB_ID) => object.vdb_id = Some(child.read_u32().map_err(|e| from_sbr(file, e))?),
            Some(STATIC_FLAGS) => {
                object.static_flags = Some(child.read_flags().map_err(|e| from_sbr(file, e))?)
            }
            Some(other) => {
                warnings.push(WorldWarning {
                    token_id: Some(other),
                    message: format!("Skipped unported world-object field token {other}."),
                });
                child.skip();
            }
            None => {
                return Err(error(
                    file,
                    child.position(),
                    "world-object field has no token ID",
                ));
            }
        }
    }
    if object.file_name.is_none() {
        warnings.push(WorldWarning {
            token_id: Some(block.id().unwrap_or_default()),
            message: "Static world object has no FileName field.".to_owned(),
        });
    }
    Ok(object)
}

fn expect(
    file: &str,
    block: &openrails_sbr::BinaryBlockReader,
    id: u32,
    name: &str,
) -> Result<(), WorldError> {
    if block.id() != Some(id) {
        return Err(error(
            file,
            block.position(),
            format!("expected {name} token {id}, got {:?}", block.id()),
        ));
    }
    Ok(())
}
fn error(file: &str, offset: usize, message: impl Into<String>) -> WorldError {
    WorldError {
        file_name: file.to_owned(),
        byte_offset: offset,
        message: message.into(),
    }
}
fn from_sbr(file: &str, e: openrails_sbr::SbrError) -> WorldError {
    error(file, e.byte_offset, e.message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(raw_id: u16, payload: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend(raw_id.to_le_bytes());
        bytes.extend(0_u16.to_le_bytes());
        bytes.extend((payload.len() as u32 + 1).to_le_bytes());
        bytes.push(0);
        bytes.extend(payload);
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
    fn header() -> Vec<u8> {
        let mut bytes = b"SIMISA@@@@@@@@@@".to_vec();
        let mut subheader = [0_u8; 16];
        subheader[..8].copy_from_slice(b"JINX0w1b");
        bytes.extend(subheader);
        bytes
    }

    #[test]
    fn parses_static_world_objects_with_world_token_offset() {
        let mut object = block((UID - 300) as u16, &1234_u32.to_le_bytes());
        object.extend(block(
            (FILE_NAME - 300) as u16,
            &string_payload("station.s"),
        ));
        let mut position = Vec::new();
        for value in [12.0_f32, 3.0, -8.0] {
            position.extend(value.to_le_bytes());
        }
        object.extend(block((POSITION - 300) as u16, &position));
        let mut direction = Vec::new();
        for value in [0.0_f32, 0.0, 0.0, 1.0] {
            direction.extend(value.to_le_bytes());
        }
        object.extend(block((Q_DIRECTION - 300) as u16, &direction));
        object.extend(block((STATIC_FLAGS - 300) as u16, &5_u32.to_le_bytes()));
        let static_object = block((STATIC - 300) as u16, &object);
        let mut world = block((TR_WATERMARK - 300) as u16, &7_i32.to_le_bytes());
        world.extend(static_object);
        let mut bytes = header();
        bytes.extend(block((TR_WORLDFILE - 300) as u16, &world));

        let tile = WorldTile::parse(bytes, "w-000000+000000.w", 0, 0).unwrap();
        assert_eq!(tile.watermark, 7);
        assert_eq!(tile.objects.len(), 1);
        let object = &tile.objects[0];
        assert_eq!(object.kind, WorldObjectKind::Static);
        assert_eq!(object.uid, Some(1234));
        assert_eq!(object.file_name.as_deref(), Some("station.s"));
        assert_eq!(object.position, Some([12.0, 3.0, -8.0]));
        assert_eq!(object.q_direction, Some([0.0, 0.0, 0.0, 1.0]));
        assert_eq!(object.detail_level, 7);
    }

    #[test]
    fn parses_track_objects_and_preserves_unported_payload_diagnostics() {
        let mut object = block((UID - 300) as u16, &77_u32.to_le_bytes());
        let mut position = Vec::new();
        for value in [1.0_f32, 2.0, 3.0] {
            position.extend(value.to_le_bytes());
        }
        object.extend(block((POSITION - 300) as u16, &position));
        object.extend(block(
            (FILE_NAME - 300) as u16,
            &string_payload("trackside.s"),
        ));
        object.extend(block((500_u32 - 300) as u16, &0_u32.to_le_bytes()));
        let track_object = block((TRACK_OBJECT - 300) as u16, &object);
        let mut bytes = header();
        bytes.extend(block((TR_WORLDFILE - 300) as u16, &track_object));

        let tile = WorldTile::parse(bytes, "track.w", 1, 2).unwrap();
        assert_eq!(tile.objects[0].kind, WorldObjectKind::Track);
        assert_eq!(tile.objects[0].uid, Some(77));
        assert_eq!(tile.objects[0].position, Some([1.0, 2.0, 3.0]));
        assert_eq!(tile.warnings[0].token_id, Some(500));
    }

    #[test]
    fn rejects_text_world_tiles() {
        let mut bytes = b"SIMISA@@@@@@@@@@".to_vec();
        let mut subheader = [0_u8; 16];
        subheader[..8].copy_from_slice(b"JINX0t1t");
        bytes.extend(subheader);
        assert!(WorldTile::parse(bytes, "bad.w", 0, 0).is_err());
    }
}
