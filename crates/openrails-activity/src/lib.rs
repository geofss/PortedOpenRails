// SPDX-License-Identifier: GPL-3.0-or-later
//! Core MSTS/Open Rails activity (.act) header and player-service parser.
//! Event execution and activity-object simulation remain separate systems.

#![forbid(unsafe_code)]

use openrails_stf::{StfDocument, StfElement, StfUnits, convert_stf_unit};
use std::error::Error;
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActivityError {
    pub source_name: String,
    pub message: String,
}
impl fmt::Display for ActivityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.source_name, self.message)
    }
}
impl Error for ActivityError {}

#[derive(Clone, Debug, PartialEq)]
pub struct ActivityDefinition {
    pub source_name: String,
    pub serial: i32,
    pub header: ActivityHeader,
    pub file: Option<ActivityFileData>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ActivityHeader {
    pub route_id: Option<String>,
    pub name: Option<String>,
    pub description: String,
    pub briefing: String,
    pub complete_activity: i32,
    pub activity_type: i32,
    pub mode: i32,
    pub start_time: [i32; 3],
    pub season: i32,
    pub weather: i32,
    pub path_id: Option<String>,
    pub starting_speed_mps: f64,
    pub duration_hm: [i32; 2],
    pub difficulty: i32,
    pub animals: i32,
    pub workers: i32,
    pub fuel_water: i32,
    pub fuel_coal: i32,
    pub fuel_diesel: i32,
    pub fuel_wood: i32,
    pub fuel_sand: i32,
    pub load_stations_population_file: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ActivityFileData {
    pub next_service_uid: i32,
    pub next_activity_object_uid: i32,
    pub player_service: Option<PlayerServiceDefinition>,
    pub activity_objects_present: bool,
    pub events_present: bool,
    pub traffic_definition_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerServiceDefinition {
    pub name: String,
    pub traffic: Option<PlayerTrafficDefinition>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerTrafficDefinition {
    pub start_time_seconds: i32,
    pub items: Vec<PlayerTrafficItem>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerTrafficItem {
    pub arrival_time_seconds: i32,
    pub depart_time_seconds: i32,
    pub skip_count: i32,
    pub distance_down_path_m: f64,
    pub platform_start_id: i32,
}

impl ActivityDefinition {
    pub fn parse(
        document: &StfDocument,
        source_name: impl Into<String>,
    ) -> Result<Self, ActivityError> {
        let source_name = source_name.into();
        let root = document
            .block_named("Tr_Activity")
            .ok_or_else(|| error(&source_name, "STF document has no Tr_Activity root"))?;
        let header = root
            .block_named("Tr_Activity_Header")
            .ok_or_else(|| error(&source_name, "Tr_Activity has no Tr_Activity_Header"))?;
        let file = root.block_named("Tr_Activity_File").map(parse_activity_file);
        let mut warnings = Vec::new();
        if file.is_none() {
            warnings.push("Tr_Activity_File is missing; only header data is available.".to_owned());
        }
        Ok(Self {
            source_name,
            serial: integer_value(root, "Serial").unwrap_or(1),
            header: parse_header(header),
            file,
            warnings,
        })
    }
}

fn parse_header(block: &StfElement) -> ActivityHeader {
    let start_time = block
        .block_named("StartTime")
        .and_then(|value| int_vector::<3>(value))
        .unwrap_or([10, 0, 0]);
    let duration_hm = block
        .block_named("Duration")
        .and_then(|value| int_vector::<2>(value))
        .unwrap_or([1, 0]);
    ActivityHeader {
        route_id: text_value(block, "RouteID"),
        name: text_value(block, "Name"),
        description: text_value(block, "Description").unwrap_or_else(|| " ".to_owned()),
        briefing: text_value(block, "Briefing").unwrap_or_else(|| " ".to_owned()),
        complete_activity: integer_value(block, "CompleteActivity").unwrap_or(1),
        activity_type: integer_value(block, "Type").unwrap_or(0),
        mode: integer_value(block, "Mode").unwrap_or(0),
        start_time,
        season: integer_value(block, "Season").unwrap_or(0),
        weather: integer_value(block, "Weather").unwrap_or(0),
        path_id: text_value(block, "PathID"),
        starting_speed_mps: scalar_value(block, "StartingSpeed", StfUnits::SpeedMps)
            .unwrap_or(0.0),
        duration_hm,
        difficulty: integer_value(block, "Difficulty").unwrap_or(0),
        animals: integer_value(block, "Animals").unwrap_or(100),
        workers: integer_value(block, "Workers").unwrap_or(0),
        fuel_water: integer_value(block, "FuelWater").unwrap_or(100),
        fuel_coal: integer_value(block, "FuelCoal").unwrap_or(100),
        fuel_diesel: integer_value(block, "FuelDiesel").unwrap_or(100),
        fuel_wood: integer_value(block, "FuelWood").unwrap_or(100),
        fuel_sand: integer_value(block, "FuelSand").unwrap_or(100),
        load_stations_population_file: text_value(block, "ORTSLoadStationsPopulation"),
    }
}

fn parse_activity_file(block: &StfElement) -> ActivityFileData {
    ActivityFileData {
        next_service_uid: integer_value(block, "NextServiceUID").unwrap_or(1),
        next_activity_object_uid: integer_value(block, "NextActivityObjectUID").unwrap_or(32786),
        player_service: block
            .block_named("Player_Service_Definition")
            .map(parse_player_service),
        activity_objects_present: block.block_named("ActivityObjects").is_some(),
        events_present: block.block_named("Events").is_some(),
        traffic_definition_name: block
            .block_named("Traffic_Definition")
            .and_then(|traffic| traffic.atom_values().next())
            .map(str::to_owned),
    }
}

fn parse_player_service(block: &StfElement) -> PlayerServiceDefinition {
    PlayerServiceDefinition {
        name: block.atom_values().next().unwrap_or_default().to_owned(),
        traffic: block
            .block_named("Player_Traffic_Definition")
            .map(parse_player_traffic),
    }
}

fn parse_player_traffic(block: &StfElement) -> PlayerTrafficDefinition {
    let start_time_seconds = block
        .atom_values()
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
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
                    distance_down_path =
                        block_scalar(child, StfUnits::DistanceM).unwrap_or(distance_down_path);
                }
                Some("platformstartid") => {
                    if let Some(platform_start_id) = block_integer(child) {
                        items.push(PlayerTrafficItem {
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
    PlayerTrafficDefinition {
        start_time_seconds,
        items,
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

fn int_vector<const N: usize>(element: &StfElement) -> Option<[i32; N]> {
    let values = element
        .atom_values()
        .take(N)
        .map(str::parse::<i32>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    values.try_into().ok()
}

fn error(source_name: &str, message: &str) -> ActivityError {
    ActivityError {
        source_name: source_name.to_owned(),
        message: message.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrails_stf::{NoIncludes, StfReader};

    fn parse(text: &str) -> StfDocument {
        StfReader::new("test.act", text, 1, NoIncludes)
            .read_tree()
            .unwrap()
    }

    #[test]
    fn parses_activity_header_and_native_defaults() {
        let document = parse(
            r#"
            Tr_Activity (
                Serial ( 9 )
                Tr_Activity_Header (
                    RouteID ( "SCE" )
                    Name ( "Morning passenger" )
                    Description ( "Passenger run" )
                    Briefing ( "Depart on time" )
                    CompleteActivity ( 1 )
                    Type ( 0 )
                    Mode ( 0 )
                    StartTime ( 8 15 30 )
                    Season ( 1 )
                    Weather ( 0 )
                    PathID ( "Main.pat" )
                    StartingSpeed ( 36km/h )
                    Duration ( 1 45 )
                    Difficulty ( 2 )
                    Animals ( 90 )
                    Workers ( 25 )
                    FuelWater ( 80 )
                    FuelCoal ( 70 )
                    FuelDiesel ( 60 )
                    FuelWood ( 50 )
                    FuelSand ( 40 )
                    ORTSLoadStationsPopulation ( "population.dat" )
                )
            )
            "#,
        );
        let activity = ActivityDefinition::parse(&document, "morning.act").unwrap();
        assert_eq!(activity.serial, 9);
        assert_eq!(activity.header.route_id.as_deref(), Some("SCE"));
        assert_eq!(activity.header.name.as_deref(), Some("Morning passenger"));
        assert_eq!(activity.header.start_time, [8, 15, 30]);
        assert_eq!(activity.header.duration_hm, [1, 45]);
        assert!((activity.header.starting_speed_mps - 10.0).abs() < 0.001);
        assert_eq!(activity.header.fuel_sand, 40);
        assert_eq!(
            activity.header.load_stations_population_file.as_deref(),
            Some("population.dat")
        );
    }

    #[test]
    fn parses_player_service_and_traffic_items() {
        let document = parse(
            r#"
            Tr_Activity (
                Tr_Activity_Header ( RouteID ( "SCE" ) Name ( "Test" ) )
                Tr_Activity_File (
                    NextServiceUID ( 8 )
                    NextActivityObjectUID ( 40000 )
                    Player_Service_Definition (
                        "Freight.con"
                        Player_Traffic_Definition (
                            3600
                            ArrivalTime ( 3700 )
                            DepartTime ( 3720 )
                            SkipCount ( 1 )
                            DistanceDownPath ( 1200m )
                            PlatformStartID ( 55 )
                        )
                    )
                    Events ( )
                    ActivityObjects ( )
                    Traffic_Definition ( "Weekday" )
                )
            )
            "#,
        );
        let activity = ActivityDefinition::parse(&document, "test.act").unwrap();
        let file = activity.file.unwrap();
        assert_eq!(file.next_service_uid, 8);
        assert_eq!(file.next_activity_object_uid, 40000);
        assert!(file.events_present);
        assert!(file.activity_objects_present);
        assert_eq!(file.traffic_definition_name.as_deref(), Some("Weekday"));
        let player = file.player_service.unwrap();
        assert_eq!(player.name, "Freight.con");
        let traffic = player.traffic.unwrap();
        assert_eq!(traffic.start_time_seconds, 3600);
        assert_eq!(traffic.items.len(), 1);
        assert_eq!(traffic.items[0].platform_start_id, 55);
        assert_eq!(traffic.items[0].distance_down_path_m, 1200.0);
    }

    #[test]
    fn warns_when_activity_file_section_is_absent() {
        let document = parse(
            r#"Tr_Activity ( Tr_Activity_Header ( RouteID ( "SCE" ) ) )"#,
        );
        let activity = ActivityDefinition::parse(&document, "header-only.act").unwrap();
        assert!(activity.file.is_none());
        assert_eq!(activity.warnings.len(), 1);
    }

    #[test]
    fn rejects_missing_activity_header() {
        let document = parse("Tr_Activity ( Serial ( 1 ) )");
        assert!(ActivityDefinition::parse(&document, "invalid.act").is_err());
    }
}
