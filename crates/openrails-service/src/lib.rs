// SPDX-License-Identifier: GPL-3.0-or-later
//! MSTS/Open Rails service (.srv) and traffic (.trf) definition parsers.

#![forbid(unsafe_code)]

use openrails_stf::{StfDocument, StfElement, StfUnits, convert_stf_unit};
use std::error::Error;
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ServiceFileError {
    pub source_name: String,
    pub message: String,
}
impl fmt::Display for ServiceFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.source_name, self.message)
    }
}
impl Error for ServiceFileError {}

#[derive(Clone, Debug, PartialEq)]
pub struct ServiceDefinition {
    pub source_name: String,
    pub serial: Option<i32>,
    pub name: Option<String>,
    pub train_config: Option<String>,
    pub path_id: Option<String>,
    pub max_wheel_acceleration: Option<f64>,
    pub efficiency: Option<f64>,
    pub timetable: Option<ServiceTimeTable>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ServiceTimeTable {
    pub initial_speed: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrafficDefinition {
    pub source_name: String,
    pub name: String,
    pub serial: i32,
    pub services: Vec<TrafficService>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrafficService {
    pub service_definition: String,
    pub time: i32,
    pub items: Vec<TrafficItem>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrafficItem {
    pub arrival_time_seconds: i32,
    pub depart_time_seconds: i32,
    pub skip_count: i32,
    pub distance_down_path_m: f64,
    pub platform_start_id: i32,
}

impl ServiceDefinition {
    pub fn parse(
        document: &StfDocument,
        source_name: impl Into<String>,
    ) -> Result<Self, ServiceFileError> {
        let source_name = source_name.into();
        let root = document
            .block_named("Service_Definition")
            .ok_or_else(|| error(&source_name, "STF document has no Service_Definition root"))?;
        let timetable = root.block_named("TimeTable").map(|block| ServiceTimeTable {
            initial_speed: scalar_value(block, "StartingSpeed", StfUnits::None),
        });
        Ok(Self {
            source_name,
            serial: integer_value(root, "Serial"),
            name: text_value(root, "Name"),
            train_config: text_value(root, "Train_Config"),
            path_id: text_value(root, "PathID"),
            max_wheel_acceleration: scalar_value(
                root,
                "MaxWheelAcceleration",
                StfUnits::None,
            ),
            efficiency: scalar_value(root, "Efficiency", StfUnits::None),
            timetable,
        })
    }
}

impl TrafficDefinition {
    pub fn parse(
        document: &StfDocument,
        source_name: impl Into<String>,
    ) -> Result<Self, ServiceFileError> {
        let source_name = source_name.into();
        let root = document
            .block_named("Traffic_Definition")
            .ok_or_else(|| error(&source_name, "STF document has no Traffic_Definition root"))?;
        let name = root
            .atom_values()
            .next()
            .ok_or_else(|| error(&source_name, "Traffic_Definition has no name"))?
            .to_owned();
        let serial = integer_value(root, "Serial")
            .ok_or_else(|| error(&source_name, "Traffic_Definition has no Serial"))?;
        let services = root
            .blocks_named("Service_Definition")
            .map(parse_traffic_service)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|message| error(&source_name, &message))?;
        Ok(Self {
            source_name,
            name,
            serial,
            services,
        })
    }
}

fn parse_traffic_service(block: &StfElement) -> Result<TrafficService, String> {
    let mut atoms = block.atom_values();
    let service_definition = atoms
        .next()
        .ok_or_else(|| "Service_Definition has no service filename".to_owned())?
        .to_owned();
    let time = atoms
        .next()
        .and_then(|value| value.parse::<i32>().ok())
        .ok_or_else(|| "Service_Definition has no valid start time".to_owned())?;

    let mut arrival_time = 0_i32;
    let mut depart_time = 0_i32;
    let mut skip_count = 0_i32;
    let mut distance_down_path = 0.0_f64;
    let mut items = Vec::new();

    if let Some(children) = block.children() {
        for child in children {
            match child.name().map(str::to_ascii_lowercase).as_deref() {
                Some("arrivaltime") => {
                    arrival_time = block_scalar(child, StfUnits::TimeSeconds)
                        .unwrap_or(arrival_time as f64) as i32;
                }
                Some("departtime") => {
                    depart_time = block_scalar(child, StfUnits::TimeSeconds)
                        .unwrap_or(depart_time as f64) as i32;
                }
                Some("skipcount") => {
                    skip_count = block_integer(child).unwrap_or(skip_count);
                }
                Some("distancedownpath") => {
                    distance_down_path = block_scalar(child, StfUnits::DistanceM)
                        .unwrap_or(distance_down_path);
                }
                Some("platformstartid") => {
                    if let Some(platform_start_id) = block_integer(child) {
                        items.push(TrafficItem {
                            arrival_time_seconds: arrival_time,
                            depart_time_seconds: depart_time,
                            skip_count,
                            distance_down_path_m: distance_down_path,
                            platform_start_id,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    Ok(TrafficService {
        service_definition,
        time,
        items,
    })
}

fn text_value(element: &StfElement, name: &str) -> Option<String> {
    element
        .block_named(name)
        .and_then(|block| block.atom_values().next())
        .or_else(|| element.scalar_after(name))
        .map(str::to_owned)
}

fn integer_value(element: &StfElement, name: &str) -> Option<i32> {
    element
        .block_named(name)
        .and_then(block_integer)
        .or_else(|| element.scalar_after(name)?.parse().ok())
}

fn scalar_value(element: &StfElement, name: &str, units: StfUnits) -> Option<f64> {
    element
        .block_named(name)
        .and_then(|block| block_scalar(block, units))
        .or_else(|| {
            let value = element.scalar_after(name)?;
            convert_stf_unit(value, units)
        })
}

fn block_integer(element: &StfElement) -> Option<i32> {
    element.atom_values().next()?.parse().ok()
}

fn block_scalar(element: &StfElement, units: StfUnits) -> Option<f64> {
    convert_stf_unit(element.atom_values().next()?, units)
}

fn error(source_name: &str, message: &str) -> ServiceFileError {
    ServiceFileError {
        source_name: source_name.to_owned(),
        message: message.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrails_stf::{NoIncludes, StfReader};

    fn parse(text: &str) -> StfDocument {
        StfReader::new("test.srv", text, 1, NoIncludes)
            .read_tree()
            .unwrap()
    }

    #[test]
    fn parses_service_definition_and_timetable() {
        let document = parse(
            r#"
            Service_Definition (
                Serial ( 12 )
                Name ( "Morning freight" )
                Train_Config ( "Freight.con" )
                PathID ( "MainLine.pat" )
                MaxWheelAcceleration ( 0.12 )
                Efficiency ( 0.9 )
                TimeTable ( StartingSpeed ( 15 ) )
            )
            "#,
        );
        let service = ServiceDefinition::parse(&document, "morning.srv").unwrap();
        assert_eq!(service.serial, Some(12));
        assert_eq!(service.name.as_deref(), Some("Morning freight"));
        assert_eq!(service.train_config.as_deref(), Some("Freight.con"));
        assert_eq!(service.path_id.as_deref(), Some("MainLine.pat"));
        assert_eq!(service.max_wheel_acceleration, Some(0.12));
        assert_eq!(service.efficiency, Some(0.9));
        assert_eq!(service.timetable.unwrap().initial_speed, Some(15.0));
    }

    #[test]
    fn parses_traffic_service_items_in_order() {
        let document = parse(
            r#"
            Traffic_Definition (
                "Weekday traffic"
                Serial ( 4 )
                Service_Definition ( "Freight.srv" 3600
                    ArrivalTime ( 3700 )
                    DepartTime ( 3720 )
                    SkipCount ( 1 )
                    DistanceDownPath ( 1200m )
                    PlatformStartID ( 55 )
                    ArrivalTime ( 3800 )
                    DepartTime ( 3820 )
                    SkipCount ( 0 )
                    DistanceDownPath ( 2400m )
                    PlatformStartID ( 56 )
                )
            )
            "#,
        );
        let traffic = TrafficDefinition::parse(&document, "weekday.trf").unwrap();
        assert_eq!(traffic.name, "Weekday traffic");
        assert_eq!(traffic.serial, 4);
        assert_eq!(traffic.services.len(), 1);
        assert_eq!(traffic.services[0].service_definition, "Freight.srv");
        assert_eq!(traffic.services[0].time, 3600);
        assert_eq!(traffic.services[0].items.len(), 2);
        assert_eq!(traffic.services[0].items[0].arrival_time_seconds, 3700);
        assert_eq!(traffic.services[0].items[1].platform_start_id, 56);
        assert_eq!(traffic.services[0].items[1].distance_down_path_m, 2400.0);
    }

    #[test]
    fn rejects_missing_service_and_traffic_roots() {
        let document = parse("Unknown ( Value ( 1 ) )");
        assert!(ServiceDefinition::parse(&document, "bad.srv").is_err());
        assert!(TrafficDefinition::parse(&document, "bad.trf").is_err());
    }
}
