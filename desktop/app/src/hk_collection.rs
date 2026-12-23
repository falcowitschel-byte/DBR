//! Typed, script-free H1024 `getHK` collection model (task-19).
//!
//! The four tagHK outputs are `f64[20]` arrays: heating/second a350
//! references and the corresponding a940 optimized returns. The installed
//! DB8vdi catalog has exactly one 7102 row per 7000 body and inactive cooling,
//! so the verified path is `n=1`; the loop still models the array/status
//! fields and last-iteration scalar exponents explicitly.

use crate::radiator::{
    H1024EffectiveOutputInput, H1024OptimizedReturnInput, H1024RatioCheckInput,
    VdiRadiatorHeatingInput, h1024_effective_radiator_output_w, h1024_helper_1001a350,
    h1024_limit_check_1001b030, h1024_linear_difference_1001a6d0, h1024_mass_flow_1001a760,
    h1024_mean_temperature_difference_k, h1024_optimized_return_temperature_c,
    h1024_output_ratio_check_1001aef0, vdi_radiator_heating_output_w,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct H1024HkCatalogEntry {
    pub norm_heat_output_w: f64,
    pub heating_exponent: f64,
    pub second_reference_w: f64,
    pub second_exponent_a520: f64,
    /// Script overrides are unsupported in this script-free builder.
    pub override_heating_w: f64,
    pub override_second_w: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct H1024HkEntry {
    pub reference_output_w: f64,
    pub second_reference_output_w: f64,
    pub base_output_w: f64,
    pub second_base_output_w: f64,
    pub optimized_return_c: f64,
    pub second_optimized_return_c: f64,
    pub optimized_mass_flow_kg_h: f64,
    pub second_optimized_mass_flow_kg_h: f64,
    /// a1a0 LMTD output at tagHK+0x268\[i\]: flow, optimized heating return, room.
    pub mean_temperature_difference_heating_k: f64,
    /// a1a0 LMTD output at tagHK+0x308\[i\]: second flow/return/room.
    pub mean_temperature_difference_second_k: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct H1024HkCollection {
    pub entries: Vec<H1024HkEntry>,
    pub heating_count: usize,
    pub second_count: usize,
    pub first_valid_heating: usize,
    pub first_valid_second: usize,
    /// Last processed heating exponent (original scalar tagHK+0x188).
    pub scalar_heating_exponent_last: f64,
    /// Always zero: second exponent slot is never written by the fill loop.
    pub scalar_second_exponent_last: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct H1024HkCollectionInput<'a> {
    pub mode: char,
    pub radiator_length_mm: f64,
    pub section_length_mm: f64,
    pub differential_length_mm: f64,
    pub blind_length_mm: f64,
    pub blind_output_reduction_percent: f64,
    pub flow_c: f64,
    pub return_c: f64,
    pub room_c: f64,
    pub second_flow_c: f64,
    pub second_return_c: f64,
    pub second_room_c: f64,
    pub target_heating_w: f64,
    pub target_second_w: f64,
    pub deduction_percent: f64,
    pub alternate_reference: bool,
    /// getHK fill-block counts; must match the corresponding slice lengths.
    pub heating_count: usize,
    pub second_count: usize,
    pub first_valid_heating: usize,
    pub first_valid_second: usize,
    /// Heating-row catalog entries (`heating_count` items). When `None`, the
    /// same slice also supplies the second row; `Some` allows an independently
    /// sized second series (e.g. shorter than the heating loop bound).
    pub entries: &'a [H1024HkCatalogEntry],
    pub second_entries: Option<&'a [H1024HkCatalogEntry]>,
}

/// Pure script-free collection builder. Script overrides are rejected (`None`)
/// instead of being silently ignored. The original `cb50` cross-index hazard
/// is intentionally not reproduced: it is unreachable for the installed
/// one-entry heating path and would be an out-of-bounds read at count20.
pub fn h1024_get_hk_collection(input: &H1024HkCollectionInput<'_>) -> Option<H1024HkCollection> {
    let heating_count = input.entries.len();
    let second_entries = input.second_entries.unwrap_or(input.entries);
    let second_count = second_entries.len();
    if heating_count > 20
        || second_count > 20
        || input.heating_count != heating_count
        || input.second_count != second_count
        || (heating_count == 0 && input.first_valid_heating != 0)
        || (heating_count > 0 && input.first_valid_heating >= heating_count)
        || (second_count == 0 && input.first_valid_second != 0)
        || (second_count > 0 && input.first_valid_second >= second_count)
    {
        return None;
    }
    if input
        .entries
        .iter()
        .chain(second_entries.iter())
        .any(|entry| entry.override_heating_w != 0.0 || entry.override_second_w != 0.0)
    {
        return None;
    }
    let mut entries = Vec::with_capacity(heating_count);
    for (index, entry) in input.entries.iter().enumerate() {
        let reference_output_w = h1024_helper_1001a350(crate::radiator::H1024FlowInput {
            p1: input.radiator_length_mm,
            p2: entry.norm_heat_output_w,
            p3: input.mode,
            p4: input.section_length_mm,
            p5: input.differential_length_mm,
            p6: input.blind_length_mm,
            p7: input.blind_output_reduction_percent,
        });
        let second_entry = second_entries.get(index);
        let second_reference_output_w = second_entry
            .map(|second| {
                h1024_helper_1001a350(crate::radiator::H1024FlowInput {
                    p1: input.radiator_length_mm,
                    p2: second.second_reference_w,
                    p3: input.mode,
                    p4: input.section_length_mm,
                    p5: input.differential_length_mm,
                    p6: input.blind_length_mm,
                    p7: input.blind_output_reduction_percent,
                })
            })
            .unwrap_or(0.0);
        let heating_input = |flow, return_c, room, reference, exponent| VdiRadiatorHeatingInput {
            mode: input.mode,
            norm_heat_output_w: reference,
            heating_exponent: exponent,
            length_mm: input.radiator_length_mm,
            section_length_mm: input.section_length_mm,
            differential_length_mm: input.differential_length_mm,
            blind_length_mm: input.blind_length_mm,
            blind_output_reduction_percent: input.blind_output_reduction_percent,
            flow_temperature_c: flow,
            return_temperature_c: return_c,
            room_temperature_c: room,
            deduction_percent: input.deduction_percent,
        };
        // vdi_radiator_heating_output_w expects the unscaled norm value.
        let base_output_w = vdi_radiator_heating_output_w(VdiRadiatorHeatingInput {
            norm_heat_output_w: entry.norm_heat_output_w,
            ..heating_input(
                input.flow_c,
                input.return_c,
                input.room_c,
                entry.norm_heat_output_w,
                entry.heating_exponent,
            )
        })?;
        // The second-row a520 call receives the already a350-scaled reference
        // and alternate_flag=1 (guard/9.967K reference), not the normal guard.
        let second_base_output_w = second_entry
            .map(|second| {
                h1024_effective_radiator_output_w(H1024EffectiveOutputInput {
                    flow_temperature: input.second_flow_c,
                    return_temperature: input.second_return_c,
                    room_temperature: input.second_room_c,
                    reference_output_w: second_reference_output_w,
                    exponent: second.second_exponent_a520,
                    deduction_percent: input.deduction_percent,
                    mode: input.mode,
                    alternate_flag: true,
                })
                .unwrap_or(f64::NAN)
            })
            .unwrap_or(0.0);
        // getHK always computes a940/a760 per entry; the DB8 FB7 gate is a
        // consumer decision and is not part of this collection builder.
        let optimized_return_c = h1024_optimized_return_temperature_c(H1024OptimizedReturnInput {
            target_output_w: input.target_heating_w,
            base_output_w,
            flow_temperature_c: input.flow_c,
            start_return_temperature_c: input.return_c,
            room_temperature_c: input.room_c,
            reference_output_w,
            exponent: entry.heating_exponent,
            mode: input.mode,
            deduction_percent: input.deduction_percent,
            cooling_branch: false,
            alternate_reference: false,
        });
        let optimized_mass_flow_kg_h = h1024_mass_flow_1001a760(
            input.flow_c,
            optimized_return_c,
            input.target_heating_w,
            input.mode,
            false,
        );
        let second_optimized_return_c =
            h1024_optimized_return_temperature_c(H1024OptimizedReturnInput {
                target_output_w: input.target_second_w,
                base_output_w: second_base_output_w,
                flow_temperature_c: input.second_flow_c,
                start_return_temperature_c: input.second_return_c,
                room_temperature_c: input.second_room_c,
                reference_output_w: second_reference_output_w,
                // Second a940 reads bc48 slot 1 which is never written (0),
                // distinct from the a520 exponent at slot 9.
                exponent: 0.0,
                mode: input.mode,
                deduction_percent: input.deduction_percent,
                cooling_branch: true,
                alternate_reference: input.alternate_reference,
            });
        let second_optimized_mass_flow_kg_h = if input.target_second_w != 0.0 {
            h1024_mass_flow_1001a760(
                input.second_flow_c,
                second_optimized_return_c,
                input.target_second_w,
                input.mode,
                false,
            )
        } else {
            0.0
        };
        let mean_temperature_difference_heating_k =
            h1024_mean_temperature_difference_k(input.flow_c, optimized_return_c, input.room_c)
                .unwrap_or(f64::NAN);
        let mean_temperature_difference_second_k = h1024_mean_temperature_difference_k(
            input.second_flow_c,
            second_optimized_return_c,
            input.second_room_c,
        )
        .unwrap_or(f64::NAN);
        entries.push(H1024HkEntry {
            reference_output_w,
            second_reference_output_w,
            base_output_w,
            second_base_output_w,
            optimized_return_c,
            second_optimized_return_c,
            optimized_mass_flow_kg_h,
            second_optimized_mass_flow_kg_h,
            mean_temperature_difference_heating_k,
            mean_temperature_difference_second_k,
        });
    }
    Some(H1024HkCollection {
        entries,
        heating_count: input.heating_count,
        second_count: input.second_count,
        first_valid_heating: input.first_valid_heating,
        first_valid_second: input.first_valid_second,
        scalar_heating_exponent_last: input
            .entries
            .last()
            .map(|entry| entry.heating_exponent)
            .unwrap_or(0.0),
        scalar_second_exponent_last: 0.0,
    })
}

/// Inputs of the pure index-0/scalar `hkNachrechnen` orchestrator
/// (`0x10018030`). Numeric names follow the original tagHK offsets where the
/// physical meaning has not been proven (D0, p158, p160, auxiliary fields).
#[derive(Clone, Copy, Debug)]
pub struct H1024HkNachrechnenInput<'a> {
    pub collection: &'a H1024HkCollection,
    pub target_heating_w: f64,
    pub flow_c: f64,
    pub return_c: f64,
    pub room_c: f64,
    pub mode: char,
    pub deduction_percent: f64,
    pub alternate_flag: bool,
    pub limit_flag_input: bool,
    pub d0: f64,
    pub p160: f64,
    pub p158: f64,
    pub auxiliary_enabled: bool,
    pub auxiliary_b8: f64,
    pub auxiliary_b0: f64,
    pub auxiliary_c0: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct H1024HkNachrechnenResult {
    pub base_output_w: f64,
    pub optimized_return_c: f64,
    pub mean_temperature_difference_k: f64,
    pub optimized_mass_flow_kg_h: f64,
    pub limit_ok: bool,
    pub limit_out_percent: f64,
    pub linear_difference: f64,
    pub ratio_ok: bool,
    pub ratio_out_percent: f64,
}

/// Pure `hkNachrechnen` for the single captured heating entry: uses the
/// original scalar exponent (`+0x188` = last entry), not `entries[0]`'s own
/// exponent. Order follows `0x10018030.c:36-75`:
/// limit-check → a520 → a940 → a1a0 → a760, then optional a6d0/aef0 checks.
pub fn h1024_hk_nachrechnen(
    input: &H1024HkNachrechnenInput<'_>,
) -> Option<H1024HkNachrechnenResult> {
    let entry = *input.collection.entries.first()?;
    let exponent = input.collection.scalar_heating_exponent_last;
    let (limit_ok, limit_out_percent) = h1024_limit_check_1001b030(
        input.limit_flag_input,
        input.d0,
        input.p160,
        input.target_heating_w,
    );
    let base_output_w = h1024_effective_radiator_output_w(H1024EffectiveOutputInput {
        flow_temperature: input.flow_c,
        return_temperature: input.return_c,
        room_temperature: input.room_c,
        reference_output_w: entry.reference_output_w,
        exponent,
        deduction_percent: input.deduction_percent,
        mode: input.mode,
        alternate_flag: input.alternate_flag,
    })
    .unwrap_or(f64::NAN);
    let optimized_return_c = h1024_optimized_return_temperature_c(H1024OptimizedReturnInput {
        target_output_w: input.target_heating_w,
        base_output_w,
        flow_temperature_c: input.flow_c,
        start_return_temperature_c: input.return_c,
        room_temperature_c: input.room_c,
        reference_output_w: entry.reference_output_w,
        exponent,
        mode: input.mode,
        deduction_percent: input.deduction_percent,
        cooling_branch: false,
        alternate_reference: false,
    });
    let mean_temperature_difference_k =
        h1024_mean_temperature_difference_k(input.flow_c, optimized_return_c, input.room_c)
            .unwrap_or(f64::NAN);
    let optimized_mass_flow_kg_h = h1024_mass_flow_1001a760(
        input.flow_c,
        optimized_return_c,
        input.target_heating_w,
        input.mode,
        false,
    );
    let linear_difference = if input.auxiliary_enabled {
        h1024_linear_difference_1001a6d0(input.auxiliary_b8, input.room_c, input.auxiliary_c0)
    } else {
        0.0
    };
    let local_18 = if input.auxiliary_enabled {
        linear_difference * input.auxiliary_b0
    } else {
        0.0
    };
    let mut ratio_ok = input.mode != 'E' || !input.auxiliary_enabled;
    let mut ratio_out_percent = 0.0;
    if input.mode != 'E' {
        let (ok, out) = h1024_output_ratio_check_1001aef0(H1024RatioCheckInput {
            p1: input.target_heating_w,
            p2: input.flow_c,
            p3: optimized_return_c,
            p4: input.room_c,
            p5: input.p158,
            p6: input.p160,
            p7: local_18,
            enabled: input.auxiliary_enabled,
        });
        ratio_ok = ok;
        ratio_out_percent = out;
    }
    Some(H1024HkNachrechnenResult {
        base_output_w,
        optimized_return_c,
        mean_temperature_difference_k,
        optimized_mass_flow_kg_h,
        limit_ok,
        limit_out_percent,
        linear_difference,
        ratio_ok,
        ratio_out_percent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Project;
    use crate::catalog::load_vdi_radiator_rows;
    use crate::load_project;
    use crate::radiator::{radiator_output_sum_w, recompute_radiator_chain};
    use std::path::PathBuf;

    fn testdata() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata")
    }

    fn matching_row<'a>(
        rows: &'a [crate::catalog::VdiRadiatorRow],
        radiator: &crate::model::Radiator,
    ) -> &'a crate::catalog::VdiRadiatorRow {
        rows.iter()
            .find(|row| {
                row.construction_group_code == radiator.construction_group_code
                    && row.construction_type_code == radiator.construction_type_code
                    && row.height_mm == radiator.height_mm
                    && row.thickness_mm == radiator.thickness_mm
            })
            .unwrap()
    }

    #[test]
    fn script_free_collection_matches_single_radiator_chain_for_all_64_hkd() {
        let root = testdata();
        let rows = load_vdi_radiator_rows(&root.join("vdi-catalog-sample.db3")).unwrap();
        let mut checked = 0usize;
        let mut optimized_checked = 0usize;
        for sample in 1..=5 {
            let project: Project =
                load_project(root.join(format!("sample{sample}/ddb8.db3"))).unwrap();
            for radiator in &project.radiators {
                let index = radiator.room_index.unwrap();
                let room = &project.rooms[index];
                let row = matching_row(&rows, radiator);
                let total = radiator_output_sum_w(&project, index);
                let chain = recompute_radiator_chain(row, radiator, room, total).unwrap();
                assert!(total > 0.0, "{}", radiator.key);
                let target = room.heating_load_w * radiator.output_w / total;
                let entry = H1024HkCatalogEntry {
                    norm_heat_output_w: row.norm_heat_output_w,
                    heating_exponent: row.heating_exponent,
                    second_reference_w: 0.0,
                    second_exponent_a520: 0.0,
                    override_heating_w: 0.0,
                    override_second_w: 0.0,
                };
                let collection = h1024_get_hk_collection(&H1024HkCollectionInput {
                    mode: row.mode,
                    radiator_length_mm: radiator.length_mm,
                    section_length_mm: row.section_length_mm,
                    differential_length_mm: row.differential_length_mm,
                    blind_length_mm: row.blind_length_mm,
                    blind_output_reduction_percent: row.blind_output_reduction_percent,
                    flow_c: room.supply_temperature_c,
                    return_c: room.return_temperature_c,
                    room_c: room.indoor_temperature_c,
                    second_flow_c: 0.0,
                    second_return_c: 0.0,
                    second_room_c: 0.0,
                    target_heating_w: target,
                    target_second_w: 0.0,
                    deduction_percent: 0.0,
                    alternate_reference: false,
                    heating_count: 1,
                    second_count: 1,
                    first_valid_heating: 0,
                    first_valid_second: 0,
                    entries: &[entry],
                    second_entries: None,
                })
                .unwrap();
                assert_eq!(collection.entries.len(), 1);
                assert_eq!(collection.heating_count, 1);
                assert_eq!(collection.second_count, 1);
                assert_eq!(collection.first_valid_heating, 0);
                assert_eq!(
                    collection.scalar_heating_exponent_last,
                    row.heating_exponent
                );
                assert_eq!(collection.scalar_second_exponent_last, 0.0);
                let item = collection.entries[0];
                assert_eq!(item.reference_output_w, chain.reference_output_w);
                assert_eq!(item.base_output_w, chain.base_output_w);
                assert_eq!(item.second_reference_output_w, 0.0);
                assert_eq!(item.second_base_output_w, 0.0);
                assert_eq!(item.second_optimized_return_c, 2.0);
                assert_eq!(item.second_optimized_mass_flow_kg_h, 0.0);
                let expected_heating_lmtd = h1024_mean_temperature_difference_k(
                    room.supply_temperature_c,
                    item.optimized_return_c,
                    room.indoor_temperature_c,
                )
                .unwrap();
                assert_eq!(
                    item.mean_temperature_difference_heating_k.to_bits(),
                    expected_heating_lmtd.to_bits()
                );
                let expected_second_lmtd =
                    h1024_mean_temperature_difference_k(0.0, item.second_optimized_return_c, 0.0)
                        .unwrap();
                assert_eq!(
                    item.mean_temperature_difference_second_k.to_bits(),
                    expected_second_lmtd.to_bits()
                );
                if let Some(optimized) = chain.optimized {
                    assert_eq!(
                        item.optimized_return_c,
                        optimized.compared_return_temperature_c
                    );
                    assert_eq!(item.optimized_mass_flow_kg_h, optimized.mass_flow_kg_h);
                    optimized_checked += 1;
                } else {
                    // getHK computes a940/a760 even when DB8's FB7 gate is off.
                    assert!(item.optimized_return_c.is_finite());
                    assert!(item.optimized_mass_flow_kg_h.is_finite());
                }
                let hk = h1024_hk_nachrechnen(&H1024HkNachrechnenInput {
                    collection: &collection,
                    target_heating_w: target,
                    flow_c: room.supply_temperature_c,
                    return_c: room.return_temperature_c,
                    room_c: room.indoor_temperature_c,
                    mode: row.mode,
                    deduction_percent: 0.0,
                    alternate_flag: false,
                    limit_flag_input: false,
                    d0: 0.0,
                    p160: 0.0,
                    p158: 0.0,
                    auxiliary_enabled: false,
                    auxiliary_b8: 0.0,
                    auxiliary_b0: 0.0,
                    auxiliary_c0: 0.0,
                })
                .unwrap();
                assert_eq!(hk.base_output_w, radiator.output_w);
                assert_eq!(hk.base_output_w, chain.base_output_w);
                assert!(!hk.limit_ok);
                assert_eq!(hk.limit_out_percent, 0.0);
                assert_eq!(hk.linear_difference, 0.0);
                assert_eq!(hk.ratio_out_percent, 0.0);
                assert_eq!(item.optimized_return_c, hk.optimized_return_c);
                assert_eq!(item.optimized_mass_flow_kg_h, hk.optimized_mass_flow_kg_h);
                if let Some(optimized) = chain.optimized {
                    assert_eq!(
                        hk.optimized_return_c,
                        optimized.compared_return_temperature_c
                    );
                    assert_eq!(hk.optimized_mass_flow_kg_h, optimized.mass_flow_kg_h);
                    assert_eq!(
                        hk.mean_temperature_difference_k.to_bits(),
                        item.mean_temperature_difference_heating_k.to_bits()
                    );
                }
                checked += 1;
            }
        }
        assert_eq!(checked, 64);
        assert_eq!(optimized_checked, 60);
    }

    #[test]
    fn multi_entry_collection_keeps_scalar_last_exponent_and_rejects_overrides() {
        let entries = [
            H1024HkCatalogEntry {
                norm_heat_output_w: 1000.0,
                heating_exponent: 1.30,
                second_reference_w: 400.0,
                second_exponent_a520: 1.10,
                override_heating_w: 0.0,
                override_second_w: 0.0,
            },
            H1024HkCatalogEntry {
                norm_heat_output_w: 800.0,
                heating_exponent: 1.25,
                second_reference_w: 300.0,
                second_exponent_a520: 1.05,
                override_heating_w: 0.0,
                override_second_w: 0.0,
            },
            H1024HkCatalogEntry {
                norm_heat_output_w: 600.0,
                heating_exponent: 1.20,
                second_reference_w: 200.0,
                second_exponent_a520: 1.00,
                override_heating_w: 0.0,
                override_second_w: 0.0,
            },
        ];
        let input = H1024HkCollectionInput {
            mode: 'M',
            radiator_length_mm: 1000.0,
            section_length_mm: 50.0,
            differential_length_mm: 40.0,
            blind_length_mm: 0.0,
            blind_output_reduction_percent: 0.0,
            flow_c: 75.0,
            return_c: 65.0,
            room_c: 20.0,
            second_flow_c: 55.0,
            second_return_c: 45.0,
            second_room_c: 20.0,
            target_heating_w: 5000.0,
            target_second_w: 2000.0,
            deduction_percent: 0.0,
            alternate_reference: false,
            heating_count: 3,
            second_count: 2,
            first_valid_heating: 1,
            first_valid_second: 0,
            entries: &entries,
            second_entries: Some(&entries[..2]),
        };
        let collection = h1024_get_hk_collection(&input).unwrap();
        assert_eq!(collection.entries.len(), 3);
        assert_eq!(collection.heating_count, 3);
        assert_eq!(collection.second_count, 2);
        assert_eq!(collection.first_valid_heating, 1);
        assert_eq!(collection.first_valid_second, 0);
        assert_eq!(collection.scalar_heating_exponent_last, 1.20);
        assert_ne!(
            collection.scalar_heating_exponent_last,
            entries[0].heating_exponent
        );
        assert_eq!(collection.scalar_second_exponent_last, 0.0);
        assert!(
            collection.entries[0].reference_output_w > collection.entries[1].reference_output_w
        );
        assert!(
            collection.entries[1].reference_output_w > collection.entries[2].reference_output_w
        );
        assert!(collection.entries[0].second_reference_output_w > 0.0);
        assert_eq!(collection.entries[1].second_reference_output_w, 288.0);
        assert_eq!(collection.entries[0].second_base_output_w, 0.0);
        assert_eq!(collection.entries[0].second_optimized_return_c, 45.0);
        // The third heating row has no second catalog slot: bc48[2] is zero.
        assert_eq!(collection.entries[2].second_reference_output_w, 0.0);
        assert_eq!(collection.entries[2].second_base_output_w, 0.0);
        assert_eq!(collection.entries[2].second_optimized_return_c, 45.0);
        assert_eq!(collection.entries[2].second_optimized_mass_flow_kg_h, 171.8);
        assert_eq!(
            collection.entries[2].mean_temperature_difference_second_k,
            29.72
        );
        let hot_second = H1024HkCollectionInput {
            second_flow_c: 45.0,
            second_return_c: 60.0,
            second_room_c: 70.0,
            target_second_w: 500.0,
            ..input
        };
        let hot_collection = h1024_get_hk_collection(&hot_second).unwrap();
        // Hot second-row temps make the alternate a520 guard succeed. The
        // a520 exponent differs per row (1.10/1.05/1.20): base outputs are
        //663/485/0 (index2 has no second catalog slot). The second a940
        // uses exponent0, so all three return the start60 rather than the
        //1.10-exponent discriminator68.1, and the same a760 mass28.6.
        for (index, expected_base) in [(0usize, 663.0), (1usize, 485.0), (2usize, 0.0)] {
            let item = &hot_collection.entries[index];
            assert_eq!(item.second_base_output_w, expected_base);
            assert_eq!(item.second_optimized_return_c, 60.0);
            assert_eq!(item.second_optimized_mass_flow_kg_h, 28.6);
        }
        assert_eq!(hot_collection.entries[0].second_reference_output_w, 384.0);
        assert_eq!(hot_collection.entries[1].second_reference_output_w, 288.0);
        assert_eq!(hot_collection.entries[2].second_reference_output_w, 0.0);
        assert!(collection.entries[0].optimized_return_c.is_finite());
        assert!(collection.entries[0].optimized_mass_flow_kg_h.is_finite());
        assert!(
            collection.entries[0]
                .mean_temperature_difference_heating_k
                .is_finite()
        );
        assert!(
            collection.entries[0]
                .mean_temperature_difference_second_k
                .is_finite()
        );
        let active_input = H1024HkNachrechnenInput {
            collection: &collection,
            target_heating_w: 5000.0,
            flow_c: 75.0,
            return_c: 65.0,
            room_c: 20.0,
            mode: 'M',
            deduction_percent: 0.0,
            alternate_flag: false,
            limit_flag_input: true,
            d0: 100.0,
            p160: 200.0,
            p158: 100.0,
            auxiliary_enabled: true,
            auxiliary_b8: 10.0,
            auxiliary_b0: 5.0,
            auxiliary_c0: 10.0,
        };
        let active_hk = h1024_hk_nachrechnen(&active_input).unwrap();
        assert!(active_hk.limit_ok);
        assert_eq!(active_hk.limit_out_percent, 200.0);
        assert_eq!(active_hk.linear_difference, 13.0);
        let expected_ratio = h1024_output_ratio_check_1001aef0(H1024RatioCheckInput {
            p1: 5000.0,
            p2: 75.0,
            p3: active_hk.optimized_return_c,
            p4: 20.0,
            p5: 100.0,
            p6: 200.0,
            p7: active_hk.linear_difference * 5.0,
            enabled: true,
        });
        assert_eq!(
            (active_hk.ratio_ok, active_hk.ratio_out_percent),
            expected_ratio
        );
        let mode_e_aux = h1024_hk_nachrechnen(&H1024HkNachrechnenInput {
            mode: 'E',
            ..active_input
        })
        .unwrap();
        assert!(!mode_e_aux.ratio_ok);
        assert_eq!(mode_e_aux.ratio_out_percent, 0.0);
        let mode_e_no_aux = h1024_hk_nachrechnen(&H1024HkNachrechnenInput {
            mode: 'E',
            auxiliary_enabled: false,
            ..active_input
        })
        .unwrap();
        assert!(mode_e_no_aux.ratio_ok);
        assert_eq!(mode_e_no_aux.ratio_out_percent, 0.0);

        let mut override_entry = entries[0];
        override_entry.override_heating_w = 1234.0;
        let override_input = H1024HkCollectionInput {
            entries: std::slice::from_ref(&override_entry),
            second_entries: None,
            heating_count: 1,
            second_count: 1,
            first_valid_heating: 0,
            first_valid_second: 0,
            ..input
        };
        assert!(h1024_get_hk_collection(&override_input).is_none());
        let mut second_override_entries = entries;
        second_override_entries[1].override_second_w = 77.0;
        let second_override_input = H1024HkCollectionInput {
            second_entries: Some(&second_override_entries[..2]),
            ..input
        };
        assert!(h1024_get_hk_collection(&second_override_input).is_none());
        let mut tail_override_entries = entries;
        tail_override_entries[2].override_second_w = 77.0;
        let tail_override_input = H1024HkCollectionInput {
            entries: &entries[..2],
            second_entries: Some(&tail_override_entries),
            heating_count: 2,
            second_count: 3,
            ..input
        };
        assert!(h1024_get_hk_collection(&tail_override_input).is_none());
        let invalid_counts = H1024HkCollectionInput {
            heating_count: 4,
            ..input
        };
        assert!(h1024_get_hk_collection(&invalid_counts).is_none());
        let invalid_valid = H1024HkCollectionInput {
            first_valid_second: 3,
            ..input
        };
        assert!(h1024_get_hk_collection(&invalid_valid).is_none());
        let invalid_valid_heating = H1024HkCollectionInput {
            first_valid_heating: 3,
            ..input
        };
        assert!(h1024_get_hk_collection(&invalid_valid_heating).is_none());
        let unequal_row_counts = H1024HkCollectionInput {
            second_count: 3,
            ..input
        };
        assert!(h1024_get_hk_collection(&unequal_row_counts).is_none());
        let too_short_second_slice = H1024HkCollectionInput {
            second_entries: Some(&entries[..1]),
            ..input
        };
        assert!(h1024_get_hk_collection(&too_short_second_slice).is_none());
        let empty_second_input = H1024HkCollectionInput {
            second_entries: Some(&[]),
            second_count: 0,
            first_valid_second: 0,
            ..input
        };
        let empty_second = h1024_get_hk_collection(&empty_second_input).unwrap();
        assert_eq!(empty_second.entries.len(), 3);
        assert_eq!(empty_second.second_count, 0);
        for item in &empty_second.entries {
            assert_eq!(item.second_reference_output_w, 0.0);
            assert_eq!(item.second_base_output_w, 0.0);
            assert_eq!(item.second_optimized_return_c, 45.0);
            assert_eq!(item.second_optimized_mass_flow_kg_h, 171.8);
        }
        let longer_second = [entries[0]; 4];
        let longer_second_input = H1024HkCollectionInput {
            second_entries: Some(&longer_second),
            second_count: 4,
            ..input
        };
        let longer_second_collection = h1024_get_hk_collection(&longer_second_input).unwrap();
        assert_eq!(longer_second_collection.entries.len(), 3);
        assert_eq!(longer_second_collection.second_count, 4);
        let max_entries = [entries[0]; 20];
        let max_input = H1024HkCollectionInput {
            entries: &max_entries,
            second_entries: None,
            heating_count: 20,
            second_count: 20,
            first_valid_heating: 0,
            first_valid_second: 0,
            ..input
        };
        assert_eq!(
            h1024_get_hk_collection(&max_input).unwrap().entries.len(),
            20
        );
        let too_many_entries = [entries[0]; 21];
        let too_many_input = H1024HkCollectionInput {
            entries: &too_many_entries,
            second_entries: None,
            heating_count: 21,
            second_count: 21,
            first_valid_heating: 0,
            first_valid_second: 0,
            ..input
        };
        assert!(h1024_get_hk_collection(&too_many_input).is_none());
        let empty = H1024HkCollectionInput {
            entries: &[],
            second_entries: None,
            heating_count: 0,
            second_count: 0,
            first_valid_heating: 0,
            first_valid_second: 0,
            ..input
        };
        let empty_collection = h1024_get_hk_collection(&empty).unwrap();
        assert!(empty_collection.entries.is_empty());
        assert_eq!(empty_collection.heating_count, 0);
        assert_eq!(empty_collection.scalar_heating_exponent_last, 0.0);
    }
}
