//! Internal-engine evidence emission, not the public JSON parser/writer route.
//! A passing test means artifacts were emitted; fidelity is judged separately.
use base64::Engine;
use housecat_core::parser::json_preserved::{
    JsonPreservedDocument, JsonPreservedError, JsonPreservedLimits, JsonStringEdit,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::{Path, PathBuf}};

fn fixture_bytes(path: &Path) -> Vec<u8> {
    let raw = fs::read(path).unwrap();
    if path.extension().is_some_and(|ext| ext == "base64") {
        base64::engine::general_purpose::STANDARD
            .decode(String::from_utf8(raw).unwrap().trim()).unwrap()
    } else {
        raw
    }
}

fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn write_new(path: &Path, bytes: &[u8]) {
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(path).unwrap();
    file.write_all(bytes).unwrap();
}

// Normalize only actual typed errors needed by the unchanged independent oracle.
// The public root-shape guard is deliberately not synthesized for this engine.
fn error_code(error: &JsonPreservedError) -> &'static str {
    match error {
        JsonPreservedError::DuplicateKey { .. } => "duplicate_decoded_key",
        JsonPreservedError::Utf8(_) => "invalid_utf8",
        _ => "internal_engine_error",
    }
}

fn emit_output(path: &Path, result: Result<Vec<u8>, JsonPreservedError>) -> Value {
    match result {
        Ok(bytes) => {
            write_new(path, &bytes);
            json!({ "file": path.file_name().unwrap().to_str().unwrap(),
                "exists": true, "bytes": bytes.len(), "sha256": digest(&bytes), "error": null })
        }
        Err(error) => json!({ "file": path.file_name().unwrap().to_str().unwrap(),
            "exists": path.exists(), "error": error.to_string(),
            "error_code": error_code(&error), "error_variant": format!("{error:?}") }),
    }
}

#[test]
fn emit_internal_json_engine_evidence() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let corpus = root.join("tests/acceptance/competitive/json-fidelity");
    let manifest_bytes = fs::read(corpus.join("manifest.json")).unwrap();
    let manifest: Value = serde_json::from_slice(&manifest_bytes).unwrap();
    let output = PathBuf::from(std::env::var_os("HOUSECAT_JSON_ENGINE_PROBE_OUTPUT")
        .expect("set an isolated fresh output directory"));
    assert!(output.is_absolute(), "output must be absolute");
    fs::create_dir_all(output.parent().unwrap()).unwrap();
    // Atomic creation rejects a directory that appeared after the runner's check.
    fs::create_dir(&output).expect("output must be fresh; never overwrite prior evidence");
    let limits = JsonPreservedLimits::default();
    let mut records = Vec::new();
    for case in manifest["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        assert!(!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
        let input = fixture_bytes(&corpus.join(case["input"].as_str().unwrap()));
        let input_name = format!("{id}.input.json");
        write_new(&output.join(&input_name), &input);
        let noop_path = output.join(format!("{id}.noop.output.json"));
        let edit_path = output.join(format!("{id}.edit.output.json"));
        let mut record = json!({ "case": id, "input_file": input_name,
            "input_sha256": digest(&input), "input_bytes": input.len(),
            "public_manifest_expected_error": case.get("expected_error"),
            "public_route_exercised": false });
        match JsonPreservedDocument::parse(&input, limits) {
            Err(error) => {
                record["engine_parse_outcome"] = json!("rejected");
                record["parse_error"] = json!(error.to_string());
                record["parse_error_code"] = json!(error_code(&error));
                record["parse_error_variant"] = json!(format!("{error:?}"));
            }
            Ok(document) => {
                record["engine_parse_outcome"] = json!("accepted");
                record["document_sha256"] = json!(document.sha256());
                record["string_units"] = json!(document.string_units().iter()
                    .map(|unit| json!({ "pointer": unit.pointer, "source": unit.source }))
                    .collect::<Vec<_>>());
                record["noop"] = emit_output(&noop_path, document.patched_bytes(&[]));
                if let Some(edit) = case.get("edit") {
                    let selector = edit["selector"].as_str().unwrap();
                    let expected_bytes = fixture_bytes(&corpus.join(edit["expected"].as_str().unwrap()));
                    // Value is used only to extract this one expected string. All
                    // numeric-tree comparisons belong to the Python Decimal oracle.
                    let expected: Value = serde_json::from_slice(expected_bytes
                        .strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&expected_bytes)).unwrap();
                    let target = expected.pointer(selector).and_then(Value::as_str)
                        .expect("manifest edit must identify an expected string");
                    let candidates: Vec<_> = document.string_units().iter()
                        .filter(|unit| unit.pointer == selector).collect();
                    record["edit_selection"] = json!({ "pointer": selector, "target": target,
                        "method": "exact JSON Pointer equality in internal engine string units",
                        "candidate_count": candidates.len(), "expected_fixture_sha256": digest(&expected_bytes) });
                    if candidates.len() == 1 {
                        let request = JsonStringEdit {
                            document_sha256: document.sha256().to_owned(),
                            pointer: selector.to_owned(),
                            expected_source: candidates[0].source.clone(),
                            replacement: target.to_owned(),
                        };
                        record["edit_selection"]["expected_source"] = json!(request.expected_source);
                        record["edit"] = emit_output(&edit_path, document.patched_bytes(&[request]));
                    } else {
                        record["edit_selection_error"] = json!("exact pointer missing or duplicated");
                    }
                }
            }
        }
        record["noop_output_exists"] = json!(noop_path.exists());
        record["edit_output_exists"] = json!(edit_path.exists());
        records.push(record);
    }
    let observed = json!({ "schema_version": 1, "scope": "internal_json_preserved_engine",
        "api": "JsonPreservedDocument::parse / patched_bytes", "public_route_exercised": false,
        "limits": format!("{limits:?}"), "manifest_sha256": digest(&manifest_bytes),
        "note": "Emission is not fidelity acceptance or public/native route evidence. Root-array/scalar outcomes describe engine admission only.",
        "cases": records });
    write_new(&output.join("engine-probe-observed.json"), &serde_json::to_vec_pretty(&observed).unwrap());
    println!("Internal JSON engine artifacts: {}", output.display());
}
