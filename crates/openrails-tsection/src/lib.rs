// SPDX-License-Identifier: GPL-3.0-or-later
//! Global and route-specific TSECTION.DAT parser ported from Open Rails.
//! Source reference: Open Rails Source/Orts.Formats.Msts/TrackSectionsFile.cs.

#![forbid(unsafe_code)]

use openrails_stf::{StfDocument, StfElement, StfUnits, convert_stf_unit};
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

const MAX_TSECTION_RECORDS: usize = 2_000_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TSectionError {
    pub source_name: String,
    pub line_number: usize,
    pub message: String,
}

impl TSectionError {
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

impl fmt::Display for TSectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.source_name, self.line_number, self.message
        )
    }
}

impl Error for TSectionError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TSectionWarning {
    pub source_name: String,
    pub line_number: usize,
    pub message: String,
}

impl TSectionWarning {
    fn at(element: &StfElement, message: impl Into<String>) -> Self {
        let token = element.source();
        Self {
            source_name: token.source_name.clone(),
            line_number: token.line_number,
            message: message.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct TrackSectionsFile {
    pub track_sections: BTreeMap<u32, TrackSection>,
    pub track_shapes: BTreeMap<u32, TrackShape>,
    pub dynamic_paths: BTreeMap<u32, TrackPath>,
    pub max_section_index: u32,
    pub max_shape_index: u32,
    pub dynamic_section_count: u32,
    pub warnings: Vec<TSectionWarning>,
}

impl TrackSectionsFile {
    /// Load the global TSECTION.DAT. Both TrackSections and TrackShapes are
    /// required by the native Open Rails loader.
    pub fn parse_global(document: &StfDocument) -> Result<Self, TSectionError> {
        let sections = document
            .block_named("tracksections")
            .ok_or_else(|| TSectionError::document("Missing global TrackSections block."))?;
        let shapes = document
            .block_named("trackshapes")
            .ok_or_else(|| TSectionError::document("Missing global TrackShapes block."))?;
        let mut result = Self::default();
        result.merge_standard_track_sections(sections)?;
        result.merge_track_shapes(shapes)?;
        Ok(result)
    }

    /// Merge the route's TSECTION.DAT. Route TrackSections replace global
    /// definitions with the same index; dynamic paths are keyed by their
    /// DynamicSectionIndex and duplicate path keys retain the first record.
    pub fn merge_route(&mut self, document: &StfDocument) -> Result<(), TSectionError> {
        if let Some(sections) = document.block_named("tracksections") {
            self.merge_route_track_sections(sections)?;
        }
        if let Some(section_idx) = document.block_named("sectionidx") {
            self.merge_dynamic_paths(section_idx)?;
        }
        Ok(())
    }

    pub fn get_section(&self, index: u32) -> Option<&TrackSection> {
        self.track_sections.get(&index)
    }

    pub fn get_shape(&self, index: u32) -> Result<&TrackShape, TSectionError> {
        self.track_shapes
            .get(&index)
            .ok_or_else(|| TSectionError::document(format!("TrackShape {index} was not found.")))
    }

    pub fn get_dynamic_path(&self, index: u32) -> Option<&TrackPath> {
        self.dynamic_paths.get(&index)
    }

    fn merge_standard_track_sections(&mut self, element: &StfElement) -> Result<(), TSectionError> {
        self.max_section_index = parse_u32(
            atom_at(element, 0, "MaxSectionIndex")?,
            element,
            "MaxSectionIndex",
        )?;
        for section_element in element.blocks_named("tracksection") {
            let section = TrackSection::parse_standard(section_element)?;
            self.insert_section(section_element, section);
        }
        Ok(())
    }

    fn merge_route_track_sections(&mut self, element: &StfElement) -> Result<(), TSectionError> {
        let max_index = parse_u32(
            atom_at(element, 0, "route MaxSectionIndex")?,
            element,
            "route MaxSectionIndex",
        )?;
        self.max_section_index = self.max_section_index.max(max_index);
        for section_element in element.blocks_named("tracksection") {
            let section = TrackSection::parse_route(section_element)?;
            self.insert_section(section_element, section);
        }
        Ok(())
    }

    fn insert_section(&mut self, source: &StfElement, section: TrackSection) {
        if self.track_sections.contains_key(&section.section_index) {
            self.warnings.push(TSectionWarning::at(
                source,
                format!("Replaced existing TrackSection {}.", section.section_index),
            ));
        }
        self.track_sections.insert(section.section_index, section);
    }

    fn merge_track_shapes(&mut self, element: &StfElement) -> Result<(), TSectionError> {
        self.max_shape_index = parse_u32(
            atom_at(element, 0, "MaxShapeIndex")?,
            element,
            "MaxShapeIndex",
        )?;
        for shape_element in element.blocks_named("trackshape") {
            let shape = TrackShape::parse(shape_element, &mut self.warnings)?;
            if self.track_shapes.contains_key(&shape.shape_index) {
                self.warnings.push(TSectionWarning::at(
                    shape_element,
                    format!("Replaced duplicate TrackShape {}.", shape.shape_index),
                ));
            }
            self.track_shapes.insert(shape.shape_index, shape);
        }
        Ok(())
    }

    fn merge_dynamic_paths(&mut self, element: &StfElement) -> Result<(), TSectionError> {
        self.dynamic_section_count = parse_u32(
            atom_at(element, 0, "TSectionIdx NoSections")?,
            element,
            "TSectionIdx NoSections",
        )?;
        for path_element in element.blocks_named("trackpath") {
            let path = TrackPath::parse(path_element, &mut self.warnings)?;
            if self.dynamic_paths.contains_key(&path.dynamic_section_index) {
                self.warnings.push(TSectionWarning::at(
                    path_element,
                    format!(
                        "Duplicate dynamic TrackPath {}; retained the first definition.",
                        path.dynamic_section_index
                    ),
                ));
                continue;
            }
            self.dynamic_paths.insert(path.dynamic_section_index, path);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SectionSize {
    pub width: f32,
    pub length: f32,
}

impl Default for SectionSize {
    fn default() -> Self {
        Self {
            width: 1.5,
            length: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SectionCurve {
    pub radius: f32,
    /// Global section curves use degrees; route dynamic sections are converted
    /// from radians to degrees to match the native internal representation.
    pub angle_degrees: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackSection {
    pub section_index: u32,
    pub size: Option<SectionSize>,
    pub curve: Option<SectionCurve>,
}

impl TrackSection {
    fn parse_standard(element: &StfElement) -> Result<Self, TSectionError> {
        let section_index = parse_u32(
            atom_at(element, 0, "TrackSection index")?,
            element,
            "TrackSection index",
        )?;
        let size = element
            .block_named("sectionsize")
            .map(parse_section_size)
            .transpose()?;
        let curve = element
            .block_named("sectioncurve")
            .map(parse_section_curve)
            .transpose()?;
        Ok(Self {
            section_index,
            size,
            curve,
        })
    }

    fn parse_route(element: &StfElement) -> Result<Self, TSectionError> {
        let values = atoms(element);
        if values.len() < 3 {
            return Err(TSectionError::at(
                element,
                "Route TrackSection requires SectionIndex, curve/length value and radius value.",
            ));
        }
        let section_index = parse_u32(values[0], element, "route TrackSection index")?;
        let a = parse_distance(values[1], element, "route TrackSection length/angle")?;
        let b = parse_f32(values[2], element, "route TrackSection radius")?;
        if b == 0.0 {
            Ok(Self {
                section_index,
                size: Some(SectionSize {
                    length: a,
                    ..SectionSize::default()
                }),
                curve: None,
            })
        } else {
            Ok(Self {
                section_index,
                size: Some(SectionSize::default()),
                curve: Some(SectionCurve {
                    radius: b,
                    angle_degrees: a.to_degrees(),
                }),
            })
        }
    }
}

fn parse_section_size(element: &StfElement) -> Result<SectionSize, TSectionError> {
    let values = atoms(element);
    require_len(element, &values, 2, "SectionSize")?;
    Ok(SectionSize {
        width: parse_distance(values[0], element, "SectionSize width")?,
        length: parse_distance(values[1], element, "SectionSize length")?,
    })
}

fn parse_section_curve(element: &StfElement) -> Result<SectionCurve, TSectionError> {
    let values = atoms(element);
    require_len(element, &values, 2, "SectionCurve")?;
    Ok(SectionCurve {
        radius: parse_distance(values[0], element, "SectionCurve radius")?,
        angle_degrees: parse_f32(values[1], element, "SectionCurve angle")?,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackShape {
    pub shape_index: u32,
    pub file_name: Option<String>,
    pub num_paths: u32,
    pub main_route: u32,
    pub clearance_distance: f32,
    pub section_indices: Vec<SectionIdx>,
    pub tunnel_shape: bool,
    pub road_shape: bool,
    pub rack_shape: bool,
}

impl TrackShape {
    fn parse(
        element: &StfElement,
        warnings: &mut Vec<TSectionWarning>,
    ) -> Result<Self, TSectionError> {
        let shape_index = parse_u32(
            atom_at(element, 0, "TrackShape index")?,
            element,
            "TrackShape index",
        )?;
        let file_name = element
            .block_named("filename")
            .and_then(|block| block.atom_values().next())
            .map(str::to_owned);
        let num_paths = element
            .block_named("numpaths")
            .map(|block| parse_u32(atom_at(block, 0, "NumPaths")?, block, "NumPaths"))
            .transpose()?
            .unwrap_or(0);
        let main_route = element
            .block_named("mainroute")
            .map(|block| parse_u32(atom_at(block, 0, "MainRoute")?, block, "MainRoute"))
            .transpose()?
            .unwrap_or(0);
        let clearance_distance = element
            .block_named("clearancedist")
            .map(|block| {
                parse_distance(atom_at(block, 0, "ClearanceDist")?, block, "ClearanceDist")
            })
            .transpose()?
            .unwrap_or(0.0);

        let mut section_indices = Vec::new();
        for section_idx in element.blocks_named("sectionidx") {
            section_indices.push(SectionIdx::parse(section_idx, warnings)?);
        }
        if section_indices.len() != num_paths as usize {
            warnings.push(TSectionWarning::at(
                element,
                format!(
                    "TrackShape {shape_index} declares {num_paths} path(s), found {} SectionIdx block(s).",
                    section_indices.len()
                ),
            ));
        }
        if num_paths > 0 && main_route >= num_paths {
            warnings.push(TSectionWarning::at(
                element,
                format!("TrackShape {shape_index} MainRoute {main_route} is outside NumPaths {num_paths}."),
            ));
        }

        Ok(Self {
            shape_index,
            file_name,
            num_paths,
            main_route,
            clearance_distance,
            section_indices,
            tunnel_shape: parse_bool_block(element.block_named("tunnelshape"), false, element)?,
            road_shape: parse_bool_block(element.block_named("roadshape"), false, element)?,
            rack_shape: parse_bool_block(element.block_named("ortsRackShape"), false, element)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SectionIdx {
    pub no_sections: u32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub a: f64,
    pub track_sections: Vec<u32>,
}

impl SectionIdx {
    fn parse(
        element: &StfElement,
        warnings: &mut Vec<TSectionWarning>,
    ) -> Result<Self, TSectionError> {
        let values = atoms(element);
        require_len(element, &values, 5, "SectionIdx")?;
        let no_sections = parse_u32(values[0], element, "SectionIdx NoSections")?;
        if no_sections as usize > MAX_TSECTION_RECORDS {
            return Err(TSectionError::at(
                element,
                "SectionIdx count exceeds the safety limit.",
            ));
        }
        let mut track_sections = Vec::new();
        for value in values.iter().skip(5).take(no_sections as usize) {
            track_sections.push(parse_u32(value, element, "SectionIdx track section")?);
        }
        if track_sections.len() != no_sections as usize {
            warnings.push(TSectionWarning::at(
                element,
                format!(
                    "SectionIdx declares {no_sections} track section(s), found {}.",
                    track_sections.len()
                ),
            ));
        }
        Ok(Self {
            no_sections,
            x: parse_f64(values[1], element, "SectionIdx X")?,
            y: parse_f64(values[2], element, "SectionIdx Y")?,
            z: parse_f64(values[3], element, "SectionIdx Z")?,
            a: parse_f64(values[4], element, "SectionIdx A")?,
            track_sections,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackPath {
    pub dynamic_section_index: u32,
    pub no_sections: u32,
    pub track_sections: Vec<u32>,
}

impl TrackPath {
    fn parse(
        element: &StfElement,
        warnings: &mut Vec<TSectionWarning>,
    ) -> Result<Self, TSectionError> {
        let values = atoms(element);
        require_len(element, &values, 2, "TrackPath")?;
        let dynamic_section_index = parse_u32(values[0], element, "TrackPath DynamicSectionIndex")?;
        let no_sections = parse_u32(values[1], element, "TrackPath NoSections")?;
        if no_sections as usize > MAX_TSECTION_RECORDS {
            return Err(TSectionError::at(
                element,
                "TrackPath count exceeds the safety limit.",
            ));
        }
        let mut track_sections = Vec::new();
        for value in values.iter().skip(2).take(no_sections as usize) {
            track_sections.push(parse_u32(value, element, "TrackPath track section")?);
        }
        if track_sections.len() != no_sections as usize {
            warnings.push(TSectionWarning::at(
                element,
                format!(
                    "TrackPath {dynamic_section_index} declares {no_sections} section(s), found {}.",
                    track_sections.len()
                ),
            ));
        }
        Ok(Self {
            dynamic_section_index,
            no_sections,
            track_sections,
        })
    }
}

fn parse_bool_block(
    block: Option<&StfElement>,
    default: bool,
    parent: &StfElement,
) -> Result<bool, TSectionError> {
    let Some(block) = block else {
        return Ok(default);
    };
    let Some(value) = block.atom_values().next() else {
        return Ok(true);
    };
    match value.to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => value
            .parse::<i32>()
            .map(|number| number != 0)
            .map_err(|_| TSectionError::at(parent, format!("Invalid boolean value '{value}'."))),
    }
}

fn atoms(element: &StfElement) -> Vec<&str> {
    element.atom_values().collect()
}

fn atom_at<'a>(
    element: &'a StfElement,
    index: usize,
    description: &str,
) -> Result<&'a str, TSectionError> {
    atoms(element)
        .get(index)
        .copied()
        .ok_or_else(|| TSectionError::at(element, format!("Missing {description}.")))
}

fn require_len(
    element: &StfElement,
    values: &[&str],
    count: usize,
    description: &str,
) -> Result<(), TSectionError> {
    if values.len() < count {
        return Err(TSectionError::at(
            element,
            format!(
                "{description} requires {count} values, found {}.",
                values.len()
            ),
        ));
    }
    Ok(())
}

fn parse_u32(value: &str, element: &StfElement, description: &str) -> Result<u32, TSectionError> {
    value
        .parse::<u32>()
        .map_err(|_| TSectionError::at(element, format!("Invalid {description} '{value}'.")))
}

fn parse_f32(value: &str, element: &StfElement, description: &str) -> Result<f32, TSectionError> {
    value
        .parse::<f32>()
        .map_err(|_| TSectionError::at(element, format!("Invalid {description} '{value}'.")))
}

fn parse_f64(value: &str, element: &StfElement, description: &str) -> Result<f64, TSectionError> {
    value
        .parse::<f64>()
        .map_err(|_| TSectionError::at(element, format!("Invalid {description} '{value}'.")))
}

fn parse_distance(
    value: &str,
    element: &StfElement,
    description: &str,
) -> Result<f32, TSectionError> {
    convert_stf_unit(value, StfUnits::DistanceM)
        .map(|number| number as f32)
        .ok_or_else(|| TSectionError::at(element, format!("Invalid {description} '{value}'.")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrails_stf::{NoIncludes, StfReader};

    fn document(input: &str) -> StfDocument {
        let mut reader = StfReader::new("tsection.dat", input, 1, NoIncludes);
        reader.read_tree().unwrap()
    }

    #[test]
    fn parses_global_sections_and_shapes() {
        let doc = document(
            "TrackSections ( 100 TrackSection ( 1 SectionSize ( 2.5m 10m ) SectionCurve ( 100m 90 ) ) ) TrackShapes ( 200 TrackShape ( 5 FileName ( track.s ) NumPaths ( 1 ) MainRoute ( 0 ) ClearanceDist ( 3m ) SectionIdx ( 2 1 2 3 0.5 1 2 ) TunnelShape ( 1 ) RoadShape ( 0 ) ORTSRackShape ( 1 ) ) )",
        );
        let file = TrackSectionsFile::parse_global(&doc).unwrap();
        let section = file.get_section(1).unwrap();
        assert_eq!(section.size.as_ref().unwrap().width, 2.5);
        assert_eq!(section.curve.as_ref().unwrap().angle_degrees, 90.0);
        let shape = file.get_shape(5).unwrap();
        assert_eq!(shape.file_name.as_deref(), Some("track.s"));
        assert_eq!(shape.clearance_distance, 3.0);
        assert!(shape.tunnel_shape);
        assert!(!shape.road_shape);
        assert!(shape.rack_shape);
        assert_eq!(shape.section_indices[0].track_sections, [1, 2]);
    }

    #[test]
    fn merges_route_straight_and_curved_sections() {
        let global = document(
            "TrackSections ( 100 TrackSection ( 1 SectionSize ( 2 10 ) ) ) TrackShapes ( 200 )",
        );
        let mut file = TrackSectionsFile::parse_global(&global).unwrap();
        let route = document(
            "TrackSections ( 300 TrackSection ( SectionCurve ( 0 0 ) 10 5 0 ) TrackSection ( SectionCurve ( 0 0 ) 11 1.57079632679 50 ) )",
        );
        file.merge_route(&route).unwrap();

        assert_eq!(
            file.get_section(10).unwrap().size.as_ref().unwrap().length,
            5.0
        );
        let curve = file.get_section(11).unwrap().curve.as_ref().unwrap();
        assert!((curve.angle_degrees - 90.0).abs() < 0.001);
        assert_eq!(curve.radius, 50.0);
    }

    #[test]
    fn parses_route_dynamic_paths() {
        let global = document("TrackSections ( 1 ) TrackShapes ( 1 )");
        let mut file = TrackSectionsFile::parse_global(&global).unwrap();
        let route = document("SectionIdx ( 1 TrackPath ( 300 2 10 11 ) )");
        file.merge_route(&route).unwrap();
        assert_eq!(file.dynamic_section_count, 1);
        assert_eq!(file.get_dynamic_path(300).unwrap().track_sections, [10, 11]);
    }

    #[test]
    fn route_sections_replace_global_definitions_and_warn() {
        let global = document(
            "TrackSections ( 10 TrackSection ( 1 SectionSize ( 2 10 ) ) ) TrackShapes ( 1 )",
        );
        let mut file = TrackSectionsFile::parse_global(&global).unwrap();
        let route = document("TrackSections ( 20 TrackSection ( SectionCurve ( 0 0 ) 1 25 0 ) )");
        file.merge_route(&route).unwrap();
        assert_eq!(
            file.get_section(1).unwrap().size.as_ref().unwrap().length,
            25.0
        );
        assert!(!file.warnings.is_empty());
    }

    #[test]
    fn rejects_invalid_shape_references() {
        let global = document("TrackSections ( 1 ) TrackShapes ( 1 )");
        let file = TrackSectionsFile::parse_global(&global).unwrap();
        assert!(
            file.get_shape(999)
                .unwrap_err()
                .message
                .contains("was not found")
        );
    }
}
