// SPDX-License-Identifier: GPL-3.0-or-later
//! Common MSTS .eng/.wag rolling-stock configuration fields.
//! The parser retains native units as converted SI values and preserves
//! unknown/incomplete data as diagnostics rather than fabricating defaults.

#![forbid(unsafe_code)]

use openrails_stf::{StfDocument, StfElement, StfUnits, convert_stf_unit};
use std::error::Error;
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RollingStockError {
    pub source_name: String,
    pub message: String,
}
impl fmt::Display for RollingStockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.source_name, self.message)
    }
}
impl Error for RollingStockError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RollingStockKind {
    Wagon,
    Locomotive,
}
#[derive(Clone, Debug, PartialEq)]
pub struct RollingStockDefinition {
    pub source_name: String,
    pub kind: RollingStockKind,
    pub name: Option<String>,
    pub type_name: Option<String>,
    pub shape_file: Option<String>,
    pub size_m: Option<[f64; 3]>,
    pub mass_kg: Option<f64>,
    pub center_of_gravity_m: Option<[f64; 3]>,
    pub inertia_tensor_kg_m2: Option<[f64; 3]>,
    pub wheel_radius_m: Option<f64>,
    pub wheel_count: Option<i32>,
    pub number_of_axles: Option<i32>,
    pub number_of_wheels: Option<f64>,
    pub max_brake_force_n: Option<f64>,
    pub max_handbrake_force_n: Option<f64>,
    pub brake_system: Option<String>,
    pub brake_equipment_type: Option<String>,
    pub min_coupler_strength_n: Option<f64>,
    pub engine: Option<EngineDefinition>,
    pub bogies: Vec<BogieDefinition>,
    pub warnings: Vec<RollingStockWarning>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct EngineDefinition {
    pub engine_type: Option<String>,
    pub max_power_w: Option<f64>,
    pub max_tractive_force_n: Option<f64>,
    pub max_velocity_mps: Option<f64>,
    pub max_rpm: Option<f64>,
    pub idle_rpm: Option<f64>,
    pub fuel_capacity_litres: Option<f64>,
    pub max_continuous_force_n: Option<f64>,
    pub max_dynamic_brake_force_n: Option<f64>,
    pub transmission_efficiency: Option<f64>,
    pub number_of_drive_axles: Option<i32>,
    pub number_of_wheels: Option<f64>,
    pub description: Option<String>,
    pub cab_view_file: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct BogieDefinition {
    pub shape_file: Option<String>,
    pub pivot_m: Option<[f64; 3]>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RollingStockWarning {
    pub message: String,
}

impl RollingStockDefinition {
    pub fn parse(
        document: &StfDocument,
        source_name: impl Into<String>,
    ) -> Result<Self, RollingStockError> {
        let source_name = source_name.into();
        let wagon = document.block_named("Wagon");
        let direct_engine = document.block_named("Engine");
        let root = wagon.or(direct_engine).ok_or_else(|| RollingStockError {
            source_name: source_name.clone(),
            message: "STF document has no Wagon or Engine root block".to_owned(),
        })?;
        let engine_block = root.block_named("Engine").or(direct_engine);
        let kind = if engine_block.is_some() {
            RollingStockKind::Locomotive
        } else {
            RollingStockKind::Wagon
        };
        let mut definition = Self {
            source_name,
            kind,
            name: text_value(root, "Name"),
            type_name: text_value(root, "Type"),
            shape_file: text_value(root, "WagonShape"),
            size_m: vector3_value(root, "Size", StfUnits::DistanceM),
            mass_kg: scalar_value(root, "Mass", StfUnits::MassKg),
            center_of_gravity_m: vector3_value(root, "CentreOfGravity", StfUnits::DistanceM)
                .or_else(|| vector3_value(root, "CenterOfGravity", StfUnits::DistanceM)),
            inertia_tensor_kg_m2: vector3_value(
                root,
                "InertiaTensor",
                StfUnits::RotationalInertiaKgM2,
            ),
            wheel_radius_m: scalar_value(root, "WheelRadius", StfUnits::DistanceM),
            wheel_count: integer_value(root, "NumWheels"),
            number_of_axles: integer_value(root, "ORTSNumberAxles"),
            number_of_wheels: scalar_value(root, "NumWheels", StfUnits::None),
            max_brake_force_n: scalar_value(root, "MaxBrakeForce", StfUnits::ForceNewtons),
            max_handbrake_force_n: scalar_value(root, "MaxHandbrakeForce", StfUnits::ForceNewtons),
            brake_system: text_value(root, "BrakeSystemType")
                .or_else(|| text_value(root, "BrakeSystem"))
                .map(|value| value.to_ascii_lowercase()),
            brake_equipment_type: text_value(root, "BrakeEquipmentType")
                .map(|value| value.to_ascii_lowercase()),
            min_coupler_strength_n: coupling_min_strength(root),
            engine: engine_block.map(parse_engine),
            bogies: parse_bogies(root),
            warnings: Vec::new(),
        };
        if definition.shape_file.is_none() {
            definition.warnings.push(RollingStockWarning {
                message: "WagonShape is missing.".to_owned(),
            });
        }
        if definition.mass_kg.is_none() {
            definition.warnings.push(RollingStockWarning {
                message: "Mass is missing or has an unsupported unit.".to_owned(),
            });
        }
        if definition.kind == RollingStockKind::Locomotive && definition.engine.is_none() {
            definition.warnings.push(RollingStockWarning {
                message: "Locomotive has no Engine block.".to_owned(),
            });
        }
        Ok(definition)
    }
}

fn parse_engine(block: &StfElement) -> EngineDefinition {
    EngineDefinition {
        engine_type: text_value(block, "Type"),
        max_power_w: scalar_value(block, "MaxPower", StfUnits::PowerWatts),
        max_tractive_force_n: scalar_value(block, "MaxForce", StfUnits::ForceNewtons),
        max_velocity_mps: scalar_value(block, "MaxVelocity", StfUnits::SpeedMps),
        max_rpm: scalar_value(block, "MaxRPM", StfUnits::None),
        idle_rpm: scalar_value(block, "IdleRPM", StfUnits::None),
        fuel_capacity_litres: scalar_value(block, "FuelCapacity", StfUnits::VolumeLitres),
        max_continuous_force_n: scalar_value(block, "MaxContinuousForce", StfUnits::ForceNewtons),
        max_dynamic_brake_force_n: scalar_value(
            block,
            "DynamicBrakesMaximumForce",
            StfUnits::ForceNewtons,
        ),
        transmission_efficiency: scalar_value(
            block,
            "ORTSDieselTransmissionEfficiency",
            StfUnits::None,
        )
        .map(|value| value.clamp(0.001, 1.0)),
        number_of_drive_axles: integer_value(block, "ORTSNumberDriveAxles"),
        number_of_wheels: scalar_value(block, "NumWheels", StfUnits::None),
        description: text_value(block, "Description"),
        cab_view_file: text_value(block, "CabView"),
    }
}

fn coupling_min_strength(element: &StfElement) -> Option<f64> {
    let spring = element.block_named("Coupling")?.block_named("Spring")?;
    let parse_break = |name: &str| {
        let block = spring.block_named(name)?;
        block
            .atom_values()
            .filter_map(|value| convert_stf_unit(value, StfUnits::ForceNewtons))
            .filter(|value| *value > 9.9)
            .reduce(f64::min)
    };
    parse_break("ORTSBreak").or_else(|| parse_break("Break"))
}

fn parse_bogies(root: &StfElement) -> Vec<BogieDefinition> {
    root.blocks_named("Bogie")
        .map(|block| BogieDefinition {
            shape_file: text_value(block, "Bogie")
                .or_else(|| text_value(block, "Bogey"))
                .or_else(|| text_value(block, "WagonShape")),
            pivot_m: vector3_value(block, "Pivot", StfUnits::DistanceM),
        })
        .collect()
}

fn text_value(element: &StfElement, name: &str) -> Option<String> {
    element
        .block_named(name)
        .and_then(|block| block.atom_values().next())
        .or_else(|| element.scalar_after(name))
        .map(str::to_owned)
}

fn scalar_value(element: &StfElement, name: &str, units: StfUnits) -> Option<f64> {
    let value = element
        .block_named(name)
        .and_then(|block| block.atom_values().next())
        .or_else(|| element.scalar_after(name))?;
    convert_stf_unit(value, units)
}

fn vector3_value(element: &StfElement, name: &str, units: StfUnits) -> Option<[f64; 3]> {
    let block = element.block_named(name)?;
    let mut values = block
        .atom_values()
        .map(|value| convert_stf_unit(value, units));
    Some([values.next()??, values.next()??, values.next()??])
}

fn integer_value(element: &StfElement, name: &str) -> Option<i32> {
    let value = element
        .block_named(name)
        .and_then(|block| block.atom_values().next())
        .or_else(|| element.scalar_after(name))?;
    value.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrails_stf::{NoIncludes, StfReader};

    fn parse(text: &str) -> StfDocument {
        StfReader::new("test.eng", text, 1, NoIncludes)
            .read_tree()
            .unwrap()
    }

    #[test]
    fn parses_wagon_mass_dimensions_and_brakes() {
        let document = parse(
            r#"
            Wagon (
                WagonShape ( "freight.s" )
                Size ( 2.9m 4m 20m )
                Mass ( 80t )
                CentreOfGravity ( 0m 1.2m 0m )
                WheelRadius ( 0.46m )
                NumWheels ( 8 )
                ORTSNumberAxles ( 4 )
                MaxBrakeForce ( 120kN )
                BrakeSystemType ( Air_single_pipe )
                BrakeEquipmentType ( Distributor )
                Coupling ( Spring ( Break ( 200kN 180kN ) ORTSBreak ( 150kN 160kN ) ) )
            )
            "#,
        );
        let wagon = RollingStockDefinition::parse(&document, "freight.wag").unwrap();
        assert_eq!(wagon.kind, RollingStockKind::Wagon);
        assert_eq!(wagon.shape_file.as_deref(), Some("freight.s"));
        assert_eq!(wagon.mass_kg, Some(80_000.0));
        assert_eq!(wagon.size_m, Some([2.9, 4.0, 20.0]));
        assert_eq!(wagon.wheel_radius_m, Some(0.46));
        assert_eq!(wagon.wheel_count, Some(8));
        assert_eq!(wagon.number_of_axles, Some(4));
        assert_eq!(wagon.number_of_wheels, Some(8.0));
        assert_eq!(wagon.max_brake_force_n, Some(120_000.0));
        assert_eq!(wagon.brake_system.as_deref(), Some("air_single_pipe"));
        assert_eq!(wagon.brake_equipment_type.as_deref(), Some("distributor"));
        assert_eq!(wagon.min_coupler_strength_n, Some(150_000.0));
    }

    #[test]
    fn parses_locomotive_engine_power_force_and_speed() {
        let document = parse(
            r#"
            Wagon (
                WagonShape ( "diesel.s" )
                Mass ( 120t )
                Engine (
                    Type ( Diesel )
                    MaxPower ( 2000kW )
                    MaxForce ( 250kN )
                    MaxVelocity ( 120km/h )
                    MaxRPM ( 900 )
                    IdleRPM ( 300 )
                    FuelCapacity ( 4000l )
                    MaxContinuousForce ( 180kN )
                    DynamicBrakesMaximumForce ( 100kN )
                    ORTSDieselTransmissionEfficiency ( 1.2 )
                    ORTSNumberDriveAxles ( 6 )
                    NumWheels ( 12 )
                    Description ( "Road diesel" )
                    CabView ( "cab.cvf" )
                )
            )
            "#,
        );
        let locomotive = RollingStockDefinition::parse(&document, "diesel.eng").unwrap();
        assert_eq!(locomotive.kind, RollingStockKind::Locomotive);
        let engine = locomotive.engine.unwrap();
        assert_eq!(engine.engine_type.as_deref(), Some("Diesel"));
        assert_eq!(engine.max_power_w, Some(2_000_000.0));
        assert_eq!(engine.max_tractive_force_n, Some(250_000.0));
        assert!((engine.max_velocity_mps.unwrap() - 33.3333336).abs() < 0.001);
        assert_eq!(engine.max_rpm, Some(900.0));
        assert_eq!(engine.fuel_capacity_litres, Some(4000.0));
        assert_eq!(engine.max_continuous_force_n, Some(180_000.0));
        assert_eq!(engine.max_dynamic_brake_force_n, Some(100_000.0));
        assert_eq!(engine.transmission_efficiency, Some(1.0));
        assert_eq!(engine.number_of_drive_axles, Some(6));
        assert_eq!(engine.number_of_wheels, Some(12.0));
        assert_eq!(engine.description.as_deref(), Some("Road diesel"));
        assert_eq!(engine.cab_view_file.as_deref(), Some("cab.cvf"));
    }

    #[test]
    fn retains_missing_physics_as_warnings_instead_of_inventing_values() {
        let document = parse("Wagon ( WagonShape ( \"empty.s\" ) )");
        let wagon = RollingStockDefinition::parse(&document, "empty.wag").unwrap();
        assert_eq!(wagon.mass_kg, None);
        assert!(
            wagon
                .warnings
                .iter()
                .any(|warning| warning.message.contains("Mass"))
        );
    }

    #[test]
    fn rejects_documents_without_a_wagon_or_engine_root() {
        let document = parse("SomeOtherRoot ( Value ( 1 ) )");
        assert!(RollingStockDefinition::parse(&document, "bad.eng").is_err());
    }
}
