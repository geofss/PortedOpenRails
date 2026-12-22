// SPDX-License-Identifier: GPL-3.0-or-later
//! Rust port of the Open Rails MSTS track database data model and STF loader.
//! Source reference: Open Rails Source/Orts.Formats.Msts/TrackDatabaseFile.cs.

#![forbid(unsafe_code)]

use openrails_stf::{StfDocument, StfElement};
use std::error::Error;
use std::fmt;

const MAX_TRACK_RECORDS: usize = 2_000_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrackDbError {
    pub source_name: String,
    pub line_number: usize,
    pub message: String,
}

impl TrackDbError {
    fn at(element: &StfElement, message: impl Into<String>) -> Self {
        let token = element.source();
        Self {
            source_name: token.source_name.clone(),
            line_number: token.line_number,
            message: message.into(),
        }
    }

    fn document(message: impl Into<String>) -> Self {
        Self {
            source_name: String::new(),
            line_number: 1,
            message: message.into(),
        }
    }
}

impl fmt::Display for TrackDbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.source_name, self.line_number, self.message
        )
    }
}

impl Error for TrackDbError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrackDbWarning {
    pub source_name: String,
    pub line_number: usize,
    pub message: String,
}

impl TrackDbWarning {
    fn at(element: &StfElement, message: impl Into<String>) -> Self {
        let token = element.source();
        Self {
            source_name: token.source_name.clone(),
            line_number: token.line_number,
            message: message.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackDatabase {
    /// Native TrackNodes uses a one-based array; element zero is always None.
    pub track_nodes: Vec<Option<TrackNode>>,
    /// Track item IDs are zero-based and correspond to their table indices.
    pub track_items: Vec<Option<TrackItem>>,
    pub warnings: Vec<TrackDbWarning>,
}

impl TrackDatabase {
    pub fn parse(document: &StfDocument) -> Result<Self, TrackDbError> {
        let root = document
            .block_named("trackdb")
            .ok_or_else(|| TrackDbError::document("Missing TrackDB root block."))?;
        let mut warnings = Vec::new();

        let nodes_block = root
            .block_named("tracknodes")
            .ok_or_else(|| TrackDbError::at(root, "Missing TrackNodes block."))?;
        let node_count = parse_count(nodes_block, "TrackNodes")?;
        let node_capacity = node_count
            .checked_add(1)
            .ok_or_else(|| TrackDbError::at(nodes_block, "TrackNodes count overflow."))?;
        let mut track_nodes = vec![None; node_capacity];
        let mut parsed_nodes = 0usize;

        for (ordinal, element) in nodes_block.blocks_named("tracknode").enumerate() {
            if ordinal >= node_count {
                warnings.push(TrackDbWarning::at(
                    element,
                    "Extra TrackNode beyond declared TrackNodes count.",
                ));
                continue;
            }
            let node = TrackNode::parse(element, node_count, &mut warnings)?;
            let expected_index = ordinal + 1;
            if node.index as usize != expected_index {
                return Err(TrackDbError::at(
                    element,
                    format!(
                        "TrackNode index {} does not match native table position {expected_index}.",
                        node.index
                    ),
                ));
            }
            track_nodes[expected_index] = Some(node);
            parsed_nodes += 1;
        }
        if parsed_nodes < node_count {
            warnings.push(TrackDbWarning::at(
                nodes_block,
                format!(
                    "{} TrackNode record(s) missing from declared count {node_count}.",
                    node_count - parsed_nodes
                ),
            ));
        }

        let track_items = if let Some(items_block) = root.block_named("tritemtable") {
            parse_item_table(items_block, &mut warnings)?
        } else {
            warnings.push(TrackDbWarning::at(root, "Missing TrItemTable block."));
            Vec::new()
        };

        Ok(Self {
            track_nodes,
            track_items,
            warnings,
        })
    }

    pub fn node(&self, index: usize) -> Option<&TrackNode> {
        self.track_nodes.get(index).and_then(Option::as_ref)
    }

    pub fn item(&self, index: usize) -> Option<&TrackItem> {
        self.track_items.get(index).and_then(Option::as_ref)
    }

    /// Native lookup used by switch shapes to find the junction identified by
    /// its world-file UiD on a specific world tile.
    pub fn get_junction_node(
        &self,
        tile_x: i32,
        tile_z: i32,
        world_id: i32,
    ) -> Option<&TrackJunctionNode> {
        self.track_nodes.iter().flatten().find_map(|node| {
            let uid = node.uid.as_ref()?;
            let TrackNodeKind::Junction(junction) = &node.kind else {
                return None;
            };
            (uid.world_tile_x == tile_x && uid.world_tile_z == tile_z && uid.world_id == world_id)
                .then_some(junction)
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackNode {
    pub index: u32,
    pub uid: Option<TrackUid>,
    pub kind: TrackNodeKind,
    pub input_pins: u32,
    pub output_pins: u32,
    pub pins: Vec<TrackPin>,
}

impl TrackNode {
    fn parse(
        element: &StfElement,
        node_count: usize,
        warnings: &mut Vec<TrackDbWarning>,
    ) -> Result<Self, TrackDbError> {
        let index = parse_u32(
            atom_at(element, 0, "TrackNode index")?,
            element,
            "TrackNode index",
        )?;
        let uid = element
            .block_named("uid")
            .map(TrackUid::parse)
            .transpose()?;
        let junction = element
            .block_named("trjunctionnode")
            .map(TrackJunctionNode::parse)
            .transpose()?;
        let vector = element
            .block_named("trvectornode")
            .map(|block| TrackVectorNode::parse(block, warnings))
            .transpose()?;
        let is_end = element.block_named("trendnode").is_some();

        let (input_pins, output_pins, pins) = if let Some(pin_block) = element.block_named("trpins")
        {
            parse_pins(pin_block, node_count, warnings)?
        } else {
            (0, 0, Vec::new())
        };

        let kind_count =
            usize::from(junction.is_some()) + usize::from(vector.is_some()) + usize::from(is_end);
        if kind_count > 1 {
            warnings.push(TrackDbWarning::at(
                element,
                "TrackNode declares more than one node kind.",
            ));
        }

        let expected = if junction.is_some() {
            (1, 2, 3)
        } else if vector.is_some() {
            (1, 1, 2)
        } else if is_end {
            (1, 0, 1)
        } else {
            (0, 0, 0)
        };
        if input_pins != expected.0 || output_pins != expected.1 || pins.len() != expected.2 {
            warnings.push(TrackDbWarning::at(
                element,
                format!(
                    "TrackNode {index} pin layout differs from native expectations: expected {}/{}/{} input/output/total, got {input_pins}/{output_pins}/{}.",
                    expected.0,
                    expected.1,
                    expected.2,
                    pins.len()
                ),
            ));
        }

        Ok(Self {
            index,
            uid,
            kind: if let Some(junction) = junction {
                TrackNodeKind::Junction(junction)
            } else if let Some(vector) = vector {
                TrackNodeKind::Vector(vector)
            } else if is_end {
                TrackNodeKind::End
            } else {
                TrackNodeKind::Unknown
            },
            input_pins,
            output_pins,
            pins,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TrackNodeKind {
    End,
    Junction(TrackJunctionNode),
    Vector(TrackVectorNode),
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackPin {
    pub link: i32,
    pub direction: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackUid {
    pub world_tile_x: i32,
    pub world_tile_z: i32,
    pub world_id: i32,
    pub tile_x: i32,
    pub tile_z: i32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub ax: f32,
    pub ay: f32,
    pub az: f32,
}

impl TrackUid {
    fn parse(element: &StfElement) -> Result<Self, TrackDbError> {
        let values = collect_atoms(element);
        require_len(element, &values, 12, "UiD")?;
        Ok(Self {
            world_tile_x: parse_i32(values[0], element, "UiD WorldTileX")?,
            world_tile_z: parse_i32(values[1], element, "UiD WorldTileZ")?,
            world_id: parse_i32(values[2], element, "UiD WorldId")?,
            tile_x: parse_i32(values[4], element, "UiD TileX")?,
            tile_z: parse_i32(values[5], element, "UiD TileZ")?,
            x: parse_f32(values[6], element, "UiD X")?,
            y: parse_f32(values[7], element, "UiD Y")?,
            z: parse_f32(values[8], element, "UiD Z")?,
            ax: parse_f32(values[9], element, "UiD AX")?,
            ay: parse_f32(values[10], element, "UiD AY")?,
            az: parse_f32(values[11], element, "UiD AZ")?,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackJunctionNode {
    pub shape_index: u32,
}

impl TrackJunctionNode {
    fn parse(element: &StfElement) -> Result<Self, TrackDbError> {
        let values = collect_atoms(element);
        require_len(element, &values, 2, "TrJunctionNode")?;
        Ok(Self {
            shape_index: parse_u32(values[1], element, "junction shape index")?,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackVectorNode {
    pub sections: Vec<TrackVectorSection>,
    pub item_refs: Vec<u32>,
}

impl TrackVectorNode {
    fn parse(
        element: &StfElement,
        warnings: &mut Vec<TrackDbWarning>,
    ) -> Result<Self, TrackDbError> {
        let sections = if let Some(block) = element.block_named("trvectorsections") {
            parse_vector_sections(block, warnings)?
        } else {
            Vec::new()
        };
        let item_refs = if let Some(block) = element.block_named("tritemrefs") {
            parse_item_refs(block, warnings)?
        } else {
            Vec::new()
        };
        Ok(Self {
            sections,
            item_refs,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackVectorSection {
    pub section_index: u32,
    pub shape_index: u32,
    pub world_file_name_x: i32,
    pub world_file_name_z: i32,
    pub world_file_uid: u32,
    pub flag1: i32,
    pub flag2: i32,
    pub flags_text: String,
    pub tile_x: i32,
    pub tile_z: i32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub ax: f32,
    pub ay: f32,
    pub az: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrackItemKind {
    Crossover,
    Signal,
    SpeedPost,
    Platform,
    SoundRegion,
    Empty,
    LevelCrossing,
    Siding,
    Hazard,
    Pickup,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackItem {
    pub id: u32,
    pub kind: TrackItemKind,
    pub position: Option<TrackItemPosition>,
    pub p_data: Option<TrackItemPData>,
    pub s_data: Option<TrackItemSData>,
    pub item_name: Option<String>,
    /// Derived item-specific fields remain available for later typed ports.
    pub extra_blocks: Vec<StfElement>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackItemPosition {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub tile_x: i32,
    pub tile_z: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackItemPData {
    pub px: f32,
    pub pz: f32,
    pub tile_px: i32,
    pub tile_pz: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackItemSData {
    pub s_data1: f32,
    pub s_data2: String,
}

fn parse_item_table(
    element: &StfElement,
    warnings: &mut Vec<TrackDbWarning>,
) -> Result<Vec<Option<TrackItem>>, TrackDbError> {
    let count = parse_count(element, "TrItemTable")?;
    let mut items = vec![None; count];
    let mut parsed = 0usize;
    for child in element.children().into_iter().flatten() {
        let Some(name) = child.name() else {
            continue;
        };
        let Some(kind) = item_kind(name) else {
            continue;
        };
        if parsed >= count {
            warnings.push(TrackDbWarning::at(
                child,
                "Extra TrItem beyond declared TrItemTable count.",
            ));
            continue;
        }
        let item = TrackItem::parse(child, kind)?;
        let id = usize::try_from(item.id)
            .map_err(|_| TrackDbError::at(child, "TrItemId does not fit the table index."))?;
        if id >= count {
            return Err(TrackDbError::at(
                child,
                format!(
                    "TrItemId {} is outside declared table size {count}.",
                    item.id
                ),
            ));
        }
        if items[id].is_some() {
            return Err(TrackDbError::at(
                child,
                format!("Duplicate TrItemId {}.", item.id),
            ));
        }
        if id != parsed {
            warnings.push(TrackDbWarning::at(
                child,
                format!("TrItemId {} appears at table position {parsed}.", item.id),
            ));
        }
        items[id] = Some(item);
        parsed += 1;
    }
    if parsed < count {
        warnings.push(TrackDbWarning::at(
            element,
            format!(
                "{} TrItem record(s) missing from declared count {count}.",
                count - parsed
            ),
        ));
    }
    Ok(items)
}

impl TrackItem {
    fn parse(element: &StfElement, kind: TrackItemKind) -> Result<Self, TrackDbError> {
        let id_block = element
            .block_named("tritemid")
            .ok_or_else(|| TrackDbError::at(element, "Track item is missing TrItemId."))?;
        let id = parse_u32(atom_at(id_block, 0, "TrItemId")?, id_block, "TrItemId")?;

        let position = element
            .block_named("tritemrdata")
            .map(parse_item_position)
            .transpose()?;
        let p_data = element
            .block_named("tritempdata")
            .map(parse_item_pdata)
            .transpose()?;
        let s_data = element
            .block_named("tritemsdata")
            .map(parse_item_sdata)
            .transpose()?;
        let item_name = ["platformname", "sidingname"]
            .iter()
            .find_map(|name| element.block_named(name))
            .and_then(|block| block.atom_values().next())
            .map(str::to_owned);

        let extra_blocks = element
            .children()
            .into_iter()
            .flatten()
            .filter(|child| {
                !matches!(
                    child.name().map(str::to_ascii_lowercase).as_deref(),
                    Some("tritemid" | "tritemrdata" | "tritempdata" | "tritemsdata")
                )
            })
            .cloned()
            .collect();

        Ok(Self {
            id,
            kind,
            position,
            p_data,
            s_data,
            item_name,
            extra_blocks,
        })
    }
}

fn parse_item_position(element: &StfElement) -> Result<TrackItemPosition, TrackDbError> {
    let values = collect_atoms(element);
    require_len(element, &values, 5, "TrItemRData")?;
    Ok(TrackItemPosition {
        x: parse_f32(values[0], element, "TrItemRData X")?,
        y: parse_f32(values[1], element, "TrItemRData Y")?,
        z: parse_f32(values[2], element, "TrItemRData Z")?,
        tile_x: parse_i32(values[3], element, "TrItemRData TileX")?,
        tile_z: parse_i32(values[4], element, "TrItemRData TileZ")?,
    })
}

fn parse_item_pdata(element: &StfElement) -> Result<TrackItemPData, TrackDbError> {
    let values = collect_atoms(element);
    require_len(element, &values, 4, "TrItemPData")?;
    Ok(TrackItemPData {
        px: parse_f32(values[0], element, "TrItemPData PX")?,
        pz: parse_f32(values[1], element, "TrItemPData PZ")?,
        tile_px: parse_i32(values[2], element, "TrItemPData TilePX")?,
        tile_pz: parse_i32(values[3], element, "TrItemPData TilePZ")?,
    })
}

fn parse_item_sdata(element: &StfElement) -> Result<TrackItemSData, TrackDbError> {
    let values = collect_atoms(element);
    require_len(element, &values, 2, "TrItemSData")?;
    Ok(TrackItemSData {
        s_data1: parse_f32(values[0], element, "TrItemSData SData1")?,
        s_data2: values[1].to_owned(),
    })
}

fn parse_pins(
    element: &StfElement,
    node_count: usize,
    warnings: &mut Vec<TrackDbWarning>,
) -> Result<(u32, u32, Vec<TrackPin>), TrackDbError> {
    let values = collect_atoms(element);
    require_len(element, &values, 2, "TrPins")?;
    let input_pins = parse_u32(values[0], element, "TrPins input count")?;
    let output_pins = parse_u32(values[1], element, "TrPins output count")?;
    let expected_count = input_pins
        .checked_add(output_pins)
        .ok_or_else(|| TrackDbError::at(element, "TrPins count overflow."))?
        as usize;

    let mut pins = Vec::new();
    for pin in element.blocks_named("trpin") {
        let pin_values = collect_atoms(pin);
        require_len(pin, &pin_values, 2, "TrPin")?;
        let link = parse_i32(pin_values[0], pin, "TrPin Link")?;
        let direction = parse_i32(pin_values[1], pin, "TrPin Direction")?;
        if link <= 0 || link as usize > node_count {
            warnings.push(TrackDbWarning::at(
                pin,
                format!("Track pin links to invalid TrackNode {link}."),
            ));
        }
        pins.push(TrackPin { link, direction });
    }
    if pins.len() != expected_count {
        warnings.push(TrackDbWarning::at(
            element,
            format!(
                "TrPins declares {expected_count} pin(s), but {} record(s) were found.",
                pins.len()
            ),
        ));
    }
    Ok((input_pins, output_pins, pins))
}

fn parse_vector_sections(
    element: &StfElement,
    warnings: &mut Vec<TrackDbWarning>,
) -> Result<Vec<TrackVectorSection>, TrackDbError> {
    let values = collect_atoms(element);
    let count = parse_count_from_first(element, &values, "TrVectorSections")?;
    let expected = count
        .checked_mul(16)
        .and_then(|value| value.checked_add(1))
        .ok_or_else(|| TrackDbError::at(element, "TrVectorSections value count overflow."))?;
    if values.len() < expected {
        warnings.push(TrackDbWarning::at(
            element,
            format!(
                "TrVectorSections declares {count} sections but only {} of {} required values are present.",
                values.len().saturating_sub(1),
                count * 16
            ),
        ));
    }
    let available = values.len().saturating_sub(1) / 16;
    let parsed_count = count.min(available);
    let mut sections = Vec::with_capacity(parsed_count);
    for index in 0..parsed_count {
        let start = 1 + index * 16;
        let v = &values[start..start + 16];
        sections.push(TrackVectorSection {
            section_index: parse_u32(v[0], element, "TrackVectorSection SectionIndex")?,
            shape_index: parse_u32(v[1], element, "TrackVectorSection ShapeIndex")?,
            world_file_name_x: parse_i32(v[2], element, "TrackVectorSection WFNameX")?,
            world_file_name_z: parse_i32(v[3], element, "TrackVectorSection WFNameZ")?,
            world_file_uid: parse_u32(v[4], element, "TrackVectorSection WorldFileUiD")?,
            flag1: parse_i32(v[5], element, "TrackVectorSection Flag1")?,
            flag2: parse_i32(v[6], element, "TrackVectorSection Flag2")?,
            flags_text: v[7].to_owned(),
            tile_x: parse_i32(v[8], element, "TrackVectorSection TileX")?,
            tile_z: parse_i32(v[9], element, "TrackVectorSection TileZ")?,
            x: parse_f32(v[10], element, "TrackVectorSection X")?,
            y: parse_f32(v[11], element, "TrackVectorSection Y")?,
            z: parse_f32(v[12], element, "TrackVectorSection Z")?,
            ax: parse_f32(v[13], element, "TrackVectorSection AX")?,
            ay: parse_f32(v[14], element, "TrackVectorSection AY")?,
            az: parse_f32(v[15], element, "TrackVectorSection AZ")?,
        });
    }
    if values.len() > expected {
        warnings.push(TrackDbWarning::at(
            element,
            "Extra values remain in TrVectorSections after declared sections.",
        ));
    }
    Ok(sections)
}

fn parse_item_refs(
    element: &StfElement,
    warnings: &mut Vec<TrackDbWarning>,
) -> Result<Vec<u32>, TrackDbError> {
    let count = parse_count(element, "TrItemRefs")?;
    let mut refs = Vec::new();
    for item_ref in element.blocks_named("tritemref") {
        if refs.len() >= count {
            warnings.push(TrackDbWarning::at(
                item_ref,
                "Extra TrItemRef beyond declared count.",
            ));
            continue;
        }
        refs.push(parse_u32(
            atom_at(item_ref, 0, "TrItemRef")?,
            item_ref,
            "TrItemRef",
        )?);
    }
    if refs.len() < count {
        warnings.push(TrackDbWarning::at(
            element,
            format!("{} TrItemRef record(s) missing.", count - refs.len()),
        ));
    }
    Ok(refs)
}

fn item_kind(name: &str) -> Option<TrackItemKind> {
    match name.to_ascii_lowercase().as_str() {
        "crossoveritem" => Some(TrackItemKind::Crossover),
        "signalitem" => Some(TrackItemKind::Signal),
        "speedpostitem" => Some(TrackItemKind::SpeedPost),
        "platformitem" => Some(TrackItemKind::Platform),
        "soundregionitem" => Some(TrackItemKind::SoundRegion),
        "emptyitem" => Some(TrackItemKind::Empty),
        "levelcritem" => Some(TrackItemKind::LevelCrossing),
        "sidingitem" => Some(TrackItemKind::Siding),
        "hazzarditem" => Some(TrackItemKind::Hazard),
        "pickupitem" => Some(TrackItemKind::Pickup),
        _ => None,
    }
}

fn parse_count(element: &StfElement, description: &str) -> Result<usize, TrackDbError> {
    parse_count_from_first(element, &collect_atoms(element), description)
}

fn parse_count_from_first(
    element: &StfElement,
    values: &[&str],
    description: &str,
) -> Result<usize, TrackDbError> {
    let raw = values
        .first()
        .ok_or_else(|| TrackDbError::at(element, format!("{description} is missing its count.")))?;
    let count = raw
        .parse::<usize>()
        .map_err(|_| TrackDbError::at(element, format!("Invalid {description} count '{raw}'.")))?;
    if count > MAX_TRACK_RECORDS {
        return Err(TrackDbError::at(
            element,
            format!("{description} count {count} exceeds the safety limit."),
        ));
    }
    Ok(count)
}

fn collect_atoms(element: &StfElement) -> Vec<&str> {
    element.atom_values().collect()
}

fn atom_at<'a>(
    element: &'a StfElement,
    index: usize,
    description: &str,
) -> Result<&'a str, TrackDbError> {
    collect_atoms(element)
        .get(index)
        .copied()
        .ok_or_else(|| TrackDbError::at(element, format!("Missing {description}.")))
}

fn require_len(
    element: &StfElement,
    values: &[&str],
    count: usize,
    description: &str,
) -> Result<(), TrackDbError> {
    if values.len() < count {
        return Err(TrackDbError::at(
            element,
            format!(
                "{description} requires {count} values, found {}.",
                values.len()
            ),
        ));
    }
    Ok(())
}

fn parse_u32(value: &str, element: &StfElement, description: &str) -> Result<u32, TrackDbError> {
    value
        .parse::<u32>()
        .map_err(|_| TrackDbError::at(element, format!("Invalid {description} '{value}'.")))
}

fn parse_i32(value: &str, element: &StfElement, description: &str) -> Result<i32, TrackDbError> {
    value
        .parse::<i32>()
        .map_err(|_| TrackDbError::at(element, format!("Invalid {description} '{value}'.")))
}

fn parse_f32(value: &str, element: &StfElement, description: &str) -> Result<f32, TrackDbError> {
    value
        .parse::<f32>()
        .map_err(|_| TrackDbError::at(element, format!("Invalid {description} '{value}'.")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrails_stf::{NoIncludes, StfReader};

    fn parse(input: &str) -> Result<TrackDatabase, TrackDbError> {
        let mut reader = StfReader::new("test.tdb", input, 1, NoIncludes);
        let document = reader.read_tree().map_err(|error| TrackDbError {
            source_name: error.source_name,
            line_number: error.line_number,
            message: error.message,
        })?;
        TrackDatabase::parse(&document)
    }

    #[test]
    fn parses_end_node_and_empty_item_table() {
        let db = parse(
            "TrackDB ( TrackNodes ( 1 TrackNode ( 1 TrEndNode ( ) UiD ( 10 20 30 0 100 200 1 2 3 0 0 0 ) TrPins ( 1 0 TrPin ( 1 0 ) ) ) ) TrItemTable ( 1 EmptyItem ( TrItemId ( 0 ) ) ) )",
        )
        .unwrap();
        assert_eq!(db.track_nodes.len(), 2);
        let node = db.node(1).unwrap();
        assert_eq!(node.index, 1);
        assert_eq!(node.kind, TrackNodeKind::End);
        assert_eq!(node.uid.as_ref().unwrap().world_id, 30);
        assert_eq!(node.pins[0].link, 1);
        assert_eq!(db.item(0).unwrap().kind, TrackItemKind::Empty);
    }

    #[test]
    fn parses_vector_sections_and_track_item_references() {
        let db = parse(
            "TrackDB ( TrackNodes ( 1 TrackNode ( 1 TrVectorNode ( TrVectorSections ( 1 5 6 10 20 30 0 1 00 100 200 1 2 3 0.1 0.2 0.3 ) TrItemRefs ( 2 TrItemRef ( 0 ) TrItemRef ( 1 ) ) ) TrPins ( 1 1 TrPin ( 1 0 ) TrPin ( 1 1 ) ) ) ) TrItemTable ( 0 ) )",
        )
        .unwrap();
        let TrackNodeKind::Vector(vector) = &db.node(1).unwrap().kind else {
            panic!("expected vector node");
        };
        assert_eq!(vector.sections.len(), 1);
        assert_eq!(vector.sections[0].section_index, 5);
        assert_eq!(vector.sections[0].shape_index, 6);
        assert_eq!(vector.item_refs, [0, 1]);
    }

    #[test]
    fn parses_track_item_position_and_station_name() {
        let db = parse(
            "TrackDB ( TrackNodes ( 0 ) TrItemTable ( 1 PlatformItem ( TrItemId ( 0 ) TrItemRData ( 1 2 3 4 5 ) TrItemPData ( 6 7 8 9 ) TrItemSData ( 10 \"platform data\" ) PlatformName ( \"Central\" ) Station ( \"City\" ) ) ) )",
        )
        .unwrap();
        let item = db.item(0).unwrap();
        assert_eq!(item.kind, TrackItemKind::Platform);
        assert_eq!(item.item_name.as_deref(), Some("Central"));
        assert_eq!(item.position.as_ref().unwrap().tile_z, 5);
        assert_eq!(item.p_data.as_ref().unwrap().pz, 7.0);
        assert_eq!(item.s_data.as_ref().unwrap().s_data2, "platform data");
        assert!(item.extra_blocks.iter().any(|block| {
            block
                .name()
                .is_some_and(|name| name.eq_ignore_ascii_case("station"))
        }));
    }

    #[test]
    fn finds_junction_by_world_uid() {
        let db = parse(
            "TrackDB ( TrackNodes ( 1 TrackNode ( 1 TrJunctionNode ( switch 42 ) UiD ( 2 3 4 0 5 6 7 8 9 0 0 0 ) TrPins ( 1 2 TrPin ( 1 0 ) TrPin ( 1 1 ) TrPin ( 1 2 ) ) ) ) TrItemTable ( 0 ) )",
        )
        .unwrap();
        assert_eq!(db.get_junction_node(2, 3, 4).unwrap().shape_index, 42);
    }

    #[test]
    fn rejects_track_node_index_mismatch() {
        let error =
            parse("TrackDB ( TrackNodes ( 1 TrackNode ( 2 TrEndNode ( ) ) ) TrItemTable ( 0 ) )")
                .unwrap_err();
        assert!(
            error
                .message
                .contains("does not match native table position")
        );
    }

    #[test]
    fn warns_on_invalid_track_links_and_count_mismatches() {
        let db = parse(
            "TrackDB ( TrackNodes ( 1 TrackNode ( 1 TrEndNode ( ) TrPins ( 1 0 TrPin ( 9 0 ) ) ) ) TrItemTable ( 0 ) )",
        )
        .unwrap();
        assert!(
            db.warnings
                .iter()
                .any(|warning| warning.message.contains("invalid TrackNode"))
        );
    }
}
