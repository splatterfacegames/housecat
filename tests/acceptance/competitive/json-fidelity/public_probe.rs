//! Reconstructed public-path probe. Emits evidence; passing means emission completed,
//! never that the JSON format meets its fidelity oracles.
use base64::Engine;
use housecat_core::{models::FileFormat, parser::{parse_file_by_format, write_file_by_format}};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, path::{Path, PathBuf}};

fn bytes(path: &Path) -> Vec<u8> {
    let raw = fs::read(path).unwrap();
    if path.extension().is_some_and(|ext| ext == "base64") {
        base64::engine::general_purpose::STANDARD
            .decode(String::from_utf8(raw).unwrap().trim()).unwrap()
    } else { raw }
}
fn digest(data: &[u8]) -> String { hex::encode(Sha256::digest(data)) }
fn output_record(path: &Path, result: housecat_core::parser::ParserResult<()>) -> Value {
    json!({"error": result.err().map(|e| e.to_string()), "exists": path.exists(),
        "sha256": fs::read(path).ok().map(|data| digest(&data))})
}

#[test]
fn emit_public_json_fidelity_evidence() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..\\..");
    let corpus = root.join("tests\\acceptance\\competitive\\json-fidelity");
    let manifest: Value = serde_json::from_slice(&fs::read(corpus.join("manifest.json")).unwrap()).unwrap();
    let output = PathBuf::from(std::env::var_os("HOUSECAT_JSON_PROBE_OUTPUT").expect("set isolated output directory"));
    assert!(!output.exists(), "output must be a fresh directory, never overwrite prior evidence");
    fs::create_dir_all(&output).unwrap();
    let mut records = Vec::new();
    for case in manifest["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        assert!(id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
        let input = bytes(&corpus.join(case["input"].as_str().unwrap()));
        let input_path = output.join(format!("{id}.input.json"));
        fs::write(&input_path, &input).unwrap();
        let mut record = json!({"case": id, "input_sha256": digest(&input)});
        match parse_file_by_format(&input_path, FileFormat::Json) {
            Err(error) => { record["parse_error"] = json!(error.to_string()); }
            Ok(mut parsed) => {
                record["segments"] = json!(parsed.segments.iter().map(|s| json!({"id": s.id, "source": s.source})).collect::<Vec<_>>());
                let noop_path = output.join(format!("{id}.noop.output.json"));
                record["noop"] = output_record(&noop_path, write_file_by_format(&noop_path, &parsed));
                if let Some(edit) = case.get("edit") {
                    let selector = edit["selector"].as_str().unwrap();
                    let source_json: Value = serde_json::from_slice(input.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&input)).unwrap();
                    let expected_bytes = bytes(&corpus.join(edit["expected"].as_str().unwrap()));
                    let expected: Value = serde_json::from_slice(expected_bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&expected_bytes)).unwrap();
                    let source = source_json.pointer(selector).and_then(Value::as_str).unwrap();
                    let target = expected.pointer(selector).and_then(Value::as_str).unwrap();
                    let candidates: Vec<usize> = parsed.segments.iter().enumerate().filter_map(|(i, s)| (s.source == source).then_some(i)).collect();
                    record["edit_selection"] = json!({"pointer": selector, "source": source, "target": target, "candidate_indices": candidates,
                        "method": "fixture-unique original source; not a claim of stable product pointer identity"});
                    if candidates.len() == 1 {
                        parsed.segments[candidates[0]].target = target.to_owned();
                        let edit_path = output.join(format!("{id}.edit.output.json"));
                        record["edit"] = output_record(&edit_path, write_file_by_format(&edit_path, &parsed));
                    } else { record["edit_selection_error"] = json!("source selection is ambiguous or missing"); }
                }
            }
        }
        records.push(record);
    }
    fs::write(output.join("probe-observed.json"), serde_json::to_vec_pretty(&records).unwrap()).unwrap();
    println!("JSON probe artifacts: {}", output.display());
}
