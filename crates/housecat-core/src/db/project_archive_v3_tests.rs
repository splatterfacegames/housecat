//! Invariant tests for the format-3 archive codec (packet L14-05): manifest
//! and row codecs, member path rules, the portable collision comparison and
//! every explicit ceiling. Behavioural tests (backup, restore, admission,
//! recovery) live in `services::archive_tests`.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use tempfile::tempdir;
use uuid::Uuid;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

use super::*;
use crate::db::schema::declared_schema;

fn uuid(n: u128) -> Uuid {
    Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0000 | n)
}

fn digest(bytes: &[u8]) -> String {
    crate::db::archive_store::sha256_hex(bytes)
}

/// A manifest with the given tables and assets already inventoried.
fn manifest_for(project_id: Uuid, tables: &[(&str, &[u8])], assets: &[AssetInventory]) -> Manifest {
    Manifest {
        format: ARCHIVE_FORMAT,
        archive_kind: "project".into(),
        project_id,
        snapshot_id: uuid(0x99),
        created_at: "2026-09-09T00:00:00.000Z".into(),
        source_database_schema: 11,
        dispatch_lineage: DispatchLineage { installed_schema: 9 },
        tables: tables
            .iter()
            .map(|(name, bytes)| TableInventory {
                name: (*name).into(),
                member: format!("{name}.json"),
                rows: decode_table_member(name, bytes, &ARCHIVE_LIMITS).map(|r| r.len() as u64).unwrap_or(0),
                bytes: bytes.len() as u64,
                sha256: digest(bytes),
            })
            .collect(),
        assets: assets.to_vec(),
        projections: vec![],
    }
}

/// Every logical table, empty, plus one `projects` row for `project_id`.
fn minimal_tables(project_id: Uuid) -> Vec<(String, Vec<u8>)> {
    TABLE_ORDER
        .iter()
        .map(|name| {
            let rows: Vec<Row> = if *name == "projects" {
                let codec = table_codec(name).unwrap();
                let mut row = Row::new();
                for column in codec.columns {
                    let value = match column.name {
                        "id" => Value::Text(project_id.to_string()),
                        "name" => Value::Text("P".into()),
                        "source_lang" => Value::Text("ja".into()),
                        "target_lang" => Value::Text("en".into()),
                        "created_at" | "modified_at" => Value::Text("2026-09-09T00:00:00Z".into()),
                        "path" => Value::Text("/p".into()),
                        "settings" => Value::Text("{}".into()),
                        "stats" => Value::Text("{}".into()),
                        _ => Value::Null,
                    };
                    row.insert(column.name.to_string(), value);
                }
                vec![row]
            } else {
                vec![]
            };
            ((*name).to_string(), encode_table_member(name, &rows).unwrap())
        })
        .collect()
}

fn write_raw_zip(path: &Path, members: &[(String, Vec<u8>)]) {
    // Hand-built stored ZIP: unlike the zip crate's writer this admits
    // duplicate names, which is exactly what a hostile archive can carry.
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, bytes) in members {
        let offset = out.len() as u32;
        let crc = crc32(bytes);
        let name_bytes = name.as_bytes();
        out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04, 20, 0, 0x00, 0x08, 0, 0, 0, 0, 0, 0]);
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(bytes);
        central.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02, 20, 0, 20, 0, 0x00, 0x08, 0, 0, 0, 0, 0, 0]);
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        central.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }
    let central_offset = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0]);
    out.extend_from_slice(&(members.len() as u16).to_le_bytes());
    out.extend_from_slice(&(members.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    std::fs::write(path, out).unwrap();
}

/// A complete, valid, minimal archive written through the real writer.
fn valid_archive(dir: &Path) -> (std::path::PathBuf, Uuid) {
    let project_id = uuid(1);
    let tables = minimal_tables(project_id);
    let refs: Vec<(&str, &[u8])> = tables.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    let manifest = manifest_for(project_id, &refs, &[]);
    let path = dir.join("valid.housecat");
    write_archive(&path, &manifest, &tables, &[], &ARCHIVE_LIMITS).unwrap();
    (path, project_id)
}

/// Rebuild an archive after editing its members; when `refresh` is set the
/// manifest's table digests/sizes/counts are recomputed so the tamper hits
/// the rule under test rather than the digest check.
fn tamper(source: &Path, destination: &Path, refresh: bool, edit: impl FnOnce(&mut Vec<(String, Vec<u8>)>)) {
    let mut members = raw_members(source);
    edit(&mut members);
    if refresh {
        let index = members.iter().position(|(n, _)| n == MANIFEST_MEMBER).unwrap();
        let mut manifest: serde_json::Value = serde_json::from_slice(&members[index].1).unwrap();
        for entry in manifest["tables"].as_array_mut().unwrap() {
            let member = entry["member"].as_str().unwrap().to_string();
            if let Some((_, bytes)) = members.iter().find(|(n, _)| *n == member) {
                let rows = serde_json::from_slice::<serde_json::Value>(bytes)
                    .ok()
                    .and_then(|v| v["rows"].as_array().map(|r| r.len()))
                    .unwrap_or(0);
                entry["rows"] = serde_json::json!(rows);
                entry["bytes"] = serde_json::json!(bytes.len());
                entry["sha256"] = serde_json::json!(digest(bytes));
            }
        }
        members[index].1 = serde_json::to_vec(&manifest).unwrap();
    }
    write_raw_zip(destination, &members);
}

fn raw_members(path: &Path) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut out = Vec::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).unwrap();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
        out.push((entry.name().to_string(), bytes));
    }
    out
}

fn set_member(members: &mut [(String, Vec<u8>)], name: &str, bytes: Vec<u8>) {
    members.iter_mut().find(|(n, _)| n == name).unwrap().1 = bytes;
}

fn segments_member_with(row: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "name": "segments", "rows": [row] })).unwrap()
}

fn segment_row(target: &str, present: serde_json::Value) -> serde_json::Value {
    let mut row = serde_json::Map::new();
    for column in table_codec("segments").unwrap().columns {
        let value = match column.name {
            "id" => serde_json::json!(uuid(0x50).to_string()),
            "file_id" => serde_json::json!(uuid(0x40).to_string()),
            "project_id" => serde_json::json!(uuid(1).to_string()),
            "idx" | "locked" | "staged" | "edit_revision" => serde_json::json!(0),
            "source" => serde_json::json!("src"),
            "target" => serde_json::json!(target),
            "target_present" => present.clone(),
            "status" => serde_json::json!("draft"),
            "created_at" | "modified_at" => serde_json::json!("2026-09-09T00:00:00Z"),
            _ => serde_json::Value::Null,
        };
        row.insert(column.name.to_string(), value);
    }
    serde_json::Value::Object(row)
}

fn read_error(path: &Path) -> String {
    match read_archive(path, &ARCHIVE_LIMITS) {
        Ok(_) => panic!("archive at {} was accepted", path.display()),
        Err(error) => error.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Codec registry agrees with the contract appendix and with SCHEMA_SQL
// ---------------------------------------------------------------------------

#[test]
fn the_registered_column_sets_are_exactly_the_declared_schema_columns() {
    let schema = declared_schema().unwrap();
    for name in CONTENT_TABLES {
        let codec = table_codec(name).unwrap();
        let declared: Vec<String> = schema
            .tables()
            .find(|(t, _, _)| *t == name)
            .map(|(_, columns, _)| columns.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_else(|| panic!("{name} not declared"));
        let mut registered: Vec<String> = codec.columns.iter().map(|c| c.name.to_string()).collect();
        let mut declared_sorted = declared.clone();
        registered.sort();
        declared_sorted.sort();
        assert_eq!(registered, declared_sorted, "{name}: the frozen field set drifted from SCHEMA_SQL");
        for column in codec.columns {
            let declared = schema.column(name, column.name).unwrap();
            let definition = declared.definition.to_ascii_uppercase();
            let not_null = definition.contains("NOT NULL") || definition.contains("PRIMARY KEY");
            assert_eq!(!column.nullable, not_null, "{name}.{}: nullability", column.name);
        }
    }
    assert_eq!(CONTENT_TABLES.len(), 28);
    assert_eq!(TABLE_ORDER.len(), 34);
    for name in LOGICAL_TABLES {
        assert!(table_codec(name).is_some(), "{name} has no codec");
    }
}

/// The kit tables are held to `SCHEMA_SQL` the same way, and they only ever
/// follow the 34 tables: the inventory without kits is unchanged.
#[test]
fn the_kit_tables_are_registered_against_the_schema_and_only_extend_the_inventory() {
    let schema = declared_schema().unwrap();
    for name in KIT_TABLES {
        let codec = table_codec(name).unwrap();
        let declared: Vec<String> = schema
            .tables()
            .find(|(t, _, _)| *t == name)
            .map(|(_, columns, _)| columns.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_else(|| panic!("{name} not declared"));
        let mut registered: Vec<String> = codec.columns.iter().map(|c| c.name.to_string()).collect();
        let mut declared_sorted = declared.clone();
        registered.sort();
        declared_sorted.sort();
        assert_eq!(registered, declared_sorted, "{name}: the registered field set drifted from SCHEMA_SQL");
        for column in codec.columns {
            let declared = schema.column(name, column.name).unwrap();
            let definition = declared.definition.to_ascii_uppercase();
            let not_null = definition.contains("NOT NULL") || definition.contains("PRIMARY KEY");
            assert_eq!(!column.nullable, not_null, "{name}.{}: nullability", column.name);
            assert_eq!(column.kind, ColumnKind::Text, "{name}.{}", column.name);
        }
        assert!(!CONTENT_TABLES.contains(&name) && !TABLE_ORDER.contains(&name), "{name} is not one of the 34");
    }
    assert_eq!(table_inventory(11, 34), Some(&TABLE_ORDER[..]));
    assert_eq!(table_inventory(11, 38), Some(&TABLE_ORDER_KITS[..]));
    assert_eq!(TABLE_ORDER_KITS[..34], TABLE_ORDER);
    assert_eq!(TABLE_ORDER_KITS[34..], KIT_TABLES);
    for tables in [0, 33, 35, 36, 37, 39] {
        assert_eq!(table_inventory(11, tables), None, "{tables} tables");
    }
    // Schema 10's inventories are the old-archive reader's: 35 and 39.
    use crate::db::legacy_archive::{V10_TABLE_ORDER, V10_TABLE_ORDER_KITS};
    assert_eq!(table_inventory(10, 35), Some(&V10_TABLE_ORDER[..]));
    assert_eq!(table_inventory(10, 39), Some(&V10_TABLE_ORDER_KITS[..]));
    assert_eq!(table_inventory(10, 34), None);
    assert_eq!(V10_TABLE_ORDER_KITS[35..], KIT_TABLES);
    let current: Vec<&str> = V10_TABLE_ORDER.iter().copied().filter(|t| table_codec(t).is_some()).collect();
    assert_eq!(current, TABLE_ORDER, "schema 10's inventory is schema 11's plus the retired table");
}

/// Exactly two inventories read. Anything between or beyond is refused, and
/// a format this build has no reader for is refused by its number.
#[test]
fn the_table_count_is_34_or_38_and_an_unknown_format_is_named() {
    let dir = tempdir().unwrap();
    let (valid, _) = valid_archive(dir.path());
    fn extend(members: &mut Vec<(String, Vec<u8>)>, tables: &[&str], format: u32) {
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&members.iter().find(|(n, _)| n == MANIFEST_MEMBER).unwrap().1).unwrap();
        manifest["format"] = serde_json::json!(format);
        for table in tables {
            let bytes = format!("{{\"name\":\"{table}\",\"rows\":[]}}").into_bytes();
            manifest["tables"].as_array_mut().unwrap().push(serde_json::json!({
                "name": table, "member": format!("{table}.json"), "rows": 0, "bytes": bytes.len(), "sha256": digest(&bytes),
            }));
            members.push((format!("{table}.json"), bytes));
        }
        set_member(members, MANIFEST_MEMBER, serde_json::to_vec(&manifest).unwrap());
    }

    // 34 tables: no kit table is read. 38: all four are, here empty.
    let plain = read_archive(&valid, &ARCHIVE_LIMITS).unwrap();
    assert!(KIT_TABLES.iter().all(|table| !plain.tables.contains_key(*table)));
    let with_kits = dir.path().join("kits.housecat");
    tamper(&valid, &with_kits, false, |members| extend(members, &KIT_TABLES, 3));
    let read = read_archive(&with_kits, &ARCHIVE_LIMITS).unwrap();
    assert_eq!((read.manifest.format, read.manifest.tables.len()), (3, 38));
    for table in KIT_TABLES {
        assert!(read.tables[table].is_empty());
    }

    // Some of the kit tables, or the four in another order.
    let partial = dir.path().join("partial.housecat");
    tamper(&valid, &partial, false, |members| extend(members, &KIT_TABLES[..2], 3));
    assert_eq!(
        read_error(&partial),
        "invalid format-3 archive: manifest lists 36 tables, the codec has 34 (or 38 with the Byron kit tables)"
    );
    let reordered = dir.path().join("reordered.housecat");
    tamper(&valid, &reordered, false, |members| {
        extend(members, &["byron_kits", "byron_kit_records", "byron_segment_chunks", "byron_notes"], 3)
    });
    assert!(read_error(&reordered).contains("where \"byron_segment_chunks\" is expected (fixed order)"));

    // A later format: refused by number before any member is read. This is
    // what a reader says to an archive written by a newer build.
    let future = dir.path().join("future.housecat");
    tamper(&valid, &future, false, |members| extend(members, &KIT_TABLES, 4));
    assert_eq!(read_error(&future), "unsupported archive format 4: this reader serves format 3 only");
    assert_eq!(peek_format(&future).unwrap(), 4);

    // And before any member name is judged: a later format may name its
    // members in ways this one does not admit, and is still a later format,
    // not an invalid format-3 archive.
    let odd = dir.path().join("future-odd-names.housecat");
    tamper(&valid, &odd, false, |members| {
        extend(members, &KIT_TABLES, 4);
        members.push(("CON".into(), b"x".to_vec()));
        members.push(("tables\\x.json".into(), b"x".to_vec()));
    });
    assert_eq!(read_error(&odd), "unsupported archive format 4: this reader serves format 3 only");
    // The same names in a format-3 archive are refused as names.
    let odd_three = dir.path().join("odd-names.housecat");
    tamper(&valid, &odd_three, false, |members| members.push(("CON".into(), b"x".to_vec())));
    assert!(read_error(&odd_three).starts_with("invalid format-3 archive: member \"CON\""));
}

// ---------------------------------------------------------------------------
// Row value codec
// ---------------------------------------------------------------------------

#[test]
fn row_values_encode_exactly_and_reject_every_non_exact_form() {
    let codec = table_codec("segments").unwrap();
    // Presence: exact integers only (oracle row 2).
    for (target, present, accepted) in [
        ("", serde_json::json!(0), true),
        ("", serde_json::json!(1), true),
        ("x", serde_json::json!(1), true),
        ("x", serde_json::json!(0), false),
        ("", serde_json::json!(true), false),
        ("", serde_json::json!("1"), false),
        ("", serde_json::json!(1.0), false),
        ("", serde_json::Value::Null, false),
        ("", serde_json::json!(2), false),
    ] {
        let bytes = segments_member_with(segment_row(target, present.clone()));
        let result = decode_table_member("segments", &bytes, &ARCHIVE_LIMITS);
        assert_eq!(result.is_ok(), accepted, "target={target:?} present={present}: {result:?}");
    }
    // Missing presence rejects.
    let mut row = segment_row("", serde_json::json!(0));
    row.as_object_mut().unwrap().remove("target_present");
    assert!(decode_table_member("segments", &segments_member_with(row), &ARCHIVE_LIMITS).is_err());
    // Unknown, duplicate and extra fields reject.
    let mut row = segment_row("", serde_json::json!(0));
    row.as_object_mut().unwrap().insert("extra".into(), serde_json::json!(1));
    assert!(decode_table_member("segments", &segments_member_with(row), &ARCHIVE_LIMITS).is_err());
    let duplicate = br#"{"name":"segments","rows":[{"id":"a","id":"b"}]}"#;
    assert!(decode_table_member("segments", duplicate, &ARCHIVE_LIMITS).is_err());
    let trailing = {
        let mut bytes = segments_member_with(segment_row("", serde_json::json!(0)));
        bytes.extend_from_slice(b" {}");
        bytes
    };
    assert!(decode_table_member("segments", &trailing, &ARCHIVE_LIMITS).is_err());
    let wrong_name = br#"{"name":"projects","rows":[]}"#;
    assert!(decode_table_member("segments", wrong_name, &ARCHIVE_LIMITS).is_err());
    let envelope_extra = br#"{"name":"segments","rows":[],"x":1}"#;
    assert!(decode_table_member("segments", envelope_extra, &ARCHIVE_LIMITS).is_err());
    // Integer columns never accept booleans, strings or floats; text columns
    // never accept numbers; blobs are exactly {"blob": hex}.
    for (column, value) in [
        ("idx", serde_json::json!(true)),
        ("idx", serde_json::json!("1")),
        ("idx", serde_json::json!(1.5)),
        ("source", serde_json::json!(1)),
        ("source", serde_json::Value::Null),
        ("notes", serde_json::json!({"blob": "ABCD"})),
        ("notes", serde_json::json!({"blob": "abc"})),
        ("notes", serde_json::json!({"blob": "ab", "x": 1})),
        ("notes", serde_json::json!(["x"])),
    ] {
        let mut row = segment_row("", serde_json::json!(0));
        row.as_object_mut().unwrap().insert(column.into(), value.clone());
        assert!(
            decode_table_member("segments", &segments_member_with(row), &ARCHIVE_LIMITS).is_err(),
            "{column}={value} must reject"
        );
    }
    // Round trip of every storage class through the codec.
    let mut row = Row::new();
    for column in codec.columns {
        row.insert(column.name.into(), Value::Null);
    }
    row.insert("id".into(), Value::Text("s".into()));
    row.insert("file_id".into(), Value::Text("f".into()));
    row.insert("project_id".into(), Value::Text("p".into()));
    row.insert("idx".into(), Value::Integer(i64::MAX));
    row.insert("source".into(), Value::Text("日本語 \u{0}".into()));
    row.insert("target".into(), Value::Text(String::new()));
    row.insert("target_present".into(), Value::Integer(0));
    row.insert("status".into(), Value::Text("draft".into()));
    row.insert("locked".into(), Value::Integer(0));
    row.insert("staged".into(), Value::Integer(0));
    row.insert("edit_revision".into(), Value::Integer(0));
    row.insert("created_at".into(), Value::Text("t".into()));
    row.insert("modified_at".into(), Value::Text("t".into()));
    row.insert("match_info".into(), Value::Text(r#"{"b":1, "a":[2]}"#.into()));
    row.insert("notes".into(), Value::Blob(vec![0, 255, 16]));
    let bytes = encode_table_member("segments", &[row.clone()]).unwrap();
    let decoded = decode_table_member("segments", &bytes, &ARCHIVE_LIMITS).unwrap();
    assert_eq!(decoded, vec![row]);
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains(r#""notes":{"blob":"00ff10"}"#), "{text}");
    assert!(text.contains(r#""match_info":"{\"b\":1, \"a\":[2]}""#), "embedded JSON stays a string: {text}");
    assert!(text.contains(r#""idx":9223372036854775807"#), "{text}");
}

#[test]
fn real_columns_reject_non_finite_numbers_and_structured_columns_are_typed() {
    let mut row = Row::new();
    for column in table_codec("clients").unwrap().columns {
        row.insert(column.name.into(), Value::Null);
    }
    row.insert("id".into(), Value::Text("c".into()));
    row.insert("name".into(), Value::Text("Client".into()));
    row.insert("created_at".into(), Value::Text("t".into()));
    row.insert("rate_per_word".into(), Value::Real(f64::NAN));
    assert!(encode_table_member("clients", &[row.clone()]).is_err());
    row.insert("rate_per_word".into(), Value::Real(1.25));
    let bytes = encode_table_member("clients", &[row.clone()]).unwrap();
    assert_eq!(decode_table_member("clients", &bytes, &ARCHIVE_LIMITS).unwrap(), vec![row]);

    // preserved_documents.document_epoch is the tagged object: unknown kinds,
    // extra fields, null values, floating revisions reject (oracle row 8).
    let base = serde_json::json!({
        "record_id": uuid(2).to_string(), "file_id": uuid(3).to_string(), "project_id": uuid(1).to_string(),
        "role": "current", "format_profile": "docx_preserved_v1",
        "document_epoch": {"kind": "uuid", "value": uuid(4).to_string()},
        "original_generation": uuid(4).to_string(),
        "artifact_relative_path": ".housecat/preserved/docx/x/y.docx",
        "original_bytes": 1, "original_sha256": "0".repeat(64), "unit_manifest_sha256": "0".repeat(64),
        "source_binding_manifest": "{}"
    });
    let member = |epoch: serde_json::Value| {
        let mut row = base.clone();
        row["document_epoch"] = epoch;
        serde_json::to_vec(&serde_json::json!({"name": "preserved_documents", "rows": [row]})).unwrap()
    };
    assert!(decode_table_member("preserved_documents", &member(serde_json::json!({"kind":"uuid","value": uuid(4).to_string()})), &ARCHIVE_LIMITS).is_ok());
    // The tagged codec admits a revision epoch; the DOCX profile does not,
    // and a revision is never coerced to a UUID under it.
    assert_eq!(
        serde_json::from_value::<crate::db::archive_store::DocumentEpoch>(serde_json::json!({"kind":"revision","value": 3})).unwrap(),
        crate::db::archive_store::DocumentEpoch::Revision(3)
    );
    assert!(decode_table_member("preserved_documents", &member(serde_json::json!({"kind":"revision","value": 3})), &ARCHIVE_LIMITS).is_err());
    for bad in [
        serde_json::json!({"kind":"epoch","value": 1}),
        serde_json::json!({"kind":"revision","value": 1.0}),
        serde_json::json!({"kind":"revision","value": -1}),
        serde_json::json!({"kind":"revision","value": null}),
        serde_json::json!({"kind":"uuid","value": null}),
        serde_json::json!({"kind":"uuid","value": uuid(4).to_string(), "extra": 1}),
        serde_json::json!({"kind":"uuid","value": "00000000-0000-0000-0000-000000000000"}),
        serde_json::json!({"kind":"uuid","value": uuid(0xab).to_string().to_uppercase()}),
        serde_json::json!("not an object"),
    ] {
        assert!(decode_table_member("preserved_documents", &member(bad.clone()), &ARCHIVE_LIMITS).is_err(), "{bad}");
    }
}

#[test]
fn rows_are_emitted_in_deterministic_key_order() {
    let make = |id: &str| {
        let mut row = Row::new();
        for column in table_codec("clients").unwrap().columns {
            row.insert(column.name.into(), Value::Null);
        }
        row.insert("id".into(), Value::Text(id.into()));
        row.insert("name".into(), Value::Text("n".into()));
        row.insert("created_at".into(), Value::Text("t".into()));
        row
    };
    let a = encode_table_member("clients", &[make("b"), make("a")]).unwrap();
    let b = encode_table_member("clients", &[make("a"), make("b")]).unwrap();
    assert_eq!(a, b);
    let mut c1 = Row::new();
    for column in table_codec("operation_changes").unwrap().columns {
        c1.insert(column.name.into(), Value::Null);
    }
    c1.insert("operation_id".into(), Value::Text("o".into()));
    c1.insert("entity_kind".into(), Value::Text("segment".into()));
    c1.insert("entity_id".into(), Value::Text("s".into()));
    let mut c10 = c1.clone();
    c1.insert("ordinal".into(), Value::Integer(2));
    c10.insert("ordinal".into(), Value::Integer(10));
    let bytes = encode_table_member("operation_changes", &[c10.clone(), c1.clone()]).unwrap();
    let decoded = decode_table_member("operation_changes", &bytes, &ARCHIVE_LIMITS).unwrap();
    assert_eq!(decoded, vec![c1, c10], "integer keys sort numerically, not lexically");
}

// ---------------------------------------------------------------------------
// Manifest codec
// ---------------------------------------------------------------------------

#[test]
fn manifest_envelope_is_strict() {
    let dir = tempdir().unwrap();
    let (valid, _) = valid_archive(dir.path());
    assert!(read_archive(&valid, &ARCHIVE_LIMITS).is_ok());
    let manifest_json: serde_json::Value = {
        let members = raw_members(&valid);
        serde_json::from_slice(&members.iter().find(|(n, _)| n == MANIFEST_MEMBER).unwrap().1).unwrap()
    };
    let cases: Vec<(&str, Box<dyn Fn(&mut serde_json::Value)>)> = vec![
        ("format 2 in the successor reader", Box::new(|m| m["format"] = serde_json::json!(2))),
        ("format 4", Box::new(|m| m["format"] = serde_json::json!(4))),
        ("archive_kind", Box::new(|m| m["archive_kind"] = serde_json::json!("workspace"))),
        ("nil project", Box::new(|m| m["project_id"] = serde_json::json!(Uuid::nil().to_string()))),
        ("uppercase uuid", Box::new(|m| m["snapshot_id"] = serde_json::json!(uuid(0xab).to_string().to_uppercase()))),
        ("created_at not RFC3339 UTC", Box::new(|m| m["created_at"] = serde_json::json!("2026-09-09 00:00:00"))),
        ("created_at with offset", Box::new(|m| m["created_at"] = serde_json::json!("2026-09-09T00:00:00+09:00"))),
        ("schema zero", Box::new(|m| m["source_database_schema"] = serde_json::json!(0))),
        ("schema float", Box::new(|m| m["source_database_schema"] = serde_json::json!(10.0))),
        ("unsupported source schema", Box::new(|m| m["source_database_schema"] = serde_json::json!(12))),
        ("lineage", Box::new(|m| m["dispatch_lineage"]["installed_schema"] = serde_json::json!(10))),
        ("lineage extra", Box::new(|m| m["dispatch_lineage"]["x"] = serde_json::json!(1))),
        ("unknown field", Box::new(|m| m["unknown"] = serde_json::json!(1))),
        ("missing field", Box::new(|m| { m.as_object_mut().unwrap().remove("projections"); })),
        ("table digest uppercase", Box::new(|m| m["tables"][0]["sha256"] = serde_json::json!(m["tables"][0]["sha256"].as_str().unwrap().to_uppercase()))),
        ("table digest short", Box::new(|m| m["tables"][0]["sha256"] = serde_json::json!("abc"))),
        ("negative rows", Box::new(|m| m["tables"][0]["rows"] = serde_json::json!(-1))),
        ("rows as float", Box::new(|m| m["tables"][0]["rows"] = serde_json::json!(0.0))),
        ("table order", Box::new(|m| { let t = m["tables"].as_array_mut().unwrap(); t.swap(0, 1); })),
        ("table missing", Box::new(|m| { m["tables"].as_array_mut().unwrap().pop(); })),
        ("table duplicated", Box::new(|m| { let t = m["tables"].as_array_mut().unwrap(); let first = t[0].clone(); t.push(first); })),
        ("table member renamed", Box::new(|m| m["tables"][0]["member"] = serde_json::json!("tables/x.json"))),
        ("unknown table name", Box::new(|m| m["tables"][0]["name"] = serde_json::json!("sqlite_master"))),
        ("projection wrong reason", Box::new(|m| m["projections"] = serde_json::json!([{
            "table": "projects", "row_key": [uuid(1).to_string()], "field": "path", "reason": "portable_avatar_path",
            "source_value": "/a", "archive_value": "/b"
        }]))),
        ("projection wrong field", Box::new(|m| m["projections"] = serde_json::json!([{
            "table": "projects", "row_key": [uuid(1).to_string()], "field": "name", "reason": "portable_project_root",
            "source_value": "/a", "archive_value": "/b"
        }]))),
        ("projection unknown reason", Box::new(|m| m["projections"] = serde_json::json!([{
            "table": "projects", "row_key": [uuid(1).to_string()], "field": "path", "reason": "rename",
            "source_value": "/a", "archive_value": "/b"
        }]))),
    ];
    for (index, (label, edit)) in cases.iter().enumerate() {
        let mut manifest = manifest_json.clone();
        edit(&mut manifest);
        let path = dir.path().join(format!("manifest-{index}.housecat"));
        tamper(&valid, &path, false, |members| set_member(members, MANIFEST_MEMBER, serde_json::to_vec(&manifest).unwrap()));
        let error = read_error(&path);
        assert!(!error.is_empty(), "{label}");
    }
    // Duplicate manifest field and trailing input.
    let path = dir.path().join("manifest-dup.housecat");
    tamper(&valid, &path, false, |members| {
        let text = String::from_utf8(members.iter().find(|(n, _)| n == MANIFEST_MEMBER).unwrap().1.clone()).unwrap();
        let dup = text.replacen("\"format\":3", "\"format\":3,\"format\":3", 1);
        assert_ne!(dup, text);
        set_member(members, MANIFEST_MEMBER, dup.into_bytes());
    });
    read_error(&path);
    let path = dir.path().join("manifest-trailing.housecat");
    tamper(&valid, &path, false, |members| {
        let mut bytes = members.iter().find(|(n, _)| n == MANIFEST_MEMBER).unwrap().1.clone();
        bytes.extend_from_slice(b"\n{}");
        set_member(members, MANIFEST_MEMBER, bytes);
    });
    read_error(&path);
}

#[test]
fn a_format_2_archive_is_refused_by_the_successor_reader_and_peek_reports_its_format() {
    let dir = tempdir().unwrap();
    let source = crate::db::Database::in_memory().unwrap();
    let project_id = Uuid::new_v4();
    source
        .get()
        .unwrap()
        .execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'F2','en','ja',?2,'{}')",
            rusqlite::params![project_id.to_string(), dir.path().to_string_lossy().to_string()],
        )
        .unwrap();
    let archive = dir.path().join("f2.housecat");
    crate::db::project_backup::backup_project(&source, project_id, &archive).unwrap();
    assert_eq!(peek_format(&archive).unwrap(), 2);
    let error = read_error(&archive);
    assert!(error.contains("format 2"), "{error}");
    let (valid, _) = valid_archive(dir.path());
    assert_eq!(peek_format(&valid).unwrap(), 3);
}

// ---------------------------------------------------------------------------
// Member set and path rules
// ---------------------------------------------------------------------------

#[test]
fn the_entry_set_is_exactly_manifest_tables_and_declared_assets() {
    let dir = tempdir().unwrap();
    let (valid, _) = valid_archive(dir.path());
    let undeclared = dir.path().join("undeclared.housecat");
    tamper(&valid, &undeclared, false, |members| members.push(("extra.txt".into(), b"x".to_vec())));
    assert!(read_error(&undeclared).contains("undeclared"));
    let directory = dir.path().join("directory.housecat");
    tamper(&valid, &directory, false, |members| members.push(("assets/".into(), Vec::new())));
    read_error(&directory);
    let duplicate = dir.path().join("duplicate.housecat");
    tamper(&valid, &duplicate, false, |members| {
        let first = members.iter().find(|(n, _)| n == "clients.json").unwrap().clone();
        members.push(first);
    });
    assert!(read_error(&duplicate).contains("duplicate"));
    let missing = dir.path().join("missing.housecat");
    tamper(&valid, &missing, false, |members| members.retain(|(n, _)| n != "clients.json"));
    read_error(&missing);
    let no_manifest = dir.path().join("no-manifest.housecat");
    tamper(&valid, &no_manifest, false, |members| members.retain(|(n, _)| n != MANIFEST_MEMBER));
    read_error(&no_manifest);
}

#[test]
fn portable_path_rules_reject_each_unsafe_form() {
    for (path, why) in [
        ("../x", "traversal"),
        ("a/../x", "traversal"),
        ("./x", "dot component"),
        ("a/./x", "dot component"),
        ("/abs", "leading slash"),
        ("a//b", "empty component"),
        ("a/", "trailing slash"),
        ("", "empty"),
        ("a:b", "ADS colon"),
        ("a/b::$DATA", "ADS colon"),
        ("C:/x", "drive prefix"),
        ("\\\\server\\share", "UNC / backslash"),
        ("a\\b", "backslash"),
        ("a\u{0}b", "control character"),
        ("a\tb", "control character"),
        ("a\u{7f}b", "delete character"),
        ("a<b", "forbidden portable character"),
        ("a>b", "forbidden portable character"),
        ("a\"b", "forbidden portable character"),
        ("a|b", "forbidden portable character"),
        ("a?b", "forbidden portable character"),
        ("a*b", "forbidden portable character"),
        ("a./b", "trailing dot"),
        ("a /b", "trailing space"),
        ("dir/a.", "trailing dot"),
        ("CON", "reserved device"),
        ("con", "reserved device"),
        ("nul.txt", "reserved device with extension"),
        ("dir/COM1/x", "reserved device"),
        ("LPT9", "reserved device"),
        ("aux.tar.gz", "reserved device"),
    ] {
        assert!(validate_portable_path(path).is_err(), "{path:?} ({why}) must be rejected");
    }
    for path in ["a", "a/b.txt", "資料/翻訳.txt", "assets/project-files/x/y/source", "CONSOLE", "com10", "a.b.c"] {
        assert!(validate_portable_path(path).is_ok(), "{path:?} must be accepted");
    }
    let long_component = "x".repeat(256);
    assert!(validate_portable_path(&long_component).is_err());
    let deep: String = std::iter::repeat_n("d", 5000).collect::<Vec<_>>().join("/");
    assert!(validate_portable_path(&deep).is_err());
}

#[test]
fn portable_collision_comparison_is_nfc_plus_full_case_fold_per_component() {
    // Precomposed e-acute vs decomposed e + combining acute.
    let precomposed = "caf\u{e9}/x";
    let decomposed = "cafe\u{301}/x";
    assert_ne!(precomposed, decomposed);
    assert_eq!(portable_collision_key(precomposed), portable_collision_key(decomposed));
    // Case fold, including full folds (ß → ss) and non-ASCII case pairs.
    assert_eq!(portable_collision_key("Straße"), portable_collision_key("STRASSE"));
    assert_eq!(portable_collision_key("Ärger/X"), portable_collision_key("ärger/x"));
    // Kelvin sign folds to k; NFC normalises it to k too.
    assert_eq!(portable_collision_key("\u{212a}"), portable_collision_key("k"));
    // Component boundaries are respected: the fold never merges a slash.
    assert_ne!(portable_collision_key("a/b"), portable_collision_key("ab"));
    // Distinct strings stay distinct.
    assert_ne!(portable_collision_key("a"), portable_collision_key("b"));
    assert_eq!(unicode_data_version(), "ICU4X 2.3.0 compiled data");

    let dir = tempdir().unwrap();
    let (valid, _) = valid_archive(dir.path());
    // Two members whose names collide only after NFC/case folding.
    for (index, (a, b)) in [
        ("clients.json", "CLIENTS.json"),
        ("caf\u{e9}.json", "cafe\u{301}.json"),
    ]
    .iter()
    .enumerate()
    {
        let path = dir.path().join(format!("collide-{index}.housecat"));
        tamper(&valid, &path, false, |members| {
            let template = members.iter().find(|(n, _)| n == "clients.json").unwrap().1.clone();
            if *a != "clients.json" {
                members.push(((*a).to_string(), template.clone()));
            }
            members.push(((*b).to_string(), template));
        });
        let error = read_error(&path);
        assert!(error.contains("collid") || error.contains("duplicate") || error.contains("undeclared"), "{error}");
    }
}

#[test]
fn asset_member_paths_are_recomputed_from_identity_never_taken_from_the_manifest() {
    let dir = tempdir().unwrap();
    let project_id = uuid(1);
    let file_id = uuid(0x40);
    let generation = uuid(0x41);
    let bytes = b"new source".to_vec();
    let asset = AssetInventory {
        owner_table: "project_files".into(),
        owner_row_id: file_id,
        kind: crate::db::archive_store::AssetKind::ProjectFileSource,
        generation,
        role: crate::db::archive_store::AssetRole::Current,
        member: format!("assets/project-files/{file_id}/{generation}/source"),
        restored_path: format!("files/by-id/{file_id}/{generation}/source.txt"),
        bytes: bytes.len() as u64,
        sha256: digest(&bytes),
    };
    assert_eq!(asset.member, asset_member_path(&asset.owner_table, asset.owner_row_id, asset.kind, asset.generation, None).unwrap());
    assert_eq!(
        format!("assets/character-cards/{file_id}/{generation}/avatar"),
        asset_member_path("character_cards", file_id, crate::db::archive_store::AssetKind::CharacterCardAvatar, generation, None).unwrap()
    );
    assert_eq!(
        format!("assets/preserved/docx/{file_id}/{generation}.docx"),
        asset_member_path("preserved_documents", uuid(7), crate::db::archive_store::AssetKind::PreservedDocumentOriginal, generation, Some((file_id, &format!("{generation}")))).unwrap()
    );
    assert_eq!(asset.restored_path, restored_asset_path(&asset.owner_table, asset.owner_row_id, asset.generation, "txt").unwrap());
    assert!(restored_asset_path("project_files", file_id, generation, "t xt").is_err());
    assert!(restored_asset_path("project_files", file_id, generation, "").is_err());
    assert!(restored_asset_path("character_cards", file_id, generation, "exe").is_err(), "avatar extensions are validated");

    let tables = minimal_tables(project_id);
    let refs: Vec<(&str, &[u8])> = tables.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    let manifest = manifest_for(project_id, &refs, std::slice::from_ref(&asset));
    let valid = dir.path().join("asset.housecat");
    write_archive(&valid, &manifest, &tables, &[(asset.member.clone(), bytes.clone())], &ARCHIVE_LIMITS).unwrap();
    let read = read_archive(&valid, &ARCHIVE_LIMITS).unwrap();
    assert_eq!(read.assets.len(), 1);
    assert_eq!(read.assets[0].1, bytes);

    let manifest_json: serde_json::Value = serde_json::from_slice(&serde_json::to_vec(&manifest).unwrap()).unwrap();
    let cases: Vec<(&str, Box<dyn Fn(&mut serde_json::Value, &mut Vec<(String, Vec<u8>)>)>)> = vec![
        ("member outside its namespace", Box::new(|m, members| {
            let old = m["assets"][0]["member"].as_str().unwrap().to_string();
            let new = "assets/other/x".to_string();
            m["assets"][0]["member"] = serde_json::json!(new);
            members.iter_mut().find(|(n, _)| *n == old).unwrap().0 = new;
        })),
        ("member with traversal", Box::new(|m, members| {
            let old = m["assets"][0]["member"].as_str().unwrap().to_string();
            let new = "assets/project-files/../x".to_string();
            m["assets"][0]["member"] = serde_json::json!(new.clone());
            members.iter_mut().find(|(n, _)| *n == old).unwrap().0 = new;
        })),
        ("restored path with ADS colon", Box::new(|m, _| m["assets"][0]["restored_path"] = serde_json::json!("files/by-id/x/y/source.txt:payload"))),
        ("restored path not generation namespaced", Box::new(|m, _| m["assets"][0]["restored_path"] = serde_json::json!("files/source.txt"))),
        ("wrong digest", Box::new(|m, _| m["assets"][0]["sha256"] = serde_json::json!("0".repeat(64)))),
        ("wrong length", Box::new(|m, _| m["assets"][0]["bytes"] = serde_json::json!(3))),
        ("unknown kind", Box::new(|m, _| m["assets"][0]["kind"] = serde_json::json!("thumbnail"))),
        ("kind/table mismatch", Box::new(|m, _| m["assets"][0]["kind"] = serde_json::json!("character_card_avatar"))),
        ("nil generation", Box::new(|m, _| m["assets"][0]["generation"] = serde_json::json!(Uuid::nil().to_string()))),
        ("duplicate identity", Box::new(|m, members| {
            let first = m["assets"][0].clone();
            let mut second = first.clone();
            second["member"] = serde_json::json!("assets/project-files/dup/x/source");
            m["assets"].as_array_mut().unwrap().push(second);
            members.push(("assets/project-files/dup/x/source".into(), b"new source".to_vec()));
        })),
        ("undeclared asset member", Box::new(|_, members| members.push(("assets/project-files/x/y/source".into(), b"z".to_vec())))),
        ("declared asset member missing", Box::new(|_, members| members.retain(|(n, _)| !n.starts_with("assets/")))),
    ];
    for (index, (label, edit)) in cases.iter().enumerate() {
        let mut manifest = manifest_json.clone();
        let path = dir.path().join(format!("asset-{index}.housecat"));
        tamper(&valid, &path, false, |members| {
            edit(&mut manifest, members);
            set_member(members, MANIFEST_MEMBER, serde_json::to_vec(&manifest).unwrap());
        });
        assert!(read_archive(&path, &ARCHIVE_LIMITS).is_err(), "{label} must be rejected");
    }
}

// ---------------------------------------------------------------------------
// Ceilings: each explicit, named, and nothing written past it
// ---------------------------------------------------------------------------

#[test]
fn every_ceiling_is_explicit_and_boundary_cases_pass_without_truncation() {
    let dir = tempdir().unwrap();
    let project_id = uuid(1);
    let tables = minimal_tables(project_id);
    let refs: Vec<(&str, &[u8])> = tables.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    let limits = ArchiveLimits {
        max_members: 1 + TABLE_ORDER.len() + 1,
        max_table_rows: 2,
        max_total_rows: 3,
        max_manifest_bytes: 8192,
        max_table_bytes: 4096,
        max_asset_bytes: 8,
        max_total_expanded_bytes: 64 * 1024,
        max_compression_ratio: 200,
    };
    assert_eq!(ARCHIVE_LIMITS.max_members, 4096);
    assert_eq!(ARCHIVE_LIMITS.max_table_rows, 1_000_000);
    assert_eq!(ARCHIVE_LIMITS.max_total_rows, 2_000_000);
    assert_eq!(ARCHIVE_LIMITS.max_manifest_bytes, 4 * 1024 * 1024);
    assert_eq!(ARCHIVE_LIMITS.max_table_bytes, 64 * 1024 * 1024);
    assert_eq!(ARCHIVE_LIMITS.max_asset_bytes, 256 * 1024 * 1024);
    assert_eq!(ARCHIVE_LIMITS.max_total_expanded_bytes, 512 * 1024 * 1024);
    assert_eq!(ARCHIVE_LIMITS.max_compression_ratio, 200);

    let asset = |generation: Uuid, bytes: &[u8]| AssetInventory {
        owner_table: "project_files".into(),
        owner_row_id: uuid(0x40),
        kind: crate::db::archive_store::AssetKind::ProjectFileSource,
        generation,
        role: crate::db::archive_store::AssetRole::Historical,
        member: format!("assets/project-files/{}/{generation}/source", uuid(0x40)),
        restored_path: format!("files/by-id/{}/{generation}/source.txt", uuid(0x40)),
        bytes: bytes.len() as u64,
        sha256: digest(bytes),
    };

    // Member count: exactly at the ceiling passes; one over fails naming it.
    let one = asset(uuid(0x41), b"12345678");
    let manifest = manifest_for(project_id, &refs, std::slice::from_ref(&one));
    let at = dir.path().join("members-at.housecat");
    write_archive(&at, &manifest, &tables, &[(one.member.clone(), b"12345678".to_vec())], &limits).unwrap();
    assert!(read_archive(&at, &limits).is_ok());
    let two = asset(uuid(0x42), b"1234567");
    let manifest = manifest_for(project_id, &refs, &[one.clone(), two.clone()]);
    let over = dir.path().join("members-over.housecat");
    let error = write_archive(&over, &manifest, &tables, &[(one.member.clone(), b"12345678".to_vec()), (two.member.clone(), b"1234567".to_vec())], &limits).unwrap_err();
    assert!(error.to_string().contains("member"), "{error}");
    assert!(!over.exists(), "nothing is written past the member ceiling");
    assert!(std::fs::read_dir(dir.path()).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().contains("tmp")));

    // Asset bytes: at passes (above), over fails naming the limit.
    let big = asset(uuid(0x43), b"123456789");
    let manifest = manifest_for(project_id, &refs, std::slice::from_ref(&big));
    let over = dir.path().join("asset-over.housecat");
    let error = write_archive(&over, &manifest, &tables, &[(big.member.clone(), b"123456789".to_vec())], &limits).unwrap_err();
    assert!(error.to_string().contains("asset"), "{error}");
    assert!(!over.exists());

    // Table rows: two rows pass, three fail, on the reader too.
    let client = |id: &str| {
        let mut row = Row::new();
        for column in table_codec("clients").unwrap().columns {
            row.insert(column.name.into(), Value::Null);
        }
        row.insert("id".into(), Value::Text(id.into()));
        row.insert("name".into(), Value::Text("n".into()));
        row.insert("created_at".into(), Value::Text("t".into()));
        row
    };
    let two_rows = encode_table_member("clients", &[client("a"), client("b")]).unwrap();
    let three_rows = encode_table_member("clients", &[client("a"), client("b"), client("c")]).unwrap();
    assert!(decode_table_member("clients", &two_rows, &limits).is_ok());
    let error = decode_table_member("clients", &three_rows, &limits).unwrap_err();
    assert!(error.to_string().contains("row"), "{error}");
    let mut with_rows = tables.clone();
    with_rows.iter_mut().find(|(n, _)| n == "clients").unwrap().1 = two_rows.clone();
    let refs2: Vec<(&str, &[u8])> = with_rows.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    let manifest = manifest_for(project_id, &refs2, &[]);
    let at = dir.path().join("rows-at.housecat");
    write_archive(&at, &manifest, &with_rows, &[], &limits).unwrap();
    assert!(read_archive(&at, &limits).is_ok());
    // Aggregate rows: projects(1) + clients(2) = 3 at the ceiling passes; a
    // third table row pushes it over.
    with_rows.iter_mut().find(|(n, _)| n == "voice_profiles").unwrap().1 = {
        let mut row = Row::new();
        for column in table_codec("voice_profiles").unwrap().columns {
            row.insert(column.name.into(), Value::Null);
        }
        row.insert("id".into(), Value::Text("v".into()));
        row.insert("name".into(), Value::Text("v".into()));
        row.insert("formality".into(), Value::Integer(3));
        row.insert("created_at".into(), Value::Text("t".into()));
        row.insert("modified_at".into(), Value::Text("t".into()));
        encode_table_member("voice_profiles", &[row]).unwrap()
    };
    let refs3: Vec<(&str, &[u8])> = with_rows.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    let manifest = manifest_for(project_id, &refs3, &[]);
    let over = dir.path().join("rows-over.housecat");
    let error = write_archive(&over, &manifest, &with_rows, &[], &limits).unwrap_err();
    assert!(error.to_string().contains("aggregate"), "{error}");
    assert!(!over.exists());

    // Table bytes and manifest bytes.
    let tight = ArchiveLimits { max_table_bytes: 10, ..limits };
    let error = write_archive(&dir.path().join("table-over.housecat"), &manifest_for(project_id, &refs, &[]), &tables, &[], &tight).unwrap_err();
    assert!(error.to_string().contains("table"), "{error}");
    let tight = ArchiveLimits { max_manifest_bytes: 10, ..limits };
    let error = write_archive(&dir.path().join("manifest-over.housecat"), &manifest_for(project_id, &refs, &[]), &tables, &[], &tight).unwrap_err();
    assert!(error.to_string().contains("manifest"), "{error}");
    let tight = ArchiveLimits { max_total_expanded_bytes: 100, ..limits };
    let error = write_archive(&dir.path().join("total-over.housecat"), &manifest_for(project_id, &refs, &[]), &tables, &[], &tight).unwrap_err();
    assert!(error.to_string().contains("total"), "{error}");

    // Compression ratio: a deflated, highly repetitive table member is
    // refused by the reader before allocation.
    let (valid, _) = valid_archive(dir.path());
    let bomb = dir.path().join("ratio.housecat");
    {
        let members = raw_members(&valid);
        let file = std::fs::File::create(&bomb).unwrap();
        let mut zip = ZipWriter::new(file);
        for (name, bytes) in members {
            let options = if name == "clients.json" {
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
            } else {
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
            };
            zip.start_file(name.clone(), options).unwrap();
            if name == "clients.json" {
                // Same envelope, padded with 200 KiB of spaces: valid JSON,
                // ratio far past 200.
                let mut padded = b"{\"name\":\"clients\",\"rows\":[]".to_vec();
                padded.extend(std::iter::repeat_n(b' ', 200 * 1024));
                padded.push(b'}');
                zip.write_all(&padded).unwrap();
            } else {
                zip.write_all(&bytes).unwrap();
            }
        }
        zip.finish().unwrap();
    }
    let error = read_error(&bomb);
    assert!(error.contains("ratio"), "{error}");

    // Writer never clobbers an existing destination.
    let existing = dir.path().join("existing.housecat");
    std::fs::write(&existing, b"keep").unwrap();
    let error = write_archive(&existing, &manifest_for(project_id, &refs, &[]), &tables, &[], &limits).unwrap_err();
    assert!(!error.to_string().is_empty());
    assert_eq!(std::fs::read(&existing).unwrap(), b"keep");
}

#[test]
fn table_member_digests_cover_the_exact_staged_bytes() {
    let dir = tempdir().unwrap();
    let (valid, _) = valid_archive(dir.path());
    let read = read_archive(&valid, &ARCHIVE_LIMITS).unwrap();
    let members = raw_members(&valid);
    for inventory in &read.manifest.tables {
        let (_, bytes) = members.iter().find(|(n, _)| *n == inventory.member).unwrap();
        assert_eq!(inventory.sha256, digest(bytes));
        assert_eq!(inventory.bytes, bytes.len() as u64);
    }
    // A member whose bytes are re-serialised (same rows, different
    // whitespace) no longer matches its digest and is rejected.
    let reserialised = dir.path().join("reserialised.housecat");
    tamper(&valid, &reserialised, false, |members| {
        let index = members.iter().position(|(n, _)| n == "clients.json").unwrap();
        let mut bytes = members[index].1.clone();
        bytes.insert(1, b' ');
        members[index].1 = bytes;
    });
    assert!(read_error(&reserialised).contains("inventory"), "{}", read_error(&reserialised));
    // A row count that disagrees with the member is rejected even with a
    // matching digest.
    let count = dir.path().join("count.housecat");
    tamper(&valid, &count, false, |members| {
        let index = members.iter().position(|(n, _)| n == MANIFEST_MEMBER).unwrap();
        let mut manifest: serde_json::Value = serde_json::from_slice(&members[index].1).unwrap();
        manifest["tables"][0]["rows"] = serde_json::json!(7);
        members[index].1 = serde_json::to_vec(&manifest).unwrap();
    });
    read_error(&count);
    let _ = BTreeMap::<String, String>::new();
}
