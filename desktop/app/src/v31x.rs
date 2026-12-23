//! Pure rebuild of the runtime `SetListeV31X` list and the strict
//! `holeVent` first-row predicate from task-40.
//!
//! The V31X list is not persisted in DB8STA; it is derived from the V31D rows
//! of one 11-byte head group. This module loads those rows read-only,
//! reproduces the wildcard scan plus buffer/counter quirks, and applies the
//! strict holeVent comparison. Encoding of the filter bytes is raw (the
//! catalog mixes Windows-1252-style bytes), so equality is byte-exact.

use crate::flow_controller::holevent_tag_keys;
use anyhow::{Context, Result, ensure};

use std::collections::BTreeMap;
use std::path::Path;

const FILTER_OFFSETS: [usize; 8] = [0xf9, 0x15e, 0x1c3, 0x228, 0x28d, 0x357, 0x3bc, 0x94];
const FILTER_WIDTH: usize = 101;

/// One V31D catalog row: 22 visible key bytes and the eight raw filter byte
/// strings in comparison order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct V31dRow {
    pub key: String,
    pub filters: [Vec<u8>; 8],
}

impl V31dRow {
    /// Lossy display of one filter field (for reports only; comparisons use
    /// the raw bytes).
    pub fn filter_lossy(&self, index: usize) -> String {
        String::from_utf8_lossy(&self.filters[index]).into_owned()
    }
}

fn read_filter(data: &[u8], offset: usize) -> Result<Vec<u8>> {
    let slice = data
        .get(offset..offset + FILTER_WIDTH)
        .with_context(|| format!("V31D DATEN too short for filter at {offset:#x}"))?;
    let end = slice
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(slice.len());
    Ok(slice[..end].to_vec())
}

/// Load all V31D rows under the 15-byte key prefix `"V31D"+head11` in KEY
/// order, with the eight raw filter strings. Opens the database read-only.
pub fn load_v31d_rows_for_head(sta_path: &Path, head11: &str) -> Result<Vec<V31dRow>> {
    ensure!(
        head11.len() == 11 && head11.bytes().all(|byte| byte.is_ascii_alphanumeric()),
        "V31D head must be 11 ASCII alphanumeric bytes"
    );
    let prefix15 = format!("V31D{head11}");
    let connection = crate::db::open_readonly(sta_path)
        .with_context(|| format!("could not open {} read-only", sta_path.display()))?;
    let mut statement = connection
        .prepare("SELECT KEY, DATEN FROM \"V31D\" WHERE substr(KEY,1,15)=?1 ORDER BY KEY")
        .context("could not prepare V31D head query")?;
    let mut rows = statement
        .query([prefix15.as_str()])
        .context("could not query V31D head rows")?;
    let mut result = Vec::new();
    while let Some(row) = rows.next().context("could not read V31D row")? {
        let db_key: String = row.get(0).context("V31D.KEY is not text")?;
        let data: Vec<u8> = row.get(1).context("V31D.DATEN is not a blob")?;
        let visible = db_key.trim_end_matches('\0');
        ensure!(
            visible.len() >= 22 && visible.is_char_boundary(22),
            "V31D key {db_key:?} has fewer than 22 visible bytes"
        );
        let key = visible[..22].to_string();
        ensure!(
            key.starts_with(&prefix15),
            "V31D key {key} does not match requested head {prefix15}"
        );
        let mut filters: [Vec<u8>; 8] = std::array::from_fn(|_| Vec::new());
        for (index, offset) in FILTER_OFFSETS.iter().enumerate() {
            filters[index] =
                read_filter(&data, *offset).with_context(|| format!("V31D row {key}"))?;
        }
        result.push(V31dRow { key, filters });
    }
    Ok(result)
}

fn parse3(bytes: &[u8]) -> usize {
    let mut value = 0usize;
    for byte in bytes {
        value = value * 10 + usize::from(byte.saturating_sub(b'0'));
    }
    value
}

fn format3(value: usize) -> String {
    format!("{value:03}")
}

/// Faithful rebuild of `SetListeV31X` for one 11-byte head. `rows` are all
/// V31D rows under `"V31D"+head11` in KEY order. The returned map is keyed by
/// the 46-byte V31X key and stores the actual buffered filter tuple, which
/// can differ from the source row's fields due to wildcard/buffer quirks.
pub fn build_v31x_entries(head11: &str, rows: &[V31dRow]) -> BTreeMap<String, [Vec<u8>; 8]> {
    let prefix15 = format!("V31X{head11}");
    let mut entries: BTreeMap<String, [Vec<u8>; 8]> = BTreeMap::new();
    let mut sorted: Vec<&V31dRow> = rows
        .iter()
        .filter(|row| row.key.starts_with(&format!("V31D{head11}")))
        .collect();
    sorted.sort_by(|left, right| left.key.cmp(&right.key));
    for row in sorted {
        let f = &row.filters;
        let mut c = [0usize; 8];
        let mut buf: Option<[Vec<u8>; 8]> = None;
        // Alle Schlüssel beginnen mit `prefix15`, siehe `key` weiter unten.
        matching_entry(&entries, f, &mut c, &mut buf);
        let mut buf = buf.unwrap_or_else(|| std::array::from_fn(|_| Vec::new()));
        let mut key = prefix15.clone();
        merge_entry(&entries, f, c, &mut buf, &mut key);
        let tail7 = &row.key.as_bytes()[15..22];
        let tail = std::str::from_utf8(tail7).expect("V31D keys are ASCII");
        let final_key = format!("{}{tail}", &key[..39]);
        entries.insert(final_key, buf);
    }
    entries
}

fn matching_entry(
    entries: &BTreeMap<String, [Vec<u8>; 8]>,
    f: &[Vec<u8>; 8],
    c: &mut [usize; 8],
    buf: &mut Option<[Vec<u8>; 8]>,
) {
    for (entry_key, entry_filters) in entries.iter() {
        *buf = Some(entry_filters.clone());
        let mut matched = true;
        for index in 0..8 {
            let same_or_wild = entry_filters[index].is_empty()
                || f[index].is_empty()
                || entry_filters[index] == f[index];
            if same_or_wild {
                let start = 15 + 3 * index;
                c[index] = parse3(&entry_key.as_bytes()[start..start + 3]);
            } else {
                matched = false;
                break;
            }
        }
        if matched {
            break;
        }
    }
}

fn merge_entry(
    entries: &BTreeMap<String, [Vec<u8>; 8]>,
    f: &[Vec<u8>; 8],
    mut c: [usize; 8],
    buf: &mut [Vec<u8>; 8],
    key: &mut String,
) {
    for index in 0..8 {
        if !f[index].is_empty() && c[index] == 0 {
            if let Some((last_key, _)) = entries
                .iter()
                .rev()
                .find(|(entry_key, _)| entry_key.starts_with(&*key))
            {
                let start = 15 + 3 * index;
                c[index] = parse3(&last_key.as_bytes()[start..start + 3]);
            }
            c[index] += 1;
            buf[index] = f[index].clone();
            c[index + 1..8].fill(0);
        } else if f[index].is_empty() && c[index] == 0 {
            buf[index].clear();
        }
        key.push_str(&format3(c[index]));
    }
}

/// Result of the strict `holeVent` first-row predicate for a tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum V31xTagSelection {
    Selected {
        v31x_key: String,
        filters: [Vec<u8>; 8],
        row: Box<V31dRow>,
    },
    MissingV31xKey {
        v31x_key: String,
    },
    NoStrictMatch {
        v31x_key: String,
        filters: [Vec<u8>; 8],
    },
}

/// Pure `holeVent` (param_1=1, param_7=1) selection from a tag header and the
/// V31D rows of that head. Rebuilds the runtime V31X list, looks up the tag's
/// 46-byte V31X key, then picks the first V31D row under the 19-byte prefix
/// whose eight raw filter fields equal the stored tuple strictly (both empty
/// or byte-equal). The V44D family is `"V44D"+row.key[4:22]`.
pub fn select_v31d_row_for_tag(tag: &[u8], rows: &[V31dRow]) -> Option<V31xTagSelection> {
    let keys = holevent_tag_keys(tag)?;
    let head11 = std::str::from_utf8(&tag[2..13]).ok()?;
    let entries = build_v31x_entries(head11, rows);
    let Some(filters) = entries.get(&keys.v31x_key) else {
        return Some(V31xTagSelection::MissingV31xKey {
            v31x_key: keys.v31x_key,
        });
    };
    let prefix19 = format!("V31D{}", std::str::from_utf8(&tag[2..17]).ok()?);
    let mut candidates: Vec<&V31dRow> = rows
        .iter()
        .filter(|row| row.key.starts_with(&prefix19) && row.key.len() >= 22)
        .collect();
    candidates.sort_by(|left, right| left.key.cmp(&right.key));
    if let Some(row) = candidates
        .into_iter()
        .find(|row| row.filters == *filters)
        .cloned()
    {
        Some(V31xTagSelection::Selected {
            v31x_key: keys.v31x_key,
            filters: filters.clone(),
            row: Box::new(row),
        })
    } else {
        Some(V31xTagSelection::NoStrictMatch {
            v31x_key: keys.v31x_key,
            filters: filters.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stamm;

    const STA: &str = "db8sta.db3";

    /// Schlüssel der gewählten V31D-Zeile, `None` ohne Auswahl.
    fn selected_key(outcome: &V31xTagSelection) -> Option<&str> {
        match outcome {
            V31xTagSelection::Selected { row, .. } => Some(&row.key),
            _ => None,
        }
    }

    fn row(key: &str, fields: [&[u8]; 8]) -> V31dRow {
        V31dRow {
            key: key.to_string(),
            filters: std::array::from_fn(|index| fields[index].to_vec()),
        }
    }

    #[test]
    fn wildcard_scan_keeps_the_buffered_filters_and_counter_quirks() {
        let head = "SYN11A00100";
        let rows = vec![
            row(
                "V31DSYN11A001000015001",
                [b"A", b"B", b"C", b"D", b"", b"F", b"G", b"H"],
            ),
            row(
                "V31DSYN11A001000015002",
                [b"A", b"B", b"", b"D", b"", b"F", b"G", b"H"],
            ),
        ];
        let entries = build_v31x_entries(head, &rows);
        assert_eq!(entries.len(), 2);
        let group = "001001001001000001001001";
        let v31x_key = format!("V31XSYN11A00100{group}0015002");
        let entry = &entries[&v31x_key];
        // Row 002 has an empty field3, but the loaded entry's "C" is kept in
        // the buffer because c3!=0 (no clear branch) -> the stored tuple is
        // not the source row's tuple.
        assert_eq!(entry[2], b"C");
        assert!(rows[1].filters[2].is_empty());
        let suffix = b"SYN11A001000015002";
        let mut tag = vec![0u8, 1];
        tag.extend_from_slice(suffix);
        tag.extend_from_slice(group.as_bytes());
        tag.extend_from_slice(b"002");
        tag.push(0);
        let selected = select_v31d_row_for_tag(&tag, &rows).unwrap();
        // The stored tuple has field3="C", so strict matching selects row 001
        // (the only row with "C"), not row 002.
        assert_eq!(selected_key(&selected), Some("V31DSYN11A001000015001"));
        assert_eq!(entry.len(), 8);
    }

    #[test]
    fn samples_and_shadowing_match_task40_when_installed_db_is_present() {
        let Some(path) = stamm(STA) else { return };
        let path = path.as_path();
        let rows = load_v31d_rows_for_head(path, "DAN11A00100").unwrap();
        assert!(!rows.is_empty());
        let hkd: Vec<u8> = [
            &[0u8, 1][..],
            b"DAN11A001000015001",
            b"001000000001000001001001",
            b"001",
            &[0u8][..],
        ]
        .concat();
        assert_eq!(
            selected_key(&select_v31d_row_for_tag(&hkd, &rows).unwrap()),
            Some("V31DDAN11A001000015001")
        );
        let p3_rows = load_v31d_rows_for_head(path, "DAN23J00100").unwrap();
        let p3_entries = build_v31x_entries("DAN23J00100", &p3_rows);
        let p3_key = p3_entries
            .keys()
            .find(|key| key.ends_with("0015002"))
            .expect("row 002 V31X key");
        let p3_group = &p3_key[15..39];
        let mut tag002 = vec![0u8, 1];
        tag002.extend_from_slice(b"DAN23J001000015002");
        tag002.extend_from_slice(p3_group.as_bytes());
        tag002.extend_from_slice(b"002");
        tag002.push(0);
        assert_eq!(
            selected_key(&select_v31d_row_for_tag(&tag002, &p3_rows).unwrap()),
            Some("V31DDAN23J001000015001")
        );
        let no_match_rows = load_v31d_rows_for_head(path, "DAN11A00100").unwrap();
        let no_match_entries = build_v31x_entries("DAN11A00100", &no_match_rows);
        let no_match_key = no_match_entries
            .keys()
            .find(|key| key.ends_with("0020007"))
            .expect("row 007 V31X key");
        let no_match_group = &no_match_key[15..39];
        let mut tag = vec![0u8, 1];
        tag.extend_from_slice(b"DAN11A001000020007");
        tag.extend_from_slice(no_match_group.as_bytes());
        tag.extend_from_slice(b"007");
        tag.push(0);
        let outcome = select_v31d_row_for_tag(&tag, &no_match_rows).unwrap();
        assert!(
            matches!(outcome, V31xTagSelection::NoStrictMatch { .. }),
            "{outcome:?}"
        );
        assert_eq!(selected_key(&outcome), None);
        // DB-wide task-40 counter-checks: 2854 rebuilt entries, 179 whose
        // stored filters differ from their source row, 60 row-derived tags
        // with no strict match and 247 shadowed first rows.
        let connection = crate::db::open_readonly(path).unwrap();
        let mut statement = connection
            .prepare("SELECT DISTINCT substr(KEY,1,15) FROM V31D ORDER BY 1")
            .unwrap();
        let heads: Vec<String> = statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(|value| value.unwrap())
            .collect();
        assert_eq!(heads.len(), 306);
        let mut total_entries = 0usize;
        let mut mismatched_entries = 0usize;
        let mut no_strict = 0usize;
        let mut shadowed = 0usize;
        for prefix15 in &heads {
            let head11 = &prefix15[4..15];
            let rows = load_v31d_rows_for_head(path, head11).unwrap();
            let entries = build_v31x_entries(head11, &rows);
            total_entries += entries.len();
            for (entry_key, entry_filters) in &entries {
                let tail7 = &entry_key[39..46];
                if let Some(row) = rows.iter().find(|row| row.key.ends_with(tail7))
                    && &row.filters != entry_filters
                {
                    mismatched_entries += 1;
                }
            }
            for row in &rows {
                let tail7 = &row.key[15..22];
                let entry = entries.keys().find(|key| key.ends_with(tail7));
                let entry_key = entry.expect("Eintrag je Zeile");
                let mut tag = vec![0u8, 1];
                tag.extend_from_slice(&row.key.as_bytes()[4..22]);
                tag.extend_from_slice(&entry_key.as_bytes()[15..39]);
                tag.extend_from_slice(b"001");
                tag.push(0);
                let outcome = select_v31d_row_for_tag(&tag, &rows).unwrap();
                match selected_key(&outcome) {
                    Some(selected) => shadowed += usize::from(selected != row.key),
                    None => {
                        assert!(
                            matches!(outcome, V31xTagSelection::NoStrictMatch { .. }),
                            "row-derived tag key missing for {}",
                            row.key
                        );
                        no_strict += 1;
                    }
                }
            }
        }
        assert_eq!(total_entries, 2854);
        assert_eq!(mismatched_entries, 179);
        assert_eq!(no_strict, 60);
        assert_eq!(shadowed, 247);
    }
}
