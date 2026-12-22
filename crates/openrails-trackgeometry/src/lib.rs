// SPDX-License-Identifier: GPL-3.0-or-later
//! Resolves MSTS track database references against global and route TSECTION data.
//! This builds route topology and physical section lengths; mesh generation and
//! rendering remain separate downstream systems.

#![forbid(unsafe_code)]

use openrails_trackdb::{
    TrackDatabase, TrackJunctionNode, TrackNode, TrackNodeKind, TrackVectorSection,
};
use openrails_tsection::{TrackSection, TrackSectionsFile};

#[derive(Clone, Debug, PartialEq)]
pub struct TrackGeometry {
    pub vector_sections: Vec<ResolvedTrackSection>,
    pub junctions: Vec<ResolvedJunction>,
    pub edges: Vec<TrackEdge>,
    pub warnings: Vec<GeometryWarning>,
}

impl TrackGeometry {
    pub fn build(database: &TrackDatabase, sections: &TrackSectionsFile) -> Self {
        let mut result = Self {
            vector_sections: Vec::new(),
            junctions: Vec::new(),
            edges: Vec::new(),
            warnings: Vec::new(),
        };

        for node in database.track_nodes.iter().flatten() {
            result.resolve_node_edges(node, database);
            match &node.kind {
                TrackNodeKind::Vector(vector) => {
                    for (ordinal, vector_section) in vector.sections.iter().enumerate() {
                        result.vector_sections.push(resolve_vector_section(
                            node.index,
                            ordinal,
                            vector_section,
                            sections,
                            &mut result.warnings,
                        ));
                    }
                }
                TrackNodeKind::Junction(junction) => {
                    result.junctions.push(resolve_junction(
                        node,
                        junction,
                        sections,
                        &mut result.warnings,
                    ));
                }
                TrackNodeKind::End => {}
                TrackNodeKind::Unknown => result.warnings.push(GeometryWarning {
                    node_index: Some(node.index),
                    message: "TrackNode has no recognized node kind.".to_owned(),
                }),
            }
        }
        result
    }

    fn resolve_node_edges(&mut self, node: &TrackNode, database: &TrackDatabase) {
        for (pin_index, pin) in node.pins.iter().enumerate() {
            let Ok(target_index) = usize::try_from(pin.link) else {
                self.warnings.push(GeometryWarning {
                    node_index: Some(node.index),
                    message: format!("Track pin {pin_index} has negative link {}.", pin.link),
                });
                continue;
            };
            if target_index == 0 || database.node(target_index).is_none() {
                self.warnings.push(GeometryWarning {
                    node_index: Some(node.index),
                    message: format!(
                        "Track pin {pin_index} links to missing TrackNode {}.",
                        pin.link
                    ),
                });
                continue;
            }
            self.edges.push(TrackEdge {
                from_node: node.index,
                to_node: pin.link as u32,
                pin_index,
                direction: pin.direction,
            });
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedTrackSection {
    pub node_index: u32,
    pub ordinal: usize,
    pub section_index: u32,
    pub shape_index: u32,
    pub world_file_name_x: i32,
    pub world_file_name_z: i32,
    pub world_file_uid: u32,
    pub tile_x: i32,
    pub tile_z: i32,
    pub position: [f32; 3],
    pub orientation: [f32; 3],
    /// Expanded sequence of static TSECTION section IDs.
    pub section_chain: Vec<u32>,
    pub length_m: f64,
    pub shape_paths: Vec<ResolvedShapePath>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedJunction {
    pub node_index: u32,
    pub shape_index: u32,
    pub main_route: u32,
    pub paths: Vec<ResolvedShapePath>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedShapePath {
    pub path_index: usize,
    pub section_ids: Vec<u32>,
    pub length_m: f64,
    pub offset: [f64; 3],
    pub angle: f64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrackEdge {
    pub from_node: u32,
    pub to_node: u32,
    pub pin_index: usize,
    pub direction: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GeometryWarning {
    pub node_index: Option<u32>,
    pub message: String,
}

fn resolve_vector_section(
    node_index: u32,
    ordinal: usize,
    vector_section: &TrackVectorSection,
    sections: &TrackSectionsFile,
    warnings: &mut Vec<GeometryWarning>,
) -> ResolvedTrackSection {
    let section_chain = expand_section_index(
        vector_section.section_index,
        sections,
        node_index,
        warnings,
    );
    let length_m = section_chain
        .iter()
        .filter_map(|index| sections.get_section(*index))
        .map(section_length)
        .sum();

    let shape_paths = if vector_section.shape_index == 0 {
        Vec::new()
    } else {
        resolve_shape_paths(
            vector_section.shape_index,
            sections,
            node_index,
            warnings,
        )
    };

    ResolvedTrackSection {
        node_index,
        ordinal,
        section_index: vector_section.section_index,
        shape_index: vector_section.shape_index,
        world_file_name_x: vector_section.world_file_name_x,
        world_file_name_z: vector_section.world_file_name_z,
        world_file_uid: vector_section.world_file_uid,
        tile_x: vector_section.tile_x,
        tile_z: vector_section.tile_z,
        position: [vector_section.x, vector_section.y, vector_section.z],
        orientation: [vector_section.ax, vector_section.ay, vector_section.az],
        section_chain,
        length_m,
        shape_paths,
    }
}

fn resolve_junction(
    node: &TrackNode,
    junction: &TrackJunctionNode,
    sections: &TrackSectionsFile,
    warnings: &mut Vec<GeometryWarning>,
) -> ResolvedJunction {
    let shape = sections.get_shape(junction.shape_index);
    let (main_route, paths) = match shape {
        Ok(shape) => (
            shape.main_route,
            resolve_shape_paths(junction.shape_index, sections, node.index, warnings),
        ),
        Err(error) => {
            warnings.push(GeometryWarning {
                node_index: Some(node.index),
                message: error.message,
            });
            (0, Vec::new())
        }
    };
    ResolvedJunction {
        node_index: node.index,
        shape_index: junction.shape_index,
        main_route,
        paths,
    }
}

fn resolve_shape_paths(
    shape_index: u32,
    sections: &TrackSectionsFile,
    node_index: u32,
    warnings: &mut Vec<GeometryWarning>,
) -> Vec<ResolvedShapePath> {
    let Ok(shape) = sections.get_shape(shape_index) else {
        warnings.push(GeometryWarning {
            node_index: Some(node_index),
            message: format!("TrackShape {shape_index} is missing."),
        });
        return Vec::new();
    };

    shape
        .section_indices
        .iter()
        .enumerate()
        .map(|(path_index, path)| {
            let mut section_ids = Vec::new();
            for section_index in &path.track_sections {
                section_ids.extend(expand_section_index(
                    *section_index,
                    sections,
                    node_index,
                    warnings,
                ));
            }
            let length_m = section_ids
                .iter()
                .filter_map(|index| sections.get_section(*index))
                .map(section_length)
                .sum();
            ResolvedShapePath {
                path_index,
                section_ids,
                length_m,
                offset: [path.x, path.y, path.z],
                angle: path.a,
            }
        })
        .collect()
}

fn expand_section_index(
    index: u32,
    sections: &TrackSectionsFile,
    node_index: u32,
    warnings: &mut Vec<GeometryWarning>,
) -> Vec<u32> {
    if sections.get_section(index).is_some() {
        return vec![index];
    }
    if let Some(path) = sections.get_dynamic_path(index) {
        let mut expanded = Vec::with_capacity(path.track_sections.len());
        for section_id in &path.track_sections {
            if sections.get_section(*section_id).is_some() {
                expanded.push(*section_id);
            } else {
                warnings.push(GeometryWarning {
                    node_index: Some(node_index),
                    message: format!(
                        "Dynamic section {index} references missing TrackSection {section_id}."
                    ),
                });
            }
        }
        return expanded;
    }
    warnings.push(GeometryWarning {
        node_index: Some(node_index),
        message: format!("TrackSection or dynamic section {index} is missing."),
    });
    Vec::new()
}

fn section_length(section: &TrackSection) -> f64 {
    if let Some(curve) = &section.curve {
        f64::from(curve.radius) * f64::from(curve.angle_degrees.to_radians().abs())
    } else {
        section
            .size
            .as_ref()
            .map_or(0.0, |size| f64::from(size.length))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrails_trackdb::{
        TrackNode, TrackNodeKind, TrackPin, TrackVectorNode, TrackVectorSection,
    };
    use openrails_tsection::{
        SectionCurve, SectionIdx, SectionSize, TrackPath, TrackSection, TrackShape,
    };
    use std::collections::BTreeMap;

    fn vector_section(section_index: u32, shape_index: u32) -> TrackVectorSection {
        TrackVectorSection {
            section_index,
            shape_index,
            world_file_name_x: 10,
            world_file_name_z: 20,
            world_file_uid: 30,
            flag1: 0,
            flag2: 0,
            flags_text: "00".to_owned(),
            tile_x: 100,
            tile_z: 200,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            ax: 0.1,
            ay: 0.2,
            az: 0.3,
        }
    }

    fn database_with_vector(section_index: u32, pins: Vec<TrackPin>) -> TrackDatabase {
        TrackDatabase {
            track_nodes: vec![
                None,
                Some(TrackNode {
                    index: 1,
                    uid: None,
                    kind: TrackNodeKind::Vector(TrackVectorNode {
                        sections: vec![vector_section(section_index, 0)],
                        item_refs: Vec::new(),
                    }),
                    input_pins: 1,
                    output_pins: 1,
                    pins,
                }),
                Some(TrackNode {
                    index: 2,
                    uid: None,
                    kind: TrackNodeKind::End,
                    input_pins: 1,
                    output_pins: 0,
                    pins: vec![TrackPin {
                        link: 1,
                        direction: 0,
                    }],
                }),
            ],
            track_items: Vec::new(),
            warnings: Vec::new(),
        }
    }

    fn section_file() -> TrackSectionsFile {
        TrackSectionsFile {
            track_sections: BTreeMap::from([
                (
                    10,
                    TrackSection {
                        section_index: 10,
                        size: Some(SectionSize {
                            width: 2.0,
                            length: 5.0,
                        }),
                        curve: None,
                    },
                ),
                (
                    11,
                    TrackSection {
                        section_index: 11,
                        size: Some(SectionSize {
                            width: 2.0,
                            length: 10.0,
                        }),
                        curve: None,
                    },
                ),
                (
                    12,
                    TrackSection {
                        section_index: 12,
                        size: Some(SectionSize::default()),
                        curve: Some(SectionCurve {
                            radius: 50.0,
                            angle_degrees: 90.0,
                        }),
                    },
                ),
            ]),
            dynamic_paths: BTreeMap::from([(
                300,
                TrackPath {
                    dynamic_section_index: 300,
                    no_sections: 2,
                    track_sections: vec![10, 11],
                },
            )]),
            ..TrackSectionsFile::default()
        }
    }

    #[test]
    fn resolves_static_vector_section_and_track_edges() {
        let database = database_with_vector(
            10,
            vec![TrackPin {
                link: 2,
                direction: 1,
            }],
        );
        let geometry = TrackGeometry::build(&database, &section_file());
        assert_eq!(geometry.vector_sections.len(), 1);
        assert_eq!(geometry.vector_sections[0].section_chain, [10]);
        assert_eq!(geometry.vector_sections[0].length_m, 5.0);
        assert_eq!(geometry.edges.len(), 2);
        assert_eq!(geometry.edges[0].to_node, 2);
    }

    #[test]
    fn expands_dynamic_sections_and_sums_lengths() {
        let database = database_with_vector(
            300,
            vec![TrackPin {
                link: 2,
                direction: 1,
            }],
        );
        let geometry = TrackGeometry::build(&database, &section_file());
        assert_eq!(geometry.vector_sections[0].section_chain, [10, 11]);
        assert_eq!(geometry.vector_sections[0].length_m, 15.0);
    }

    #[test]
    fn computes_curved_section_arc_length() {
        let mut database = database_with_vector(
            12,
            vec![TrackPin {
                link: 2,
                direction: 1,
            }],
        );
        let mut sections = section_file();
        sections.dynamic_paths.clear();
        let geometry = TrackGeometry::build(&database, &sections);
        let expected = 50.0 * std::f64::consts::FRAC_PI_2;
        assert!((geometry.vector_sections[0].length_m - expected).abs() < 0.001);
        database.track_nodes.clear();
    }

    #[test]
    fn resolves_junction_shape_paths() {
        let mut database = database_with_vector(
            10,
            vec![TrackPin {
                link: 2,
                direction: 1,
            }],
        );
        database.track_nodes[1].as_mut().unwrap().kind =
            TrackNodeKind::Junction(TrackJunctionNode { shape_index: 7 });
        let mut sections = section_file();
        sections.track_shapes.insert(
            7,
            TrackShape {
                shape_index: 7,
                file_name: Some("switch.s".to_owned()),
                num_paths: 2,
                main_route: 1,
                clearance_distance: 3.0,
                section_indices: vec![
                    SectionIdx {
                        no_sections: 1,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        a: 0.0,
                        track_sections: vec![10],
                    },
                    SectionIdx {
                        no_sections: 2,
                        x: 1.0,
                        y: 0.0,
                        z: 2.0,
                        a: 0.5,
                        track_sections: vec![10, 11],
                    },
                ],
                tunnel_shape: false,
                road_shape: false,
                rack_shape: false,
            },
        );
        let geometry = TrackGeometry::build(&database, &sections);
        assert_eq!(geometry.junctions.len(), 1);
        assert_eq!(geometry.junctions[0].main_route, 1);
        assert_eq!(geometry.junctions[0].paths[1].section_ids, [10, 11]);
        assert_eq!(geometry.junctions[0].paths[1].length_m, 15.0);
    }

    #[test]
    fn reports_missing_track_sections_instead_of_fabricating_geometry() {
        let database = database_with_vector(
            999,
            vec![TrackPin {
                link: 2,
                direction: 1,
            }],
        );
        let geometry = TrackGeometry::build(&database, &section_file());
        assert!(geometry.vector_sections[0].section_chain.is_empty());
        assert!(geometry.warnings.iter().any(|warning| warning.message.contains("999")));
    }
}
