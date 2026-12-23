// SPDX-License-Identifier: GPL-3.0-or-later
//! MSTS/Open Rails train consist (.con) parser.
//! Mirrors the native Train_Config / TrainCfg / Wagon token structure while
//! retaining consist order, identifiers, flip flags and load configuration.

#![forbid(unsafe_code)]

use openrails_stf::{StfDocument, StfElement, StfUnits, convert_stf_unit};
use std::error::Error;
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConsistError {
    pub source_name: String,
    pub message: String,
}
impl fmt::Display for ConsistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.source_name, self.message)
    }
}
impl Error for ConsistError {}

#[derive(Clone, Debug, PartialEq)]
pub struct TrainConsist {
    pub source_name: String,
    pub name: String,
    pub serial: i32,
    pub max_velocity_mps: Option<[f64; 2]>,
    pub next_wagon_uid: i32,
    pub durability: f64,
    pub tcs_parameters_file_name: Option<String>,
    pub vehicles: Vec<ConsistVehicle>,
    pub warnings: Vec<ConsistWarning>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConsistVehicle {
    pub uid: Option<i32>,
    pub name: Option<String>,
    pub folder: Option<String>,
    pub kind: ConsistVehicleKind,
    pub flip: bool,
    pub load_data: Vec<ConsistLoadData>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConsistVehicleKind {
    Wagon,
    Engine,
    EndOfTrain,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConsistLoadData {
    pub name: Option<String>,
    pub folder: Option<String>,
    pub position: Option<String>,
    pub state: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConsistWarning {
    pub message: String,
}

impl TrainConsist {
    pub fn parse(
        document: &StfDocument,
        source_name: impl Into<String>,
    ) -> Result<Self, ConsistError> {
        let source_name = source_name.into();
        let fail = |message: &str| ConsistError {
            source_name: source_name.clone(),
            message: message.to_owned(),
        };
        let train = document
            .block_named("Train")
            .ok_or_else(|| fail("STF document has no Train root block"))?;
        let config = train
            .block_named("TrainCfg")
            .ok_or_else(|| fail("Train block has no TrainCfg block"))?;

        let mut name = config
            .atom_values()
            .next()
            .map(str::to_owned)
            .unwrap_or_else(|| "Loose consist.".to_owned());
        if let Some(explicit_name) = text_value(config, "Name") {
            name = explicit_name;
        }

        let mut vehicles = Vec::new();
        for (token, kind) in [
            ("Wagon", ConsistVehicleKind::Wagon),
            ("Engine", ConsistVehicleKind::Engine),
            ("ORTSEOT", ConsistVehicleKind::EndOfTrain),
        ] {
            for block in config.blocks_named(token) {
                vehicles.push(parse_vehicle(block, kind));
            }
        }

        // Native TrainCfg preserves the sequence in which Wagon/Engine tokens
        // occur. Rebuild that order from the document's ordered child iterator.
        vehicles = config
            .children()
            .filter_map(|child| {
                let (token, kind) = match child.name().map(str::to_ascii_lowercase).as_deref() {
                    Some("wagon") => ("Wagon", ConsistVehicleKind::Wagon),
                    Some("engine") => ("Engine", ConsistVehicleKind::Engine),
                    Some("ortseot") => ("ORTSEOT", ConsistVehicleKind::EndOfTrain),
                    _ => return None,
                };
                let _ = token;
                Some(parse_vehicle(child, kind))
            })
            .collect();

        let mut warnings = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for vehicle in &vehicles {
            if let Some(uid) = vehicle.uid {
                if !seen.insert(uid) {
                    warnings.push(ConsistWarning {
                        message: format!("Duplicate vehicle UiD {uid}."),
                    });
                }
            } else {
                warnings.push(ConsistWarning {
                    message: "A consist vehicle has no UiD.".to_owned(),
                });
            }
            if vehicle.name.is_none() || vehicle.folder.is_none() {
                warnings.push(ConsistWarning {
                    message: "A consist vehicle has no complete EngineData/WagonData/EOTData reference.".to_owned(),
                });
            }
        }

        Ok(Self {
            source_name,
            name,
            serial: integer_value(config, "Serial").unwrap_or(1),
            max_velocity_mps: vector2_value(config, "MaxVelocity", StfUnits::SpeedMps),
            next_wagon_uid: integer_value(config, "NextWagonUID").unwrap_or(0),
            durability: scalar_value(config, "Durability", StfUnits::None).unwrap_or(1.0),
            tcs_parameters_file_name: text_value(
                config,
                "ORTSTrainControlSystemParameters",
            ),
            vehicles,
            warnings,
        })
    }
}

fn parse_vehicle(block: &StfElement, kind: ConsistVehicleKind) -> ConsistVehicle {
    let data = match kind {
        ConsistVehicleKind::Wagon => block.block_named("WagonData"),
        ConsistVehicleKind::Engine => block.block_named("EngineData"),
        ConsistVehicleKind::EndOfTrain => block.block_named("EOTData"),
    };
    let values = data
        .map(|element| element.atom_values().map(str::to_owned).collect::<Vec<_>>())
        .unwrap_or_default();
    ConsistVehicle {
        uid: integer_value(block, "UiD"),
        name: values.first().cloned(),
        folder: values.get(1).cloned(),
        kind,
        flip: block.block_named("Flip").is_some(),
        load_data: block
            .blocks_named("LoadData")
            .map(|load| {
                let values = load.atom_values().map(str::to_owned).collect::<Vec<_>>();
                ConsistLoadData {
                    name: values.first().cloned(),
                    folder: values.get(1).cloned(),
                    position: values.get(2).cloned(),
                    state: values.get(3).cloned(),
                }
            })
            .collect(),
    }
}

fn text_value(element: &StfElement, name: &str) -> Option<String> {
    element
        .block_named(name)
        .and_then(|block| block.atom_values().next())
        .or_else(|| element.scalar_after(name))
        .map(str::to_owned)
}

fn integer_value(element: &StfElement, name: &str) -> Option<i32> {
    let value = element
        .block_named(name)
        .and_then(|block| block.atom_values().next())
        .or_else(|| element.scalar_after(name))?;
    value.parse().ok()
}

fn scalar_value(element: &StfElement, name: &str, units: StfUnits) -> Option<f64> {
    let value = element
        .block_named(name)
        .and_then(|block| block.atom_values().next())
        .or_else(|| element.scalar_after(name))?;
    convert_stf_unit(value, units)
}

fn vector2_value(
    element: &StfElement,
    name: &str,
    units: StfUnits,
) -> Option<[f64; 2]> {
    let block = element.block_named(name)?;
    let mut values = block
        .atom_values()
        .map(|value| convert_stf_unit(value, units));
    Some([values.next()??, values.next()??])
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrails_stf::{NoIncludes, StfReader};

    fn parse(text: &str) -> StfDocument {
        StfReader::new("test.con", text, 1, NoIncludes)
            .read_tree()
            .unwrap()
    }

    #[test]
    fn parses_native_traincfg_and_preserves_vehicle_order() {
        let document = parse(
            r#"
            Train (
                TrainCfg (
                    "Freight service"
                    Serial ( 7 )
                    MaxVelocity ( 40mph 0.001mph )
                    NextWagonUID ( 3 )
                    Durability ( 0.85 )
                    Engine (
                        UiD ( 1 )
                        EngineData ( "GP38" "GP38" )
                        Flip ( )
                    )
                    Wagon (
                        UiD ( 2 )
                        WagonData ( "Boxcar" "BOXCAR" )
                        LoadData ( "Coal" "BOXCAR" "Center" "Loaded" )
                    )
                    ORTSEOT (
                        UiD ( 3 )
                        EOTData ( "EOT" "EOT" )
                    )
                )
            )
            "#,
        );
        let consist = TrainConsist::parse(&document, "freight.con").unwrap();
        assert_eq!(consist.name, "Freight service");
        assert_eq!(consist.serial, 7);
        assert_eq!(consist.next_wagon_uid, 3);
        assert_eq!(consist.durability, 0.85);
        assert_eq!(consist.vehicles.len(), 3);
        assert_eq!(consist.vehicles[0].kind, ConsistVehicleKind::Engine);
        assert_eq!(consist.vehicles[1].kind, ConsistVehicleKind::Wagon);
        assert_eq!(consist.vehicles[2].kind, ConsistVehicleKind::EndOfTrain);
        assert_eq!(consist.vehicles[0].name.as_deref(), Some("GP38"));
        assert_eq!(consist.vehicles[0].folder.as_deref(), Some("GP38"));
        assert!(consist.vehicles[0].flip);
        assert_eq!(consist.vehicles[1].load_data.len(), 1);
        assert_eq!(
            consist.vehicles[1].load_data[0].state.as_deref(),
            Some("Loaded")
        );
    }

    #[test]
    fn reports_duplicate_vehicle_uids() {
        let document = parse(
            r#"
            Train ( TrainCfg (
                "Duplicate test"
                Wagon ( UiD ( 5 ) WagonData ( "A" "A" ) )
                Wagon ( UiD ( 5 ) WagonData ( "B" "B" ) )
            ) )
            "#,
        );
        let consist = TrainConsist::parse(&document, "duplicate.con").unwrap();
        assert!(consist.warnings.iter().any(|warning| warning.message.contains("Duplicate")));
    }

    #[test]
    fn applies_native_traincfg_defaults() {
        let document = parse(r#"Train ( TrainCfg ( "Loose consist." ) )"#);
        let consist = TrainConsist::parse(&document, "loose.con").unwrap();
        assert_eq!(consist.serial, 1);
        assert_eq!(consist.next_wagon_uid, 0);
        assert_eq!(consist.durability, 1.0);
        assert!(consist.vehicles.is_empty());
    }

    #[test]
    fn rejects_missing_traincfg() {
        let document = parse("Train ( Other ( 1 ) )");
        assert!(TrainConsist::parse(&document, "invalid.con").is_err());
    }
}
