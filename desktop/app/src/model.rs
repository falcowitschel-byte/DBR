//! Domain model for the reverse-engineered DanBasic 8 project database.
//!
//! The original application stores every record in a SQLite table with
//! `KEY TEXT, DATEN BLOB`.  The field offsets below were recovered with REA
//! (Ghidra 12.2) and checked against the running original application and all
//! bundled example projects.  See `rust/research/RE_FINDINGS.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Names of the ten building-component slots in an FB7 room record.
pub const COMPONENT_NAMES_DE: [&str; 10] = [
    "Außenfenster",
    "Dachfenster",
    "Außentür",
    "Außenwand",
    "Wand an Erdreich",
    "Wand an unbeheizt",
    "Dach",
    "Dachraumdecke",
    "Fußboden an Keller",
    "Boden an Erdreich",
];

/// Temperature-correction factors used by the standard (uninsulated) room
/// calculation.  The values reproduce the stored losses exactly for every
/// room of example projects 1, 2 and 5.
pub const COMPONENT_TEMPERATURE_FACTORS: [f64; 10] =
    [1.0, 1.0, 1.0, 1.0, 0.3, 0.5, 1.0, 0.5, 0.5, 0.3];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub building_name: String,
    pub date: String,
    pub postal_code: String,
    pub location: String,
    pub outdoor_temperature_c: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Level {
    pub number: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Room {
    pub key: String,
    pub code: String,
    pub level_no: String,
    pub building_unit_no: String,
    pub room_no: String,
    pub name: String,

    pub indoor_temperature_c: f64,
    pub air_change_rate_per_h: f64,
    pub width_m: f64,
    pub length_m: f64,
    pub area_m2: f64,
    pub height_m: f64,
    pub volume_m3: f64,

    /// One-byte enable flags recovered at FB7[1034..1044].
    pub component_present: [bool; 10],
    /// Insulation-class bytes for slots 3..9 at FB7[1047..1054].
    /// 0 means "keine Dämmung"; 1..=8 select a column of the original
    /// 9x9 U-value adjustment table.
    pub insulation_classes: [u8; 7],
    /// "Abzug von Wand" flags at FB7[1044..1047].
    pub deduct_outer_window_from_wall: bool,
    pub deduct_roof_window_from_roof: bool,
    pub deduct_outer_door_from_wall: bool,

    /// U-values of the ten component slots (W/(m²K)).
    pub u_values: [f64; 10],
    /// Entered component areas before window/door deduction (m²).
    pub component_areas_m2: [f64; 10],
    /// Stored Wärmeverlust for each component slot (W).
    pub component_losses_w: [f64; 10],

    pub transmission_loss_w: f64,
    pub ventilation_loss_w: f64,
    pub heating_load_w: f64,
    pub specific_load_w_per_m2: f64,
    pub specific_load_w_per_m3: f64,

    /// Design temperatures stored alongside the room record.
    /// The original UI labels the first pair as VL-Temperatur / RL-Temperatur.
    pub supply_temperature_c: f64,
    pub return_temperature_c: f64,
    /// The historically named `max_*` fields are FB7+0x3b0/+0x3b8: the prior
    /// ("bisherige") VL/RL pair used as the start point/reset backup by the
    /// temperature optimizer. They are not an independent maximum limit.
    pub max_supply_temperature_c: f64,
    pub max_return_temperature_c: f64,

    /// Second heating/optimization pass gate at FB7 byte offset 0x420.
    /// False selects the records for which DB8 skipped optimized fields.
    pub radiator_optimization_enabled: bool,
    /// Handvorgabe für die Heizkörper bei FB7[1056] == 2 (ATS V14).
    /// Die unabhängig berechnete Raumheizlast an Offset 904 bleibt erhalten.
    pub manual_radiator_load_w: Option<f64>,
    pub radiator_count: usize,
}

impl Room {
    pub fn radiator_load_w(&self) -> f64 {
        self.manual_radiator_load_w.unwrap_or(self.heating_load_w)
    }

    pub fn level_label<'a>(&'a self, levels: &'a [Level]) -> &'a str {
        levels
            .iter()
            .find(|level| level.number == self.level_no)
            .map(|level| level.name.as_str())
            .unwrap_or(self.level_no.as_str())
    }

    pub fn display_name(&self) -> String {
        format!("{} · {} {}", self.level_no, self.room_no, self.name)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Radiator {
    pub key: String,
    pub sequence: usize,
    /// Index into `Project::rooms` (resolved from the room's radiator count
    /// and the deterministic record order).
    pub room_index: Option<usize>,
    /// Nine-digit construction-type group from `HKD[252:261]`, used as the
    /// first key component of VDI table7000 (e.g. `001001001`).
    pub construction_group_code: String,
    /// Selected construction type from `HKD[262:282]` (e.g. `22`), matching
    /// VDI700 field6 / blob offset225.
    pub construction_type_code: String,

    pub thickness_mm: f64,
    pub height_mm: f64,
    pub length_mm: f64,
    pub output_w: f64,
    pub mass_flow_kg_h: f64,
    /// Stored water density used for the HKD volume-flow fields (kg/m³).
    pub density_kg_per_m3: f64,
    /// Stored volume flow derived from mass flow and density (l/h).
    pub volume_flow_l_per_h: f64,
    /// Stored optimized volume flow (l/h); zero when no optimized mass flow exists.
    pub volume_flow_optimized_l_per_h: f64,

    pub kv_without_heating_load: f64,
    pub control_deviation_without_heating_load_k: f64,
    pub preset_without_heating_load: String,
    /// Valve search mode byte HKD\[0xf9\]; 2→search limit 2.0 in all fixtures.
    pub valve_search_mode: u8,
    /// HKD\[0x163\]: non-zero selects the unported alternative valve branch.
    pub valve_alternative_branch: bool,
    /// Ventiltyp aus HKD\[18..36\], z. B. `DAN11A001000015001`. Mit `V41D` davor
    /// ergibt sich die Familie im Armaturenstamm.
    pub valve_key: String,
    /// HKD\[0x165\]: Das Original setzt das Byte, wenn die Ventilwahl mit 0x58f endet.
    pub valve_warning: bool,
    /// HKD\[0x78\] is the normal-path design pressure drop (used for BOTH base
    /// and optimized passes). HKD\[0x80\] is only read by the unported
    /// alternative HKD\[0x163\]!=0 branch; despite the legacy field name
    /// `valve_design_pressure_drop_optimized_kpa`, it is NOT the normal
    /// optimized-pass pressure drop.
    #[serde(rename = "valve_design_pressure_drop_base_mbar")]
    pub valve_design_pressure_drop_base_kpa: f64,
    #[serde(rename = "valve_design_pressure_drop_optimized_mbar")]
    pub valve_design_pressure_drop_optimized_kpa: f64,

    pub return_temperature_optimized_c: f64,
    pub mass_flow_optimized_kg_h: f64,
    pub kv_optimized: f64,
    pub control_deviation_optimized_k: f64,
    pub oversizing_factor: f64,
    pub preset_with_heating_load: Option<String>,
}

impl Radiator {
    pub fn valve_family_prefix(&self) -> Option<String> {
        let key = &self.valve_key;
        (key.len() == 18 && key.bytes().all(|b| b.is_ascii_alphanumeric()))
            .then(|| format!("V41D{key}"))
    }

    /// Base preset suffix as consumed by the valve selection model. The
    /// stored HKD text includes a nine-byte numeric prefix before the suffix;
    /// literal `N` is stored as a single character.
    pub fn preset_without_heating_load_suffix(&self) -> &str {
        let value = self.preset_without_heating_load.as_str();
        if value.eq_ignore_ascii_case("N") {
            value
        } else if value.len() > 9 {
            value.get(9..).unwrap_or(value)
        } else {
            value
        }
    }

    /// The room list shows the optimized mass flow where the optimizer wrote
    /// one.  A few records (e.g. radiator 6 in example project 1) have no
    /// optimization result; the original grid then shows the base mass flow.
    pub fn effective_mass_flow_kg_h(&self) -> f64 {
        if self.mass_flow_optimized_kg_h > 0.0 {
            self.mass_flow_optimized_kg_h
        } else {
            self.mass_flow_kg_h
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FloorCircuit {
    pub key: String,
    pub sequence: usize,
    pub room_index: Option<usize>,
    pub descriptor: String,
    pub area_m2: f64,
    pub water_flow_l_per_min: f64,
    pub length_m: f64,
    pub pressure_loss_mbar: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// Directory name of the project, also used by the original app in its
    /// recent-project list and status bar.
    pub name: String,
    #[serde(skip_serializing)]
    pub source_path: String,
    pub meta: ProjectMeta,
    pub levels: Vec<Level>,
    pub rooms: Vec<Room>,
    pub radiators: Vec<Radiator>,
    pub floor_circuits: Vec<FloorCircuit>,
    pub table_counts: BTreeMap<String, usize>,
    pub warnings: Vec<String>,
}

impl Project {
    pub fn total_heating_load_w(&self) -> f64 {
        self.rooms.iter().map(|room| room.heating_load_w).sum()
    }

    pub fn total_transmission_w(&self) -> f64 {
        self.rooms.iter().map(|room| room.transmission_loss_w).sum()
    }

    pub fn total_ventilation_w(&self) -> f64 {
        self.rooms.iter().map(|room| room.ventilation_loss_w).sum()
    }

    pub fn radiators_for_room(&self, room_index: usize) -> Vec<&Radiator> {
        self.radiators
            .iter()
            .filter(|radiator| radiator.room_index == Some(room_index))
            .collect()
    }

    /// Raum eines Heizkörpers. `load_project` ordnet immer zu, von Hand
    /// aufgebaute Projekte nicht unbedingt.
    pub fn room_of(&self, radiator: &Radiator) -> anyhow::Result<(usize, &Room)> {
        let key = &radiator.key;
        let Some(index) = radiator.room_index else {
            anyhow::bail!("{key}: kein Raum zugeordnet");
        };
        let Some(room) = self.rooms.get(index) else {
            anyhow::bail!("{key}: Raumindex {index} liegt außerhalb der Raumliste");
        };
        Ok((index, room))
    }

    pub fn floor_circuits_for_room(&self, room_index: usize) -> Vec<&FloorCircuit> {
        self.floor_circuits
            .iter()
            .filter(|circuit| circuit.room_index == Some(room_index))
            .collect()
    }
}
