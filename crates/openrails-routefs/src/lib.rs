// SPDX-License-Identifier: GPL-3.0-or-later
//! Case-insensitive, route-rooted virtual file index for MSTS/Open Rails content.
//! The storage backend is intentionally abstract: OPFS or archive adapters can
//! populate this index without moving simulator or parsing logic into JavaScript.

#![forbid(unsafe_code)]

use flate2::read::DeflateDecoder;
use openrails_activity::ActivityDefinition;
use openrails_consist::{ConsistVehicleKind, TrainConsist};
use openrails_rollingstock::RollingStockDefinition;
use openrails_sbr::SbrFile;
use openrails_service::{ServiceDefinition, TrafficDefinition};
use openrails_shape::ShapeFile;
use openrails_stf::{
    IncludeResolver, ResolvedStfSource, SimisDocument, StfDocument, StfError, StfReader,
    split_simis_document,
};
use openrails_terrain::{TerrainFile, TerrainTile};
use openrails_trackdb::TrackDatabase;
use openrails_trackgeometry::TrackGeometry;
use openrails_tsection::TrackSectionsFile;
use openrails_world::WorldTile;
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::io::Read;
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RouteFsError {
    InvalidPath { path: String, reason: String },
    DuplicatePath { existing: String, incoming: String },
    NotFound { path: String },
    InvalidText { path: String, reason: String },
    InvalidSbr { path: String, message: String },
    InvalidStf { path: String, message: String },
    InvalidTrackDatabase { path: String, message: String },
    InvalidTrackSections { path: String, message: String },
    InvalidShape { path: String, message: String },
    InvalidArchive { message: String },
    InvalidTerrain { path: String, message: String },
    InvalidWorld { path: String, message: String },
    InvalidRollingStock { path: String, message: String },
    InvalidConsist { path: String, message: String },
    InvalidService { path: String, message: String },
    InvalidTraffic { path: String, message: String },
    InvalidActivity { path: String, message: String },
    SizeOverflow,
}

impl fmt::Display for RouteFsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPath { path, reason } => {
                write!(f, "Invalid route path '{path}': {reason}")
            }
            Self::DuplicatePath { existing, incoming } => {
                write!(
                    f,
                    "Route paths '{existing}' and '{incoming}' collide case-insensitively."
                )
            }
            Self::NotFound { path } => write!(f, "Route file '{path}' was not found."),
            Self::InvalidText { path, reason } => {
                write!(f, "Route text file '{path}' cannot be decoded: {reason}")
            }
            Self::InvalidSbr { path, message } => {
                write!(
                    f,
                    "Route binary file '{path}' could not be opened: {message}"
                )
            }
            Self::InvalidStf { path, message } => {
                write!(f, "Route STF file '{path}' could not be parsed: {message}")
            }
            Self::InvalidTrackDatabase { path, message } => {
                write!(f, "Track database '{path}' could not be parsed: {message}")
            }
            Self::InvalidTrackSections { path, message } => {
                write!(f, "Track sections '{path}' could not be parsed: {message}")
            }
            Self::InvalidShape { path, message } => {
                write!(f, "Shape file '{path}' could not be parsed: {message}")
            }
            Self::InvalidArchive { message } => {
                write!(f, "Route ZIP archive could not be imported: {message}")
            }
            Self::InvalidTerrain { path, message } => {
                write!(f, "Terrain tile '{path}' could not be parsed: {message}")
            }
            Self::InvalidWorld { path, message } => {
                write!(f, "World tile '{path}' could not be parsed: {message}")
            }
            Self::InvalidRollingStock { path, message } => {
                write!(
                    f,
                    "Rolling-stock file '{path}' could not be parsed: {message}"
                )
            }
            Self::InvalidConsist { path, message } => {
                write!(f, "Consist file '{path}' could not be parsed: {message}")
            }
            Self::InvalidService { path, message } => {
                write!(f, "Service file '{path}' could not be parsed: {message}")
            }
            Self::InvalidTraffic { path, message } => {
                write!(f, "Traffic file '{path}' could not be parsed: {message}")
            }
            Self::InvalidActivity { path, message } => {
                write!(f, "Activity file '{path}' could not be parsed: {message}")
            }
            Self::SizeOverflow => {
                write!(f, "Route file index size overflowed its supported range.")
            }
        }
    }
}

impl Error for RouteFsError {}

#[derive(Clone, Debug)]
struct IndexedFile {
    path: String,
    bytes: Arc<[u8]>,
}

/// In-memory metadata/content index. A browser storage adapter can stream
/// verified archive entries into this type; the index itself has no JS logic.
/// Service metadata linked to its consist and path files through the route index.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedService {
    pub service: ServiceDefinition,
    pub consist_path: Option<String>,
    pub consist: Option<ResolvedConsist>,
    pub path_file_path: Option<String>,
    pub path_file_exists: Option<bool>,
    pub unresolved_references: Vec<String>,
}

/// A consist whose Engine/Wagon references have been resolved against the
/// conventional MSTS TRAINSET directory layout.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedConsist {
    pub consist: TrainConsist,
    pub vehicles: Vec<ResolvedConsistVehicle>,
    pub unresolved_vehicles: Vec<UnresolvedConsistVehicle>,
}

/// One successfully resolved engine or wagon and its referenced shape files.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedConsistVehicle {
    pub consist_index: usize,
    pub uid: Option<i32>,
    pub definition_path: String,
    pub definition: RollingStockDefinition,
    pub shape_dependencies: Vec<ResolvedShapeDependency>,
}

/// Shape references are recorded separately from parsed shape geometry so the
/// caller can schedule loading and report missing assets without losing the train.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResolvedShapeDependency {
    pub path: String,
    pub exists: bool,
}

/// A consist vehicle that could not be resolved; other vehicles remain usable.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnresolvedConsistVehicle {
    pub consist_index: usize,
    pub uid: Option<i32>,
    pub reference: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default)]
pub struct RouteFileIndex {
    files: BTreeMap<String, IndexedFile>,
    total_bytes: u64,
}

impl RouteFileIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Import a standard single-disk ZIP package into the route index.
    /// Stored and DEFLATE entries are supported; encrypted, ZIP64 and unsafe
    /// filesystem entries are rejected rather than partially imported.
    pub fn from_zip_bytes(archive: &[u8]) -> Result<Self, RouteFsError> {
        import_zip_archive(archive)
    }

    pub fn insert(
        &mut self,
        path: impl AsRef<str>,
        bytes: impl Into<Vec<u8>>,
    ) -> Result<(), RouteFsError> {
        let path = normalize_route_path(path.as_ref())?;
        let key = path.to_ascii_lowercase();
        if let Some(existing) = self.files.get(&key) {
            return Err(RouteFsError::DuplicatePath {
                existing: existing.path.clone(),
                incoming: path,
            });
        }

        let bytes = bytes.into();
        let size = u64::try_from(bytes.len()).map_err(|_| RouteFsError::SizeOverflow)?;
        let total_bytes = self
            .total_bytes
            .checked_add(size)
            .ok_or(RouteFsError::SizeOverflow)?;

        self.files.insert(
            key,
            IndexedFile {
                path,
                bytes: Arc::from(bytes),
            },
        );
        self.total_bytes = total_bytes;
        Ok(())
    }

    pub fn contains(&self, path: &str) -> Result<bool, RouteFsError> {
        let path = normalize_route_path(path)?;
        Ok(self.files.contains_key(&path.to_ascii_lowercase()))
    }

    pub fn read_bytes(&self, path: &str) -> Result<Arc<[u8]>, RouteFsError> {
        let path = normalize_route_path(path)?;
        self.files
            .get(&path.to_ascii_lowercase())
            .map(|file| Arc::clone(&file.bytes))
            .ok_or(RouteFsError::NotFound { path })
    }

    pub fn read_text(&self, path: &str) -> Result<String, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let bytes = self.read_bytes(&normalized)?;
        decode_text(&normalized, &bytes)
    }

    pub fn read_stf_document(&self, path: &str) -> Result<SimisDocument, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let text = self.read_text(&normalized)?;
        Ok(split_simis_document(&text))
    }

    /// Open a SIMISA text or binary file directly from the shared route index.
    /// The SBR reader retains the indexed byte allocation instead of copying it.
    pub fn read_sbr(&self, path: &str) -> Result<SbrFile, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let bytes = self.read_bytes(&normalized)?;
        SbrFile::open_shared(bytes, normalized.clone()).map_err(|error| RouteFsError::InvalidSbr {
            path: normalized,
            message: error.to_string(),
        })
    }

    /// Load the route TrackDB through the indexed STF resolver and Rust parser.
    pub fn read_track_database(&self, path: &str) -> Result<TrackDatabase, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let document = self.read_stf_tree(&normalized)?;
        TrackDatabase::parse(&document).map_err(|error| RouteFsError::InvalidTrackDatabase {
            path: normalized,
            message: error.to_string(),
        })
    }

    /// Load global TSECTION.DAT and optionally merge route-specific dynamic
    /// sections and paths from the route's TSECTION.DAT.
    pub fn read_track_sections(
        &self,
        global_path: &str,
        route_path: Option<&str>,
    ) -> Result<TrackSectionsFile, RouteFsError> {
        let global_path = normalize_route_path(global_path)?;
        let global_document = self.read_stf_tree(&global_path)?;
        let mut sections = TrackSectionsFile::parse_global(&global_document).map_err(|error| {
            RouteFsError::InvalidTrackSections {
                path: global_path.clone(),
                message: error.to_string(),
            }
        })?;
        if let Some(route_path) = route_path {
            let route_path = normalize_route_path(route_path)?;
            let route_document = self.read_stf_tree(&route_path)?;
            sections.merge_route(&route_document).map_err(|error| {
                RouteFsError::InvalidTrackSections {
                    path: route_path,
                    message: error.to_string(),
                }
            })?;
        }
        Ok(sections)
    }

    /// Parse a binary MSTS terrain tile without copying its indexed file bytes.
    pub fn read_terrain_file(&self, path: &str) -> Result<TerrainFile, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let bytes = self.read_bytes(&normalized)?;
        TerrainFile::parse_shared(bytes, normalized.clone()).map_err(|error| {
            RouteFsError::InvalidTerrain {
                path: normalized,
                message: error.to_string(),
            }
        })
    }

    /// Load a terrain tile and its optional height/vertex-flag buffers from the
    /// same route directory as the .t file.
    pub fn read_terrain_tile(&self, path: &str) -> Result<TerrainTile, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let metadata = self.read_terrain_file(&normalized)?;
        let sample_count = metadata
            .samples
            .as_ref()
            .map_or(0, |samples| samples.sample_count);
        if sample_count == 0 {
            return TerrainTile::from_buffers(metadata, None, None).map_err(|error| {
                RouteFsError::InvalidTerrain {
                    path: normalized,
                    message: error.to_string(),
                }
            });
        }

        // Open Rails derives these sidecar names from the .t tile basename:
        // <tile>_y.raw is required; <tile>_f.raw is optional.
        let stem = normalized
            .rsplit_once('.')
            .filter(|(_, extension)| extension.eq_ignore_ascii_case("t"))
            .map_or(normalized.as_str(), |(stem, _)| stem);
        let y_path = format!("{stem}_y.raw");
        let f_path = format!("{stem}_f.raw");
        let y_bytes = self.read_bytes(&y_path)?;
        let f_bytes = if self.contains(&f_path)? {
            Some(self.read_bytes(&f_path)?)
        } else {
            None
        };
        TerrainTile::from_buffers(metadata, Some(y_bytes.as_ref()), f_bytes.as_deref()).map_err(
            |error| RouteFsError::InvalidTerrain {
                path: normalized,
                message: error.to_string(),
            },
        )
    }

    /// Resolve a service's train configuration and path references, then
    /// resolve every consist vehicle and its shape dependencies.
    pub fn resolve_service(&self, path: &str) -> Result<ResolvedService, RouteFsError> {
        let service = self.read_service(path)?;
        let mut unresolved_references = Vec::new();

        let (consist_path, consist) = if let Some(reference) = service.train_config.as_deref() {
            let resolved_path = resolve_asset_reference("TRAINS/CONSISTS/service.srv", reference)?;
            if self.contains(&resolved_path)? {
                (
                    Some(resolved_path.clone()),
                    Some(self.resolve_consist(&resolved_path)?),
                )
            } else {
                unresolved_references.push(format!(
                    "Train configuration '{resolved_path}' referenced by service is missing."
                ));
                (Some(resolved_path), None)
            }
        } else {
            unresolved_references.push("Service does not specify Train_Config.".to_owned());
            (None, None)
        };

        let (path_file_path, path_file_exists) = if let Some(reference) = service.path_id.as_deref()
        {
            let resolved_path = resolve_asset_reference("PATHS/service.pat", reference)?;
            let exists = self.contains(&resolved_path)?;
            if !exists {
                unresolved_references.push(format!(
                    "Path file '{resolved_path}' referenced by service is missing."
                ));
            }
            (Some(resolved_path), Some(exists))
        } else {
            unresolved_references.push("Service does not specify PathID.".to_owned());
            (None, None)
        };

        Ok(ResolvedService {
            service,
            consist_path,
            consist,
            path_file_path,
            path_file_exists,
            unresolved_references,
        })
    }

    /// Resolve a parsed consist's EngineData/WagonData references through
    /// TRAINS/TRAINSET, retaining missing-reference diagnostics per vehicle.
    pub fn resolve_consist(&self, path: &str) -> Result<ResolvedConsist, RouteFsError> {
        let consist = self.read_consist(path)?;
        let mut vehicles = Vec::new();
        let mut unresolved_vehicles = Vec::new();

        for (consist_index, vehicle) in consist.vehicles.iter().enumerate() {
            let Some(name) = vehicle.name.as_deref() else {
                unresolved_vehicles.push(UnresolvedConsistVehicle {
                    consist_index,
                    uid: vehicle.uid,
                    reference: vehicle.folder.clone().unwrap_or_default(),
                    reason: "vehicle definition name is missing".to_owned(),
                });
                continue;
            };
            let Some(folder) = vehicle.folder.as_deref() else {
                unresolved_vehicles.push(UnresolvedConsistVehicle {
                    consist_index,
                    uid: vehicle.uid,
                    reference: name.to_owned(),
                    reason: "vehicle trainset folder is missing".to_owned(),
                });
                continue;
            };

            let extension = match vehicle.kind {
                ConsistVehicleKind::Engine => "eng",
                ConsistVehicleKind::Wagon => "wag",
                ConsistVehicleKind::EndOfTrain => {
                    unresolved_vehicles.push(UnresolvedConsistVehicle {
                        consist_index,
                        uid: vehicle.uid,
                        reference: format!("{folder}/{name}"),
                        reason: "end-of-train devices require their native EOT resolver".to_owned(),
                    });
                    continue;
                }
            };
            let definition_path =
                normalize_route_path(&format!("TRAINS/TRAINSET/{folder}/{name}.{extension}"))?;
            if !self.contains(&definition_path)? {
                unresolved_vehicles.push(UnresolvedConsistVehicle {
                    consist_index,
                    uid: vehicle.uid,
                    reference: definition_path,
                    reason: "rolling-stock definition file is missing".to_owned(),
                });
                continue;
            }

            let definition = self.read_rolling_stock(&definition_path)?;
            let expected_kind = match vehicle.kind {
                ConsistVehicleKind::Engine => openrails_rollingstock::RollingStockKind::Locomotive,
                ConsistVehicleKind::Wagon => openrails_rollingstock::RollingStockKind::Wagon,
                ConsistVehicleKind::EndOfTrain => unreachable!(),
            };
            if definition.kind != expected_kind {
                unresolved_vehicles.push(UnresolvedConsistVehicle {
                    consist_index,
                    uid: vehicle.uid,
                    reference: definition_path,
                    reason: "definition kind does not match the consist vehicle kind".to_owned(),
                });
                continue;
            }

            let mut shape_references = std::collections::BTreeSet::new();
            if let Some(shape) = definition.shape_file.as_deref() {
                shape_references.insert(shape.to_owned());
            }
            for bogie in &definition.bogies {
                if let Some(shape) = bogie.shape_file.as_deref() {
                    shape_references.insert(shape.to_owned());
                }
            }
            let mut shape_dependencies = Vec::new();
            for reference in shape_references {
                let shape_path = resolve_asset_reference(&definition_path, &reference)?;
                shape_dependencies.push(ResolvedShapeDependency {
                    exists: self.contains(&shape_path)?,
                    path: shape_path,
                });
            }

            vehicles.push(ResolvedConsistVehicle {
                consist_index,
                uid: vehicle.uid,
                definition_path,
                definition,
                shape_dependencies,
            });
        }

        Ok(ResolvedConsist {
            consist,
            vehicles,
            unresolved_vehicles,
        })
    }

    /// Parse an MSTS/Open Rails .act activity through the indexed STF resolver.
    pub fn read_activity(&self, path: &str) -> Result<ActivityDefinition, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let document = self.read_stf_tree(&normalized)?;
        ActivityDefinition::parse(&document, normalized.clone()).map_err(|error| {
            RouteFsError::InvalidActivity {
                path: normalized,
                message: error.to_string(),
            }
        })
    }

    /// Parse an MSTS .srv service definition through the indexed STF resolver.
    pub fn read_service(&self, path: &str) -> Result<ServiceDefinition, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let document = self.read_stf_tree(&normalized)?;
        ServiceDefinition::parse(&document, normalized.clone()).map_err(|error| {
            RouteFsError::InvalidService {
                path: normalized,
                message: error.to_string(),
            }
        })
    }

    /// Parse an MSTS .trf traffic definition through the indexed STF resolver.
    pub fn read_traffic(&self, path: &str) -> Result<TrafficDefinition, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let document = self.read_stf_tree(&normalized)?;
        TrafficDefinition::parse(&document, normalized.clone()).map_err(|error| {
            RouteFsError::InvalidTraffic {
                path: normalized,
                message: error.to_string(),
            }
        })
    }

    /// Parse an MSTS/Open Rails .con train consist through the indexed STF resolver.
    pub fn read_consist(&self, path: &str) -> Result<TrainConsist, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let document = self.read_stf_tree(&normalized)?;
        TrainConsist::parse(&document, normalized.clone()).map_err(|error| {
            RouteFsError::InvalidConsist {
                path: normalized,
                message: error.to_string(),
            }
        })
    }

    /// Parse an MSTS .eng/.wag definition using the indexed STF/include resolver.
    pub fn read_rolling_stock(&self, path: &str) -> Result<RollingStockDefinition, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let document = self.read_stf_tree(&normalized)?;
        RollingStockDefinition::parse(&document, normalized.clone()).map_err(|error| {
            RouteFsError::InvalidRollingStock {
                path: normalized,
                message: error.to_string(),
            }
        })
    }

    /// Parse an MSTS binary world tile, including static scenery placements.
    pub fn read_world_tile(
        &self,
        path: &str,
        tile_x: i32,
        tile_z: i32,
    ) -> Result<WorldTile, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let bytes = self.read_bytes(&normalized)?;
        WorldTile::parse_shared(bytes, normalized.clone(), tile_x, tile_z).map_err(|error| {
            RouteFsError::InvalidWorld {
                path: normalized,
                message: error.to_string(),
            }
        })
    }

    /// Parse an MSTS binary shape directly from the shared indexed route bytes.
    pub fn read_shape_file(&self, path: &str) -> Result<ShapeFile, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let bytes = self.read_bytes(&normalized)?;
        ShapeFile::parse_shared(bytes, normalized.clone()).map_err(|error| {
            RouteFsError::InvalidShape {
                path: normalized,
                message: error.to_string(),
            }
        })
    }

    /// Resolve the TrackDB graph against global and route TSECTION data.
    pub fn read_track_geometry(
        &self,
        trackdb_path: &str,
        global_tsection_path: &str,
        route_tsection_path: Option<&str>,
    ) -> Result<TrackGeometry, RouteFsError> {
        let database = self.read_track_database(trackdb_path)?;
        let sections = self.read_track_sections(global_tsection_path, route_tsection_path)?;
        Ok(TrackGeometry::build(&database, &sections))
    }

    fn read_stf_tree(&self, path: &str) -> Result<StfDocument, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let resolver = RouteStfResolver::new(Arc::new(self.clone()));
        let mut reader = resolver.open_reader(&normalized)?;
        reader
            .read_tree()
            .map_err(|error| RouteFsError::InvalidStf {
                path: normalized,
                message: error.to_string(),
            })
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    pub fn total_bytes(&self) -> u64 {
        self.total_bytes
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.values().map(|file| file.path.as_str())
    }
}

const MAX_ZIP_ENTRIES: usize = 100_000;
const MAX_ZIP_ENTRY_BYTES: usize = 512 * 1024 * 1024;
const MAX_ZIP_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;

fn import_zip_archive(archive: &[u8]) -> Result<RouteFileIndex, RouteFsError> {
    let fail = |message: String| RouteFsError::InvalidArchive { message };
    if archive.len() < 22 {
        return Err(fail(
            "archive is shorter than an end-of-central-directory record".into(),
        ));
    }
    let search_start = archive.len().saturating_sub(65_557);
    let eocd = (search_start..=archive.len() - 22)
        .rev()
        .find(|&offset| {
            read_u32_at(archive, offset) == Some(0x0605_4b50)
                && read_u16_at(archive, offset + 20)
                    .is_some_and(|comment| offset + 22 + usize::from(comment) == archive.len())
        })
        .ok_or_else(|| fail("end-of-central-directory record was not found".into()))?;

    let disk = read_u16_at(archive, eocd + 4).unwrap_or(u16::MAX);
    let central_disk = read_u16_at(archive, eocd + 6).unwrap_or(u16::MAX);
    let disk_entries = read_u16_at(archive, eocd + 8).unwrap_or(u16::MAX);
    let total_entries = read_u16_at(archive, eocd + 10).unwrap_or(u16::MAX);
    let central_size = read_u32_at(archive, eocd + 12).unwrap_or(u32::MAX);
    let central_offset = read_u32_at(archive, eocd + 16).unwrap_or(u32::MAX);
    if disk != 0 || central_disk != 0 || disk_entries != total_entries {
        return Err(fail("multi-disk ZIP archives are unsupported".into()));
    }
    if total_entries == u16::MAX || central_size == u32::MAX || central_offset == u32::MAX {
        return Err(fail(
            "ZIP64 archives are not supported by this route importer".into(),
        ));
    }
    let entry_count = usize::from(total_entries);
    if entry_count > MAX_ZIP_ENTRIES {
        return Err(fail(format!(
            "archive has {entry_count} entries; limit is {MAX_ZIP_ENTRIES}"
        )));
    }
    let cd_start = central_offset as usize;
    let cd_end = cd_start
        .checked_add(central_size as usize)
        .ok_or_else(|| fail("central directory range overflow".into()))?;
    if cd_end > eocd || cd_end > archive.len() {
        return Err(fail(
            "central directory extends beyond the archive boundary".into(),
        ));
    }

    let mut index = RouteFileIndex::new();
    let mut cursor = cd_start;
    for entry_number in 0..entry_count {
        if cursor.checked_add(46).is_none_or(|end| end > cd_end)
            || read_u32_at(archive, cursor) != Some(0x0201_4b50)
        {
            return Err(fail(format!(
                "invalid central directory record {entry_number}"
            )));
        }
        let flags = read_u16_at(archive, cursor + 8).unwrap();
        let method = read_u16_at(archive, cursor + 10).unwrap();
        let expected_crc = read_u32_at(archive, cursor + 16).unwrap();
        let compressed_size = read_u32_at(archive, cursor + 20).unwrap();
        let uncompressed_size = read_u32_at(archive, cursor + 24).unwrap();
        let name_len = usize::from(read_u16_at(archive, cursor + 28).unwrap());
        let extra_len = usize::from(read_u16_at(archive, cursor + 30).unwrap());
        let comment_len = usize::from(read_u16_at(archive, cursor + 32).unwrap());
        let external_attributes = read_u32_at(archive, cursor + 38).unwrap();
        let local_offset = read_u32_at(archive, cursor + 42).unwrap();
        let record_end = cursor
            .checked_add(46 + name_len + extra_len + comment_len)
            .ok_or_else(|| fail("central directory record length overflow".into()))?;
        if record_end > cd_end {
            return Err(fail(format!(
                "central directory record {entry_number} is truncated"
            )));
        }
        if flags & 0x0001 != 0 {
            return Err(fail(format!(
                "encrypted ZIP entry {entry_number} is unsupported"
            )));
        }
        if flags & 0x0040 != 0 || flags & 0x2000 != 0 {
            return Err(fail(format!(
                "strongly encrypted ZIP entry {entry_number} is unsupported"
            )));
        }
        if compressed_size == u32::MAX || uncompressed_size == u32::MAX || local_offset == u32::MAX
        {
            return Err(fail("ZIP64 entry metadata is unsupported".into()));
        }
        let raw_name = &archive[cursor + 46..cursor + 46 + name_len];
        let name = if flags & 0x0800 != 0 || raw_name.is_ascii() {
            std::str::from_utf8(raw_name).map_err(|_| {
                fail(format!(
                    "ZIP entry {entry_number} has an invalid UTF-8 name"
                ))
            })?
        } else {
            return Err(fail(format!(
                "ZIP entry {entry_number} uses a non-UTF-8 legacy filename"
            )));
        };
        let unix_mode = external_attributes >> 16;
        if unix_mode & 0o170000 == 0o120000 {
            return Err(fail(format!("symbolic-link entry '{name}' is not allowed")));
        }
        cursor = record_end;
        if name.ends_with('/') {
            continue;
        }
        let normalized = normalize_route_path(name).map_err(|e| fail(e.to_string()))?;
        let uncompressed_len = uncompressed_size as usize;
        if uncompressed_len > MAX_ZIP_ENTRY_BYTES {
            return Err(fail(format!(
                "entry '{normalized}' exceeds the per-file size limit"
            )));
        }
        let local = local_offset as usize;
        if local.checked_add(30).is_none_or(|end| end > archive.len())
            || read_u32_at(archive, local) != Some(0x0403_4b50)
        {
            return Err(fail(format!(
                "entry '{normalized}' has an invalid local header"
            )));
        }
        let local_flags = read_u16_at(archive, local + 6).unwrap();
        let local_method = read_u16_at(archive, local + 8).unwrap();
        if local_flags != flags || local_method != method {
            return Err(fail(format!(
                "entry '{normalized}' local and central headers disagree"
            )));
        }
        let local_name_len = usize::from(read_u16_at(archive, local + 26).unwrap());
        let local_extra_len = usize::from(read_u16_at(archive, local + 28).unwrap());
        let local_name_start = local + 30;
        let local_name_end = local_name_start
            .checked_add(local_name_len)
            .ok_or_else(|| fail("local filename length overflow".into()))?;
        let data_start = local_name_end
            .checked_add(local_extra_len)
            .ok_or_else(|| fail("local extra-field length overflow".into()))?;
        let data_end = data_start
            .checked_add(compressed_size as usize)
            .ok_or_else(|| fail("compressed entry length overflow".into()))?;
        if local_name_end > archive.len()
            || data_end > archive.len()
            || &archive[local_name_start..local_name_end] != raw_name
        {
            return Err(fail(format!(
                "entry '{normalized}' local header does not match its central record"
            )));
        }
        let compressed = &archive[data_start..data_end];
        let data = match method {
            0 => {
                if compressed_size != uncompressed_size {
                    return Err(fail(format!(
                        "stored entry '{normalized}' has inconsistent sizes"
                    )));
                }
                compressed.to_vec()
            }
            8 => {
                let mut decoder = DeflateDecoder::new(compressed);
                let mut decoded = Vec::with_capacity(uncompressed_len);
                let mut chunk = [0_u8; 64 * 1024];
                loop {
                    let read = decoder
                        .read(&mut chunk)
                        .map_err(|e| fail(format!("DEFLATE failed for '{normalized}': {e}")))?;
                    if read == 0 {
                        break;
                    }
                    if decoded.len().saturating_add(read) > uncompressed_len
                        || decoded.len().saturating_add(read) > MAX_ZIP_ENTRY_BYTES
                    {
                        return Err(fail(format!(
                            "entry '{normalized}' expands beyond its declared or permitted size"
                        )));
                    }
                    decoded.extend_from_slice(&chunk[..read]);
                }
                decoded
            }
            other => {
                return Err(fail(format!(
                    "entry '{normalized}' uses unsupported compression method {other}"
                )));
            }
        };
        if data.len() != uncompressed_len {
            return Err(fail(format!(
                "entry '{normalized}' decompressed to {} bytes, expected {uncompressed_len}",
                data.len()
            )));
        }
        if crc32(&data) != expected_crc {
            return Err(fail(format!(
                "CRC-32 verification failed for '{normalized}'"
            )));
        }
        let next_total = index
            .total_bytes
            .checked_add(data.len() as u64)
            .ok_or_else(|| fail("total uncompressed size overflow".into()))?;
        if next_total > MAX_ZIP_TOTAL_BYTES {
            return Err(fail(
                "archive exceeds the 2 GiB uncompressed route limit".into(),
            ));
        }
        index
            .insert(&normalized, data)
            .map_err(|e| fail(e.to_string()))?;
    }
    Ok(index)
}

fn read_u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset.checked_add(2)?)?.try_into().ok()?,
    ))
}
fn read_u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?,
    ))
}
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// Safe canonical route-relative path. Absolute paths, drive prefixes, NULs,
/// and traversal above the route root are rejected before storage lookup.
pub fn normalize_route_path(path: &str) -> Result<String, RouteFsError> {
    let normalized = path.replace('\\', "/");
    let invalid = |reason: &str| RouteFsError::InvalidPath {
        path: path.to_owned(),
        reason: reason.to_owned(),
    };

    if normalized.starts_with('/') || normalized.contains(':') || normalized.contains('\0') {
        return Err(invalid(
            "absolute, drive-prefixed, or NUL-containing paths are forbidden",
        ));
    }

    let mut parts: Vec<&str> = Vec::new();
    for component in normalized.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(invalid("path escapes the route root"));
                }
            }
            other => parts.push(other),
        }
    }

    if parts.is_empty() {
        return Err(invalid("path resolves to the route root"));
    }
    Ok(parts.join("/"))
}

fn resolve_asset_reference(source_file: &str, asset_path: &str) -> Result<String, RouteFsError> {
    let asset_path = asset_path.replace('\\', "/");
    if asset_path.starts_with('/') || asset_path.contains(':') || asset_path.contains('\0') {
        return Err(RouteFsError::InvalidPath {
            path: asset_path,
            reason: "absolute, drive-prefixed, or NUL-containing asset references are forbidden"
                .to_owned(),
        });
    }
    let parent = source_file
        .rsplit_once('/')
        .map_or("", |(parent, _)| parent);
    let joined = if parent.is_empty() {
        asset_path
    } else {
        format!("{parent}/{asset_path}")
    };
    normalize_route_path(&joined)
}

fn resolve_include_path(
    including_source: &str,
    include_path: &str,
) -> Result<String, RouteFsError> {
    let source = normalize_route_path(including_source)?;
    let include = include_path.replace('\\', "/");
    if include.starts_with('/') || include.contains(':') || include.contains('\0') {
        return Err(RouteFsError::InvalidPath {
            path: include_path.to_owned(),
            reason: "absolute, drive-prefixed, or NUL-containing include paths are forbidden"
                .to_owned(),
        });
    }

    let parent = source.rsplit_once('/').map_or("", |(parent, _)| parent);
    let joined = if parent.is_empty() {
        include
    } else {
        format!("{parent}/{include}")
    };
    normalize_route_path(&joined)
}

fn decode_text(path: &str, bytes: &[u8]) -> Result<String, RouteFsError> {
    let invalid = |reason: &str| RouteFsError::InvalidText {
        path: path.to_owned(),
        reason: reason.to_owned(),
    };

    if let Some(content) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8(content.to_vec()).map_err(|error| invalid(&error.to_string()));
    }
    if let Some(content) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(path, content, true);
    }
    if let Some(content) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16(path, content, false);
    }
    String::from_utf8(bytes.to_vec()).map_err(|error| invalid(&error.to_string()))
}

fn decode_utf16(path: &str, bytes: &[u8], little_endian: bool) -> Result<String, RouteFsError> {
    let invalid = |reason: &str| RouteFsError::InvalidText {
        path: path.to_owned(),
        reason: reason.to_owned(),
    };
    let (pairs, remainder) = bytes.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(invalid("UTF-16 byte count is not even"));
    }

    let units: Vec<u16> = pairs
        .iter()
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes(*pair)
            } else {
                u16::from_be_bytes(*pair)
            }
        })
        .collect();

    char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .map_err(|error| invalid(&error.to_string()))
}

/// Connects the virtual route index to the STF include resolver. The same
/// resolver can open the root file and resolve nested includes consistently.
#[derive(Clone, Debug)]
pub struct RouteStfResolver {
    index: Arc<RouteFileIndex>,
}

impl RouteStfResolver {
    pub fn new(index: Arc<RouteFileIndex>) -> Self {
        Self { index }
    }

    pub fn index(&self) -> &Arc<RouteFileIndex> {
        &self.index
    }

    pub fn open_reader(&self, path: &str) -> Result<StfReader<Self>, RouteFsError> {
        let normalized = normalize_route_path(path)?;
        let document = self.index.read_stf_document(&normalized)?;
        Ok(StfReader::new(
            normalized,
            document.body,
            document.first_body_line,
            self.clone(),
        ))
    }
}

impl IncludeResolver for RouteStfResolver {
    fn resolve(
        &self,
        including_source: &str,
        include_path: &str,
    ) -> Result<ResolvedStfSource, StfError> {
        let path =
            resolve_include_path(including_source, include_path).map_err(|error| StfError {
                source_name: including_source.to_owned(),
                line_number: 1,
                message: error.to_string(),
            })?;
        let text = self.index.read_text(&path).map_err(|error| StfError {
            source_name: including_source.to_owned(),
            line_number: 1,
            message: error.to_string(),
        })?;
        let document = split_simis_document(&text);
        Ok(ResolvedStfSource {
            source_name: path,
            contents: document.body,
            simis_header_consumed: document.signature.is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zip_fixture(name: &str, data: &[u8], method: u16) -> Vec<u8> {
        use std::io::Write;

        let compressed = if method == 8 {
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(data).unwrap();
            encoder.finish().unwrap()
        } else {
            data.to_vec()
        };
        let name_bytes = name.as_bytes();
        let crc = crc32(data);
        let mut local = Vec::new();
        local.extend(0x0403_4b50_u32.to_le_bytes());
        local.extend(20_u16.to_le_bytes());
        local.extend(0x0800_u16.to_le_bytes());
        local.extend(method.to_le_bytes());
        local.extend(0_u16.to_le_bytes());
        local.extend(0_u16.to_le_bytes());
        local.extend(crc.to_le_bytes());
        local.extend((compressed.len() as u32).to_le_bytes());
        local.extend((data.len() as u32).to_le_bytes());
        local.extend((name_bytes.len() as u16).to_le_bytes());
        local.extend(0_u16.to_le_bytes());
        local.extend(name_bytes);
        local.extend(&compressed);

        let mut central = Vec::new();
        central.extend(0x0201_4b50_u32.to_le_bytes());
        central.extend(0x0314_u16.to_le_bytes());
        central.extend(20_u16.to_le_bytes());
        central.extend(0x0800_u16.to_le_bytes());
        central.extend(method.to_le_bytes());
        central.extend(0_u16.to_le_bytes());
        central.extend(0_u16.to_le_bytes());
        central.extend(crc.to_le_bytes());
        central.extend((compressed.len() as u32).to_le_bytes());
        central.extend((data.len() as u32).to_le_bytes());
        central.extend((name_bytes.len() as u16).to_le_bytes());
        central.extend(0_u16.to_le_bytes());
        central.extend(0_u16.to_le_bytes());
        central.extend(0_u16.to_le_bytes());
        central.extend(0_u16.to_le_bytes());
        central.extend((0o100644_u32 << 16).to_le_bytes());
        central.extend(0_u32.to_le_bytes());
        central.extend(name_bytes);

        let central_offset = local.len() as u32;
        let central_size = central.len() as u32;
        let mut archive = local;
        archive.extend(&central);
        archive.extend(0x0605_4b50_u32.to_le_bytes());
        archive.extend(0_u16.to_le_bytes());
        archive.extend(0_u16.to_le_bytes());
        archive.extend(1_u16.to_le_bytes());
        archive.extend(1_u16.to_le_bytes());
        archive.extend(central_size.to_le_bytes());
        archive.extend(central_offset.to_le_bytes());
        archive.extend(0_u16.to_le_bytes());
        archive
    }

    #[test]
    fn imports_stored_and_deflated_zip_entries_with_crc_checks() {
        let stored = zip_fixture("Route/route.trk", b"Route ( Demo )", 0);
        let stored_index = RouteFileIndex::from_zip_bytes(&stored).unwrap();
        assert_eq!(
            stored_index.read_bytes("route/ROUTE.TRK").unwrap().as_ref(),
            b"Route ( Demo )"
        );

        let deflated = zip_fixture("Route/world/00000001.w", b"world tile payload", 8);
        let deflated_index = RouteFileIndex::from_zip_bytes(&deflated).unwrap();
        assert_eq!(
            deflated_index
                .read_bytes("route/world/00000001.w")
                .unwrap()
                .as_ref(),
            b"world tile payload"
        );
    }

    #[test]
    fn rejects_zip_entries_that_escape_the_route_root() {
        let archive = zip_fixture("../outside.trk", b"unsafe", 0);
        assert!(matches!(
            RouteFileIndex::from_zip_bytes(&archive),
            Err(RouteFsError::InvalidArchive { .. })
        ));
    }

    #[test]
    fn looks_up_paths_case_insensitively_and_normalizes_separators() {
        let mut index = RouteFileIndex::new();
        index
            .insert("GLOBAL\\TSECTION.DAT", b"sections".to_vec())
            .unwrap();
        assert_eq!(
            &*index.read_bytes("global/tsection.dat").unwrap(),
            b"sections"
        );
        assert!(index.contains("Global/TSection.Dat").unwrap());
        assert_eq!(index.file_count(), 1);
        assert_eq!(index.total_bytes(), 8);
    }

    #[test]
    fn loads_terrain_height_and_flags_from_sibling_route_files() {
        fn binary_block(id: u16, payload: &[u8]) -> Vec<u8> {
            let mut block = Vec::new();
            block.extend(id.to_le_bytes());
            block.extend(0_u16.to_le_bytes());
            block.extend((payload.len() as u32 + 1).to_le_bytes());
            block.push(0);
            block.extend(payload);
            block
        }
        fn stf_string(value: &str) -> Vec<u8> {
            let units: Vec<u16> = value.encode_utf16().collect();
            let mut bytes = (units.len() as u16).to_le_bytes().to_vec();
            for unit in units {
                bytes.extend(unit.to_le_bytes());
            }
            bytes
        }

        let mut samples = binary_block(140, &2_i32.to_le_bytes());
        samples.extend(binary_block(146, &stf_string("tile.y")));
        samples.extend(binary_block(147, &stf_string("tile.e")));
        let terrain_block = binary_block(139, &samples);
        let mut tile_bytes = b"SIMISA@@@@@@@@@@".to_vec();
        let mut subheader = [0_u8; 16];
        subheader[..8].copy_from_slice(b"JINX0b1b");
        tile_bytes.extend(subheader);
        tile_bytes.extend(binary_block(136, &terrain_block));

        let mut index = RouteFileIndex::new();
        index.insert("ROUTE/TILES/TILE.T", tile_bytes).unwrap();
        index
            .insert("ROUTE/TILES/TILE_Y.RAW", vec![1, 0, 2, 0, 3, 0, 4, 0])
            .unwrap();
        index
            .insert("ROUTE/TILES/TILE_F.RAW", vec![0, 4, 1, 4])
            .unwrap();

        let tile = index.read_terrain_tile("route/tiles/tile.t").unwrap();
        assert_eq!(tile.elevation.as_ref().unwrap().get(0, 1), Some(3));
        assert_eq!(
            tile.flags.as_ref().unwrap().is_vertex_hidden(1, 0),
            Some(true)
        );
    }

    #[test]
    fn resolves_service_to_consist_rolling_stock_and_path() {
        let mut index = RouteFileIndex::new();
        index.insert(
            "SERVICES/FREIGHT.SRV",
            b"SIMISA@@@@@@@@@@JINX0t1t\nService_Definition ( Name ( \"Freight service\" ) Train_Config ( \"Freight.con\" ) PathID ( \"MainLine.pat\" ) )".to_vec(),
        ).unwrap();
        index.insert(
            "TRAINS/CONSISTS/FREIGHT.CON",
            b"SIMISA@@@@@@@@@@JINX0t1t\nTrain ( TrainCfg ( \"Freight\" Engine ( UiD ( 1 ) EngineData ( \"GP38\" \"GP38\" ) ) ) )".to_vec(),
        ).unwrap();
        index.insert(
            "TRAINS/TRAINSET/GP38/GP38.ENG",
            b"SIMISA@@@@@@@@@@JINX0t1t\nWagon ( Engine ( Type ( Diesel ) ) WagonShape ( \"gp38.s\" ) )".to_vec(),
        ).unwrap();
        index
            .insert("TRAINS/TRAINSET/GP38/gp38.s", vec![0; 0])
            .unwrap();
        index
            .insert("PATHS/MAINLINE.PAT", b"placeholder path fixture".to_vec())
            .unwrap();

        let resolved = index.resolve_service("services/freight.srv").unwrap();
        assert_eq!(resolved.service.name.as_deref(), Some("Freight service"));
        assert_eq!(
            resolved.consist_path.as_deref(),
            Some("TRAINS/CONSISTS/Freight.con")
        );
        assert_eq!(resolved.consist.as_ref().unwrap().vehicles.len(), 1);
        assert_eq!(
            resolved.consist.as_ref().unwrap().unresolved_vehicles.len(),
            0
        );
        assert_eq!(resolved.path_file_exists, Some(true));
        assert!(resolved.unresolved_references.is_empty());
    }

    #[test]
    fn service_resolution_reports_missing_references_without_panicking() {
        let mut index = RouteFileIndex::new();
        index.insert(
            "SERVICES/BROKEN.SRV",
            b"SIMISA@@@@@@@@@@JINX0t1t\nService_Definition ( Train_Config ( \"Missing.con\" ) PathID ( \"Missing.pat\" ) )".to_vec(),
        ).unwrap();
        let resolved = index.resolve_service("SERVICES/BROKEN.SRV").unwrap();
        assert!(resolved.consist.is_none());
        assert_eq!(resolved.path_file_exists, Some(false));
        assert_eq!(resolved.unresolved_references.len(), 2);
    }

    #[test]
    fn resolves_consist_rolling_stock_and_shape_dependencies() {
        let mut index = RouteFileIndex::new();
        index.insert(
            "TRAINS/CONSISTS/FREIGHT.CON",
            b"SIMISA@@@@@@@@@@JINX0t1t\nTrain ( TrainCfg ( \"Freight\" Engine ( UiD ( 1 ) EngineData ( \"GP38\" \"GP38\" ) ) Wagon ( UiD ( 2 ) WagonData ( \"BOXCAR\" \"BOXCAR\" ) ) Wagon ( UiD ( 3 ) WagonData ( \"MISSING\" \"MISSING\" ) ) ) )".to_vec(),
        ).unwrap();
        index.insert(
            "TRAINS/TRAINSET/GP38/GP38.ENG",
            b"SIMISA@@@@@@@@@@JINX0t1t\nWagon ( Engine ( Type ( Diesel ) ) WagonShape ( \"gp38.s\" ) )".to_vec(),
        ).unwrap();
        index
            .insert("TRAINS/TRAINSET/GP38/gp38.s", vec![0; 0])
            .unwrap();
        index
            .insert(
                "TRAINS/TRAINSET/BOXCAR/BOXCAR.WAG",
                b"SIMISA@@@@@@@@@@JINX0t1t\nWagon ( WagonShape ( \"boxcar.s\" ) )".to_vec(),
            )
            .unwrap();

        let resolved = index
            .resolve_consist("trains/consists/freight.con")
            .unwrap();
        assert_eq!(resolved.vehicles.len(), 2);
        assert_eq!(resolved.unresolved_vehicles.len(), 1);
        assert_eq!(
            resolved.vehicles[0].definition.kind,
            openrails_rollingstock::RollingStockKind::Locomotive
        );
        assert!(resolved.vehicles[0].shape_dependencies[0].exists);
        assert!(!resolved.vehicles[1].shape_dependencies[0].exists);
        assert_eq!(resolved.unresolved_vehicles[0].uid, Some(3));
    }

    #[test]
    fn rejects_asset_references_that_escape_the_route_root() {
        assert!(
            resolve_asset_reference("TRAINS/TRAINSET/GP38/GP38.ENG", "../../../../../outside.s")
                .is_err()
        );
        assert!(resolve_asset_reference("TRAINS/TRAINSET/GP38/GP38.ENG", "C:/outside.s").is_err());
    }

    #[test]
    fn parses_activity_file_through_route_stf_resolver() {
        let mut index = RouteFileIndex::new();
        index
            .insert(
                "ACTIVITIES/MORNING.ACT",
                b"SIMISA@@@@@@@@@@JINX0t1t\nTr_Activity ( Tr_Activity_Header ( RouteID ( \"SCE\" ) Name ( \"Morning\" ) ) Tr_Activity_File ( Player_Service_Definition ( \"Freight.con\" ) ) )".to_vec(),
            )
            .unwrap();
        let activity = index.read_activity("activities/morning.act").unwrap();
        assert_eq!(activity.header.route_id.as_deref(), Some("SCE"));
        assert_eq!(activity.header.name.as_deref(), Some("Morning"));
        assert_eq!(
            activity.file.unwrap().player_service.unwrap().name,
            "Freight.con"
        );
    }

    #[test]
    fn parses_service_and_traffic_files_through_route_stf_resolver() {
        let mut index = RouteFileIndex::new();
        index
            .insert(
                "SERVICES/FREIGHT.SRV",
                b"SIMISA@@@@@@@@@@JINX0t1t\nService_Definition ( Serial ( 2 ) Name ( \"Freight\" ) Train_Config ( \"Freight.con\" ) PathID ( \"Main.pat\" ) Efficiency ( 0.9 ) )".to_vec(),
            )
            .unwrap();
        index
            .insert(
                "TRAFFIC/WEEKDAY.TRF",
                b"SIMISA@@@@@@@@@@JINX0t1t\nTraffic_Definition ( \"Weekday\" Serial ( 1 ) Service_Definition ( \"Freight.srv\" 3600 PlatformStartID ( 55 ) ) )".to_vec(),
            )
            .unwrap();
        let service = index.read_service("services/freight.srv").unwrap();
        assert_eq!(service.name.as_deref(), Some("Freight"));
        assert_eq!(service.efficiency, Some(0.9));
        let traffic = index.read_traffic("traffic/weekday.trf").unwrap();
        assert_eq!(traffic.name, "Weekday");
        assert_eq!(traffic.services[0].items[0].platform_start_id, 55);
    }

    #[test]
    fn parses_consist_definitions_through_route_stf_resolver() {
        let contents = b"SIMISA@@@@@@@@@@JINX0t1t\nTrain ( TrainCfg ( \"Freight service\" Engine ( UiD ( 1 ) EngineData ( \"GP38\" \"GP38\" ) ) Wagon ( UiD ( 2 ) WagonData ( \"Boxcar\" \"BOXCAR\" ) ) ) )".to_vec();
        let mut index = RouteFileIndex::new();
        index
            .insert("TRAINS/CONSISTS/FREIGHT.CON", contents)
            .unwrap();
        let consist = index.read_consist("trains/consists/freight.con").unwrap();
        assert_eq!(consist.name, "Freight service");
        assert_eq!(consist.vehicles.len(), 2);
        assert_eq!(
            consist.vehicles[0].kind,
            openrails_consist::ConsistVehicleKind::Engine
        );
        assert_eq!(consist.vehicles[1].folder.as_deref(), Some("BOXCAR"));
    }

    #[test]
    fn parses_rolling_stock_definitions_through_route_stf_resolver() {
        let contents =
            b"SIMISA@@@@@@@@@@JINX0t1t\nWagon ( WagonShape ( \"freight.s\" ) Mass ( 80t ) )"
                .to_vec();
        let mut index = RouteFileIndex::new();
        index.insert("ROUTE/TRAINS/FREIGHT.WAG", contents).unwrap();
        let wagon = index
            .read_rolling_stock("route/trains/freight.wag")
            .unwrap();
        assert_eq!(wagon.shape_file.as_deref(), Some("freight.s"));
        assert_eq!(wagon.mass_kg, Some(80_000.0));
    }

    #[test]
    fn parses_world_tile_from_shared_route_index_buffers() {
        let mut bytes = b"SIMISA@@@@@@@@@@".to_vec();
        let mut subheader = [0_u8; 16];
        subheader[..8].copy_from_slice(b"JINX0w1b");
        bytes.extend_from_slice(&subheader);
        bytes.extend(75_u16.to_le_bytes());
        bytes.extend(0_u16.to_le_bytes());
        bytes.extend(1_u32.to_le_bytes());
        bytes.push(0);

        let mut index = RouteFileIndex::new();
        index
            .insert("ROUTE/WORLD/W-000000+000000.W", bytes)
            .unwrap();
        let tile = index
            .read_world_tile("route/world/w-000000+000000.w", 0, 0)
            .unwrap();
        assert_eq!(tile.tile_x, 0);
        assert_eq!(tile.tile_z, 0);
        assert!(tile.objects.is_empty());
    }

    #[test]
    fn parses_shape_files_from_shared_route_index_buffers() {
        let mut bytes = b"SIMISA@@@@@@@@@@".to_vec();
        let mut subheader = [0_u8; 16];
        subheader[..8].copy_from_slice(b"JINX0b1b");
        bytes.extend_from_slice(&subheader);
        bytes.extend_from_slice(&71_u16.to_le_bytes());
        bytes.extend_from_slice(&0_u16.to_le_bytes());
        bytes.extend_from_slice(&1_u32.to_le_bytes());
        bytes.push(0);

        let mut index = RouteFileIndex::new();
        index.insert("SHAPES/fixture.s", bytes).unwrap();
        let shape = index.read_shape_file("shapes/fixture.s").unwrap();
        assert!(shape.points.is_empty());
        assert!(shape.lod_controls.is_empty());
    }

    #[test]
    fn rejects_absolute_drive_and_root_escape_paths() {
        for path in ["/outside/file", "C:/outside/file", "../../outside/file"] {
            assert!(normalize_route_path(path).is_err(), "{path}");
        }
    }

    #[test]
    fn rejects_case_insensitive_duplicate_paths() {
        let mut index = RouteFileIndex::new();
        index.insert("GLOBAL/TSECTION.DAT", vec![1]).unwrap();
        assert!(matches!(
            index.insert("global/tsection.dat", vec![2]),
            Err(RouteFsError::DuplicatePath { .. })
        ));
        assert_eq!(index.total_bytes(), 1);
    }

    #[test]
    fn decodes_utf8_and_bom_marked_utf16() {
        let mut index = RouteFileIndex::new();
        index
            .insert("utf8.stf", b"\xEF\xBB\xBFhello".to_vec())
            .unwrap();
        index
            .insert("utf16le.stf", vec![0xFF, 0xFE, b'h', 0, b'i', 0])
            .unwrap();
        index
            .insert("utf16be.stf", vec![0xFE, 0xFF, 0, b'h', 0, b'i'])
            .unwrap();
        assert_eq!(index.read_text("utf8.stf").unwrap(), "hello");
        assert_eq!(index.read_text("utf16le.stf").unwrap(), "hi");
        assert_eq!(index.read_text("utf16be.stf").unwrap(), "hi");
    }

    #[test]
    fn opens_simis_root_file_and_resolves_nested_includes() {
        let mut index = RouteFileIndex::new();
        index
            .insert(
                "route/main.stf",
                b"SIMISA@@@@@@@@@@JINX0t1t\nRoot ( include ( nested/part.stf ) )\n".to_vec(),
            )
            .unwrap();
        index
            .insert(
                "route/nested/part.stf",
                b"SIMISA@@@@@@@@@@JINX0t1t\nIncluded ( Value )\n".to_vec(),
            )
            .unwrap();

        let resolver = RouteStfResolver::new(Arc::new(index));
        let mut reader = resolver.open_reader("ROUTE\\MAIN.STF").unwrap();
        let mut tokens = Vec::new();
        loop {
            let token = reader.next_token().unwrap();
            if token.is_eof {
                break;
            }
            tokens.push(token.contents);
        }
        assert_eq!(tokens, ["Root", "(", "Included", "(", "Value", ")", ")"]);
    }

    #[test]
    fn opens_sbr_files_from_the_route_index_without_a_copy() {
        let mut bytes = b"SIMISA@@@@@@@@@@".to_vec();
        let mut subheader = [0_u8; 16];
        subheader[..8].copy_from_slice(b"JINX0t1t");
        bytes.extend_from_slice(&subheader);
        bytes.extend_from_slice(b"Route ( Demo )");

        let mut index = RouteFileIndex::new();
        index.insert("ROUTE/MAIN.TRK", bytes).unwrap();
        let file = index.read_sbr("route/main.trk").unwrap();
        assert_eq!(
            file.header.content_kind,
            openrails_sbr::SbrContentKind::Text
        );
        let openrails_sbr::SbrPayload::Text(text) = file.payload else {
            panic!("expected text SBR payload");
        };
        assert_eq!(text.as_bytes(), b"Route ( Demo )");
    }

    #[test]
    fn loads_track_database_through_route_index_and_simis_header() {
        let mut index = RouteFileIndex::new();
        index
            .insert(
                "ROUTE/NETWORK/TRACKDB.TDB",
                b"SIMISA@@@@@@@@@@JINX0t1t\nTrackDB ( TrackNodes ( 1 TrackNode ( 1 TrEndNode ( ) UiD ( 1 2 3 0 4 5 6 7 8 0 0 0 ) TrPins ( 1 0 TrPin ( 1 0 ) ) ) ) TrItemTable ( 1 EmptyItem ( TrItemId ( 0 ) ) ) )".to_vec(),
            )
            .unwrap();
        let database = index
            .read_track_database("route/network/trackdb.tdb")
            .unwrap();
        assert_eq!(database.track_nodes.len(), 2);
        assert_eq!(database.node(1).unwrap().index, 1);
        assert_eq!(
            database.item(0).unwrap().kind,
            openrails_trackdb::TrackItemKind::Empty
        );
    }

    #[test]
    fn loads_global_and_route_tsection_files_from_virtual_route() {
        let mut index = RouteFileIndex::new();

        let mut global = b"SIMISA@@@@@@@@@@JINX0T0t______".to_vec();
        global.push(10);
        global.extend_from_slice(
            b"TrackSections ( 100 TrackSection ( 1 SectionSize ( 2.5 10 ) ) ) TrackShapes ( 200 TrackShape ( 5 FileName ( track.s ) NumPaths ( 0 ) ) )",
        );
        index.insert("GLOBAL/TSECTION.DAT", global).unwrap();

        let mut route = b"SIMISA@@@@@@@@@@JINX0T0t______".to_vec();
        route.push(10);
        route.extend_from_slice(
            b"TrackSections ( 300 TrackSection ( SectionCurve ( 0 0 ) 10 5 0 ) ) SectionIdx ( 1 TrackPath ( 500 1 10 ) )",
        );
        index.insert("ROUTE/TSECTION.DAT", route).unwrap();

        let sections = index
            .read_track_sections("global/tsection.dat", Some("route/tsection.dat"))
            .unwrap();
        assert_eq!(
            sections
                .get_section(1)
                .unwrap()
                .size
                .as_ref()
                .unwrap()
                .length,
            10.0
        );
        assert_eq!(
            sections
                .get_section(10)
                .unwrap()
                .size
                .as_ref()
                .unwrap()
                .length,
            5.0
        );
        assert_eq!(sections.get_dynamic_path(500).unwrap().track_sections, [10]);
        assert_eq!(
            sections.get_shape(5).unwrap().file_name.as_deref(),
            Some("track.s")
        );
    }

    #[test]
    fn resolves_track_geometry_from_real_route_index_files() {
        let mut index = RouteFileIndex::new();

        let mut trackdb = b"SIMISA@@@@@@@@@@JINX0t1t".to_vec();
        trackdb.push(10);
        trackdb.extend_from_slice(
            b"TrackDB ( TrackNodes ( 2 TrackNode ( 1 TrVectorNode ( TrVectorSections ( 1 10 0 0 0 0 0 0 00 0 0 0 0 0 0 0 0 ) TrItemRefs ( 0 ) ) TrPins ( 1 1 TrPin ( 2 0 ) TrPin ( 2 1 ) ) ) TrackNode ( 2 TrEndNode ( ) TrPins ( 1 0 TrPin ( 1 0 ) ) ) ) TrItemTable ( 0 ) )",
        );
        index.insert("ROUTE/TRACKDB.TDB", trackdb).unwrap();

        let mut tsection = b"SIMISA@@@@@@@@@@JINX0T0t______".to_vec();
        tsection.push(10);
        tsection.extend_from_slice(
            b"TrackSections ( 100 TrackSection ( 10 SectionSize ( 2 5 ) ) ) TrackShapes ( 0 )",
        );
        index.insert("GLOBAL/TSECTION.DAT", tsection).unwrap();

        let geometry = index
            .read_track_geometry("route/trackdb.tdb", "global/tsection.dat", None)
            .unwrap();
        assert_eq!(geometry.vector_sections.len(), 1);
        assert_eq!(geometry.vector_sections[0].section_chain, [10]);
        assert_eq!(geometry.vector_sections[0].length_m, 5.0);
        assert_eq!(geometry.edges.len(), 3);
    }

    #[test]
    fn nested_include_cannot_escape_route_root() {
        let mut index = RouteFileIndex::new();
        index
            .insert("route/main.stf", b"include ( ../../escape.stf )".to_vec())
            .unwrap();
        let resolver = RouteStfResolver::new(Arc::new(index));
        let mut reader = resolver.open_reader("route/main.stf").unwrap();
        let error = reader.next_token().unwrap_err();
        assert!(error.message.contains("escapes the route root"));
    }
}
