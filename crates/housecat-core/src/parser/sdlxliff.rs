//! SDL XLIFF (SDLXLIFF) parser
//!
//! Parses SDL Trados Studio XLIFF files with SDL-specific extensions.
//! SDLXLIFF extends XLIFF 1.2 with SDL namespace elements for:
//! - Segment confirmation status (sdl:conf)
//! - Translation origin (sdl:origin)
//! - Match percentage and metadata
//! - Revision tracking

use std::path::Path;

use super::{source_metadata, BilingualParser, ParsedFile, ParserError, ParserResult};
#[cfg(test)]
use crate::models::FileFormat;

#[path = "sdlxliff_preserved.rs"]
mod preserved;

/// Extended segment info for SDLXLIFF
#[derive(Debug, Clone, Default)]
pub struct SdlSegmentInfo {
    /// SDL confirmation status
    pub confirmation: Option<String>,
    /// Translation origin
    pub origin: Option<String>,
    /// Match percentage (0-100)
    pub match_percent: Option<u8>,
    /// Origin system (TM name, MT provider, etc.)
    pub origin_system: Option<String>,
    /// Whether segment is locked
    pub locked: bool,
    /// Previous source (for context match)
    pub previous_source: Option<String>,
    /// Next source (for context match)
    pub next_source: Option<String>,
}

/// SDL XLIFF parser
pub struct SdlXliffParser {
    /// Preserve inline tags
    pub preserve_tags: bool,
}

impl Default for SdlXliffParser {
    fn default() -> Self {
        Self {
            preserve_tags: true,
        }
    }
}

impl SdlXliffParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse SDLXLIFF through the scoped preservation scanner.
    fn parse_sdlxliff(&self, content: &str) -> ParserResult<ParsedFile> {
        if !self.preserve_tags {
            return Err(ParserError::Unsupported(
                "SDLXLIFF preservation requires inline-tag retention".to_string(),
            ));
        }
        preserved::parse_document(content)
    }
}

pub(super) fn restore_file_identity(
    properties: &std::collections::HashMap<String, String>,
) -> ParserResult<(Option<String>, Option<String>, String)> {
    let identity = preserved::restore_file_identity(properties)?;
    Ok((
        identity.source_lang,
        identity.target_lang,
        identity.original_file,
    ))
}

impl BilingualParser for SdlXliffParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let content = std::str::from_utf8(data).map_err(|error| {
            ParserError::Encoding(format!(
                "SDLXLIFF preservation requires valid UTF-8 input: {error}"
            ))
        })?;

        let mut parsed = self.parse_sdlxliff(content)?;
        parsed.metadata = source_metadata(content, parsed.metadata);
        Ok(parsed)
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        let template = file
            .metadata
            .properties
            .get(super::SOURCE_TEMPLATE_KEY)
            .filter(|template| !template.is_empty())
            .ok_or_else(|| {
                ParserError::InvalidFormat(
                    "SDLXLIFF export requires the imported source template".to_string(),
                )
            })?;
        preserved::write_file(path, file, template)
    }

    fn extensions(&self) -> &[&str] {
        &["sdlxliff"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESERVED_FIXTURE: &str = include_str!(
        "../../../../tests/acceptance/competitive/bilingual/sdlxliff-preserved-v1.sdlxliff"
    );
    const PRESERVED_SINGLE_EDIT: &str = include_str!(
        "../../../../tests/acceptance/competitive/bilingual/sdlxliff-preserved-v1.single-edit.sdlxliff"
    );

    fn output_path(directory: &tempfile::TempDir, name: &str) -> std::path::PathBuf {
        directory.path().join(name)
    }

    fn write_oracle_artifact(parser: &SdlXliffParser, name: &str, file: &ParsedFile) {
        let Some(directory) = std::env::var_os("HOUSECAT_SDLXLIFF_ORACLE_DIR") else {
            return;
        };
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).unwrap();
        parser.write_file(&directory.join(name), file).unwrap();
    }

    const SDLXLIFF_SAMPLE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2" 
       xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0">
  <file source-language="en-US" target-language="ja-JP" datatype="plaintext" original="test.docx">
    <body>
      <trans-unit id="1">
        <source>Hello World</source>
        <target>こんにちは世界</target>
        <sdl:seg-defs>
          <sdl:seg id="1" conf="Translated" origin="tm" percent="100"/>
        </sdl:seg-defs>
      </trans-unit>
      <trans-unit id="2">
        <source>Goodbye</source>
        <target>さようなら</target>
        <sdl:seg-defs>
          <sdl:seg id="2" conf="Draft" origin="interactive"/>
        </sdl:seg-defs>
      </trans-unit>
    </body>
  </file>
</xliff>"#;

    #[test]
    fn test_parse_sdlxliff() {
        let parser = SdlXliffParser::new();
        let result = parser.parse_bytes(SDLXLIFF_SAMPLE.as_bytes()).unwrap();

        assert_eq!(result.source_lang, Some("en-US".to_string()));
        assert_eq!(result.target_lang, Some("ja-JP".to_string()));
        assert_eq!(result.format, FileFormat::SdlXliff);
        assert!(!result.segments.is_empty());
    }

    const SDLXLIFF_WITH_MRK: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2" 
       xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0">
  <file source-language="en" target-language="de" datatype="plaintext" original="test.txt">
    <body>
      <trans-unit id="tu1">
        <source><mrk mtype="seg" mid="1">First sentence.</mrk> <mrk mtype="seg" mid="2">Second sentence.</mrk></source>
        <target><mrk mtype="seg" mid="1">Erster Satz.</mrk> <mrk mtype="seg" mid="2">Zweiter Satz.</mrk></target>
      </trans-unit>
    </body>
  </file>
</xliff>"#;

    #[test]
    fn test_parse_sdlxliff_with_mrk() {
        let parser = SdlXliffParser::new();
        let result = parser.parse_bytes(SDLXLIFF_WITH_MRK.as_bytes()).unwrap();

        assert_eq!(result.source_lang, Some("en".to_string()));
        assert_eq!(result.target_lang, Some("de".to_string()));
        // Should extract segments from mrk elements
        assert_eq!(result.segments.len(), 2);
        assert_eq!(result.segments[0].source, "First sentence.");
        assert_eq!(result.segments[0].target, "Erster Satz.");
        assert_eq!(result.segments[1].source, "Second sentence.");
    }

    const SDLXLIFF_LOCKED_NO_TARGET: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2"
       xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0">
  <file source-language="en-US" target-language="de-DE" datatype="x-sdlfilterframework2" original="doc.docx">
    <body>
      <trans-unit id="ctx-1" translate="no">
        <source>Document title</source>
        <sdl:seg-defs>
          <sdl:seg id="0" locked="true"/>
        </sdl:seg-defs>
      </trans-unit>
      <trans-unit id="tu-1">
        <source>Body text</source>
        <target>Körpertext</target>
      </trans-unit>
    </body>
  </file>
</xliff>"#;

    #[test]
    fn test_parse_sdlxliff_translate_no_without_target() {
        let parser = SdlXliffParser::new();
        let result = parser.parse_bytes(SDLXLIFF_LOCKED_NO_TARGET.as_bytes()).unwrap();

        assert_eq!(result.segments.len(), 1);
        assert_eq!(result.segments[0].source, "Body text");
        assert_eq!(result.segments[0].target, "Körpertext");
    }

    #[test]
    fn test_parse_sdlxliff_with_bom() {
        let parser = SdlXliffParser::new();
        let mut bommed = b"\xef\xbb\xbf".to_vec();
        bommed.extend_from_slice(SDLXLIFF_SAMPLE.as_bytes());
        let result = parser.parse_bytes(&bommed).unwrap();

        assert!(!result.segments.is_empty());
        assert_eq!(result.segments[0].source, "Hello World");
    }

    #[test]
    fn export_rejects_unbound_sdl_origin_change() {
        let parser = SdlXliffParser::new();
        let mut parsed = parser.parse_bytes(SDLXLIFF_SAMPLE.as_bytes()).unwrap();
        parsed.segments[0]
            .properties
            .insert("sdl:origin".to_string(), "manual".to_string());
        let path =
            std::env::temp_dir().join(format!("housecat-sdlxliff-{}.xlf", uuid::Uuid::new_v4()));
        let error = parser.write_file(&path, &parsed).unwrap_err();
        assert!(error
            .to_string()
            .contains("changing SDLXLIFF property sdl:origin"));
        assert!(!path.exists());
    }

    #[test]
    fn parses_multiple_mrk_segments_with_distinct_status_and_matching_targets() {
        let input = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0">
 <file original="multi.txt" source-language="en" target-language="ja"><body><trans-unit id="tu1">
  <sdl:seg-defs><sdl:seg id="1" conf="Translated"/><sdl:seg id="2" conf="Draft"/></sdl:seg-defs>
  <seg-source><mrk mtype="seg" mid="1">First</mrk><mrk mtype="seg" mid="2">Second</mrk></seg-source>
  <target><mrk mtype="seg" mid="2">二番</mrk><mrk mtype="seg" mid="1">一番</mrk></target>
 </trans-unit></body></file></xliff>"#;
        let parsed = SdlXliffParser::new().parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.segments.len(), 2);
        assert_eq!(parsed.segments[0].source, "First");
        assert_eq!(parsed.segments[0].target, "一番");
        assert_eq!(parsed.segments[0].state.as_deref(), Some("Translated"));
        assert_eq!(parsed.segments[1].source, "Second");
        assert_eq!(parsed.segments[1].target, "二番");
        assert_eq!(parsed.segments[1].state.as_deref(), Some("Draft"));
    }

    #[test]
    fn exports_multiple_mrk_targets_by_mid_when_target_order_differs() {
        let input = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0">
 <file original="multi.txt" source-language="en" target-language="ja"><body><trans-unit id="tu1">
  <sdl:seg-defs><sdl:seg id="1" conf="Translated"/><sdl:seg id="2" conf="Draft"/></sdl:seg-defs>
  <seg-source><mrk mtype="seg" mid="1">First</mrk><mrk mtype="seg" mid="2">Second</mrk></seg-source>
  <target><mrk mtype="seg" mid="2">二番</mrk><mrk mtype="seg" mid="1">一番</mrk></target>
 </trans-unit></body></file></xliff>"#;
        let parser = SdlXliffParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        parsed.segments[0].target = "FIRST EDIT".into();
        parsed.segments[1].target = "SECOND EDIT".into();
        let path = std::env::temp_dir().join(format!(
            "housecat-sdl-mrk-{}.sdlxliff",
            uuid::Uuid::new_v4()
        ));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        let second = output.find("mid=\"2\"").unwrap();
        let first = output.find("mid=\"1\"").unwrap();
        assert!(output[second..].contains("SECOND EDIT"));
        assert!(output[first..].contains("FIRST EDIT"));
    }

    #[test]
    fn preserved_fixture_import_exposes_scoped_metadata_and_exact_noop() {
        let parser = SdlXliffParser::new();
        let parsed = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
        assert_eq!(parsed.segments.len(), 2);
        assert_eq!(parsed.segments[0].id.as_deref(), Some("m1"));
        assert_eq!(
            parsed.segments[0].state.as_deref(),
            Some("ApprovedTranslation")
        );
        assert_eq!(
            parsed.segments[0].notes,
            ["Locked wording is client-approved."]
        );
        assert_eq!(
            parsed.segments[0]
                .properties
                .get("sdl:locked")
                .map(String::as_str),
            Some("true")
        );
        assert_eq!(parsed.segments[1].id.as_deref(), Some("m2"));
        assert_eq!(parsed.segments[1].state.as_deref(), Some("Translated"));
        assert!(parsed.segments[1].target.contains("ph-user"));
        assert_eq!(
            parsed.segments[1]
                .properties
                .get("sdl:origin-system")
                .map(String::as_str),
            Some("translator")
        );
        assert!(parsed
            .segments
            .iter()
            .all(|segment| segment.properties.contains_key(preserved::BINDING_KEY)));

        let directory = tempfile::tempdir().unwrap();
        let output = output_path(&directory, "noop.sdlxliff");
        parser.write_file(&output, &parsed).unwrap();
        assert_eq!(
            std::fs::read(&output).unwrap(),
            PRESERVED_FIXTURE.as_bytes()
        );
        write_oracle_artifact(&parser, "product-noop.sdlxliff", &parsed);
    }

    #[test]
    fn database_projection_restores_persisted_sdl_file_identity() {
        let parser = SdlXliffParser::new();
        let parsed = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
        let projected = super::super::parsed_file_with_preserved_metadata(
            parsed.segments.clone(),
            FileFormat::SdlXliff,
            "database-row-name.sdlxliff",
            &parsed.metadata.properties,
        )
        .unwrap();

        assert_eq!(projected.source_lang.as_deref(), Some("en-US"));
        assert_eq!(projected.target_lang.as_deref(), Some("ja-JP"));
        assert_eq!(
            projected.metadata.original_file.as_deref(),
            Some("client/source/readme.txt")
        );
        let directory = tempfile::tempdir().unwrap();
        let output = output_path(&directory, "database-projection.sdlxliff");
        parser.write_file(&output, &projected).unwrap();
        assert_eq!(std::fs::read_to_string(output).unwrap(), PRESERVED_FIXTURE);
    }

    #[test]
    fn legacy_database_projection_derives_sdl_identity_from_persisted_template() {
        let parser = SdlXliffParser::new();
        let parsed = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
        let mut legacy_properties = parsed.metadata.properties.clone();
        legacy_properties.remove(preserved::FILE_IDENTITY_KEY);

        let projected = super::super::parsed_file_with_preserved_metadata(
            parsed.segments,
            FileFormat::SdlXliff,
            "database-row-name.sdlxliff",
            &legacy_properties,
        )
        .unwrap();
        assert_eq!(projected.source_lang.as_deref(), Some("en-US"));
        assert_eq!(projected.target_lang.as_deref(), Some("ja-JP"));
        assert_eq!(
            projected.metadata.original_file.as_deref(),
            Some("client/source/readme.txt")
        );
        let directory = tempfile::tempdir().unwrap();
        let output = output_path(&directory, "legacy-database-projection.sdlxliff");
        parser.write_file(&output, &projected).unwrap();
        assert_eq!(std::fs::read_to_string(output).unwrap(), PRESERVED_FIXTURE);
    }

    #[test]
    fn database_projection_rejects_malformed_or_unknown_sdl_identity() {
        let parser = SdlXliffParser::new();
        let parsed = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();

        for invalid_identity in [
            "{".to_string(),
            r#"{"schema_version":2,"source_lang":"en-US","target_lang":"ja-JP","original_file":"client/source/readme.txt"}"#.to_string(),
            r#"{"schema_version":1,"source_lang":"en-US","target_lang":"ja-JP","original_file":"client/source/readme.txt","unexpected":true}"#.to_string(),
        ] {
            let mut properties = parsed.metadata.properties.clone();
            properties.insert(preserved::FILE_IDENTITY_KEY.to_string(), invalid_identity);
            let error = super::super::parsed_file_with_preserved_metadata(
                parsed.segments.clone(),
                FileFormat::SdlXliff,
                "database-row-name.sdlxliff",
                &properties,
            )
            .unwrap_err();
            assert!(matches!(error, ParserError::InvalidFormat(_)));
        }
    }

    #[test]
    fn database_projection_requires_identity_evidence_and_rejects_template_mismatch() {
        let parser = SdlXliffParser::new();
        let parsed = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();

        let missing_error = super::super::parsed_file_with_preserved_metadata(
            parsed.segments.clone(),
            FileFormat::SdlXliff,
            "database-row-name.sdlxliff",
            &Default::default(),
        )
        .unwrap_err();
        assert!(matches!(missing_error, ParserError::InvalidFormat(_)));

        let mut mismatched_properties = parsed.metadata.properties.clone();
        let mismatched_identity = mismatched_properties[preserved::FILE_IDENTITY_KEY]
            .replace("client/source/readme.txt", "client/source/other.txt");
        mismatched_properties.insert(
            preserved::FILE_IDENTITY_KEY.to_string(),
            mismatched_identity,
        );
        let mismatched = super::super::parsed_file_with_preserved_metadata(
            parsed.segments.clone(),
            FileFormat::SdlXliff,
            "database-row-name.sdlxliff",
            &mismatched_properties,
        )
        .unwrap();
        let directory = tempfile::tempdir().unwrap();
        let output = output_path(&directory, "mismatched-identity.sdlxliff");
        std::fs::write(&output, "sentinel").unwrap();
        let error = parser.write_file(&output, &mismatched).unwrap_err();
        assert!(matches!(error, ParserError::InvalidFormat(_)));
        assert_eq!(std::fs::read_to_string(&output).unwrap(), "sentinel");

        let mut no_template_properties = parsed.metadata.properties.clone();
        no_template_properties.remove(super::super::SOURCE_TEMPLATE_KEY);
        let no_template = super::super::parsed_file_with_preserved_metadata(
            parsed.segments,
            FileFormat::SdlXliff,
            "database-row-name.sdlxliff",
            &no_template_properties,
        )
        .unwrap();
        let error = parser.write_file(&output, &no_template).unwrap_err();
        assert!(matches!(error, ParserError::InvalidFormat(_)));
        assert_eq!(std::fs::read_to_string(output).unwrap(), "sentinel");
    }

    #[test]
    fn preserved_fixture_edits_only_unlocked_reversed_target() {
        let parser = SdlXliffParser::new();
        let mut parsed = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
        parsed.segments[1].target =
            "ユーザー <x id=\"ph-user\" ctype=\"x-placeholder\"/> のサインイン状態を保持します。"
                .to_string();

        let directory = tempfile::tempdir().unwrap();
        let output = output_path(&directory, "edited.sdlxliff");
        parser.write_file(&output, &parsed).unwrap();
        assert_eq!(
            std::fs::read(&output).unwrap(),
            PRESERVED_SINGLE_EDIT.as_bytes()
        );
        write_oracle_artifact(&parser, "product-single-edit.sdlxliff", &parsed);
    }

    #[test]
    fn locked_target_rejects_without_creating_or_replacing_output() {
        let parser = SdlXliffParser::new();
        let mut parsed = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
        parsed.segments[0].target =
            "<g id=\"fmt-bold\" ctype=\"bold\">保存済み</g>を押します。".to_string();
        let directory = tempfile::tempdir().unwrap();
        let absent = output_path(&directory, "absent.sdlxliff");
        let error = parser.write_file(&absent, &parsed).unwrap_err();
        assert!(error.to_string().contains("is locked"));
        assert!(!absent.exists());

        let sentinel = output_path(&directory, "sentinel.sdlxliff");
        std::fs::write(&sentinel, b"sentinel").unwrap();
        parser.write_file(&sentinel, &parsed).unwrap_err();
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"sentinel");
    }

    #[test]
    fn empty_target_is_exact_on_noop_and_can_be_filled_or_cleared() {
        let input = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2">
<file original="empty.txt" source-language="en" target-language="ja"><body><trans-unit id="u">
<sdl:seg-defs><sdl:seg id="m" conf="Draft" locked="false"/></sdl:seg-defs>
<seg-source><mrk mtype="seg" mid="m">Hello <x id="code" ctype="x-placeholder"/></mrk></seg-source>
<target><mrk mtype="seg" mid="m"></mrk></target>
</trans-unit></body></file></xliff>"#;
        let parser = SdlXliffParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        assert!(parsed.segments[0].target.is_empty());
        let directory = tempfile::tempdir().unwrap();
        let noop = output_path(&directory, "empty-noop.sdlxliff");
        parser.write_file(&noop, &parsed).unwrap();
        assert_eq!(std::fs::read(&noop).unwrap(), input.as_bytes());

        parsed.segments[0].target =
            "こんにちは <x id=\"code\" ctype=\"x-placeholder\"/>".to_string();
        let filled = output_path(&directory, "filled.sdlxliff");
        parser.write_file(&filled, &parsed).unwrap();
        let reparsed = parser.parse_file(&filled).unwrap();
        assert_eq!(reparsed.segments[0].target, parsed.segments[0].target);

        let mut coded = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
        coded.segments[1].target.clear();
        let cleared = output_path(&directory, "cleared.sdlxliff");
        parser.write_file(&cleared, &coded).unwrap();
        assert!(parser.parse_file(&cleared).unwrap().segments[1]
            .target
            .is_empty());
    }

    #[test]
    fn self_closing_segment_marker_keeps_typed_mid_and_rejects_fill() {
        let input = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="empty-marker.txt"><body><trans-unit id="u"><seg-source><mrk mtype="seg" mid="m"/></seg-source><target><mrk mtype="seg" mid="m"/></target></trans-unit></body></file></xliff>"#;
        let parser = SdlXliffParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.segments[0].id.as_deref(), Some("m"));
        assert!(parsed.segments[0].properties[preserved::BINDING_KEY].contains("\"mrk_mid\":\"m\""));

        let directory = tempfile::tempdir().unwrap();
        let noop = output_path(&directory, "self-closing-noop.sdlxliff");
        parser.write_file(&noop, &parsed).unwrap();
        assert_eq!(std::fs::read(&noop).unwrap(), input.as_bytes());

        parsed.segments[0].target = "filled".to_string();
        let rejected = output_path(&directory, "self-closing-fill.sdlxliff");
        let error = parser.write_file(&rejected, &parsed).unwrap_err();
        assert!(error.to_string().contains("self-closing SDLXLIFF target"));
        assert!(!rejected.exists());
    }

    #[test]
    fn scoped_binding_allows_same_mid_in_distinct_units_and_files() {
        let input = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2">
<file original="a.txt" source-language="en" target-language="ja"><body><trans-unit id="same"><seg-source><mrk mtype="seg" mid="m">A</mrk></seg-source><target><mrk mtype="seg" mid="m">甲</mrk></target></trans-unit></body></file>
<file original="b.txt" source-language="en" target-language="ja"><body><trans-unit id="same"><seg-source><mrk mtype="seg" mid="m">B</mrk></seg-source><target><mrk mtype="seg" mid="m">乙</mrk></target></trans-unit></body></file>
</xliff>"#;
        let parser = SdlXliffParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.source_lang.as_deref(), Some("en"));
        assert_eq!(parsed.target_lang.as_deref(), Some("ja"));
        assert_eq!(parsed.metadata.original_file.as_deref(), Some("a.txt"));
        assert_eq!(
            parsed
                .segments
                .iter()
                .map(|value| value.id.as_deref())
                .collect::<Vec<_>>(),
            [Some("m"), Some("m")]
        );
        assert_eq!(
            parsed
                .segments
                .iter()
                .map(|value| value.target.as_str())
                .collect::<Vec<_>>(),
            ["甲", "乙"]
        );
        parsed.segments[1].target = "第二".to_string();
        let directory = tempfile::tempdir().unwrap();
        let output = output_path(&directory, "scoped.sdlxliff");
        parser.write_file(&output, &parsed).unwrap();
        let reparsed = parser.parse_file(&output).unwrap();
        assert_eq!(reparsed.segments[0].target, "甲");
        assert_eq!(reparsed.segments[1].target, "第二");
    }

    #[test]
    fn multiple_files_with_conflicting_languages_are_rejected() {
        let input = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2">
<file original="a.txt" source-language="en" target-language="ja"><body><trans-unit id="a"><source>A</source><target>甲</target></trans-unit></body></file>
<file original="b.txt" source-language="de" target-language="ja"><body><trans-unit id="b"><source>B</source><target>乙</target></trans-unit></body></file>
</xliff>"#;
        let error = SdlXliffParser::new()
            .parse_bytes(input.as_bytes())
            .unwrap_err();
        assert!(matches!(error, ParserError::Unsupported(_)));
        assert!(error.to_string().contains("multiple SDLXLIFF source languages"));
    }

    #[test]
    fn typed_binding_distinguishes_unsegmented_unit_from_mrk_selector() {
        let input = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2">
<file original="plain-and-segmented.txt"><body>
<trans-unit id="shared"><source>Plain</source><target>平文</target></trans-unit>
<trans-unit id="segmented"><seg-source><mrk mtype="seg" mid="shared">Marked</mrk></seg-source><target><mrk mtype="seg" mid="shared">区分</mrk></target></trans-unit>
</body></file></xliff>"#;
        let parser = SdlXliffParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.segments.len(), 2);
        assert!(parsed.segments[0].properties[preserved::BINDING_KEY].contains("\"mrk_mid\":null"));
        assert!(parsed.segments[1].properties[preserved::BINDING_KEY]
            .contains("\"mrk_mid\":\"shared\""));

        parsed.segments[0].target = "平文編集".to_string();
        parsed.segments[1].target = "区分編集".to_string();
        let directory = tempfile::tempdir().unwrap();
        let output = output_path(&directory, "plain-and-segmented.sdlxliff");
        parser.write_file(&output, &parsed).unwrap();
        let reparsed = parser.parse_file(&output).unwrap();
        assert_eq!(reparsed.segments[0].target, "平文編集");
        assert_eq!(reparsed.segments[1].target, "区分編集");
    }

    #[test]
    fn duplicate_or_missing_structural_identity_is_rejected() {
        let duplicate = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><seg-source><mrk mtype="seg" mid="m">A</mrk><mrk mtype="seg" mid="m">B</mrk></seg-source><target><mrk mtype="seg" mid="m">甲</mrk></target></trans-unit></body></file></xliff>"#;
        let missing_unit = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit><source>A</source><target>甲</target></trans-unit></body></file></xliff>"#;
        let missing_mid = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><seg-source><mrk mtype="seg">A</mrk></seg-source><target><mrk mtype="seg" mid="m">甲</mrk></target></trans-unit></body></file></xliff>"#;
        let missing_file = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file><body><trans-unit id="u"><source>A</source><target>甲</target></trans-unit></body></file></xliff>"#;
        let duplicate_unit = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>A</source><target>甲</target></trans-unit><trans-unit id="u"><source>B</source><target>乙</target></trans-unit></body></file></xliff>"#;
        let duplicate_file = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>A</source><target>甲</target></trans-unit></body></file><file original="a"><body><trans-unit id="v"><source>B</source><target>乙</target></trans-unit></body></file></xliff>"#;
        let parser = SdlXliffParser::new();
        for input in [
            duplicate,
            missing_unit,
            missing_mid,
            missing_file,
            duplicate_unit,
            duplicate_file,
        ] {
            assert!(matches!(
                parser.parse_bytes(input.as_bytes()),
                Err(ParserError::InvalidFormat(_))
            ));
        }
    }

    #[test]
    fn malformed_binding_and_inline_edits_preserve_existing_destination() {
        let parser = SdlXliffParser::new();
        let directory = tempfile::tempdir().unwrap();
        let output = output_path(&directory, "sentinel.sdlxliff");
        let sentinel = b"existing-client-artifact";

        for binding in ["{".to_string(), {
            let parsed = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
            parsed.segments[1].properties[preserved::BINDING_KEY].replacen(
                "\"schema_version\":1",
                "\"schema_version\":2",
                1,
            )
        }] {
            let mut malformed_binding = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
            malformed_binding.segments[1]
                .properties
                .insert(preserved::BINDING_KEY.to_string(), binding);
            std::fs::write(&output, sentinel).unwrap();
            parser.write_file(&output, &malformed_binding).unwrap_err();
            assert_eq!(std::fs::read(&output).unwrap(), sentinel);
        }

        let mut source_edit = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
        source_edit.segments[1].source.push_str(" changed");
        std::fs::write(&output, sentinel).unwrap();
        parser.write_file(&output, &source_edit).unwrap_err();
        assert_eq!(std::fs::read(&output).unwrap(), sentinel);

        let mut metadata_edit = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
        metadata_edit.target_lang = None;
        std::fs::write(&output, sentinel).unwrap();
        parser.write_file(&output, &metadata_edit).unwrap_err();
        assert_eq!(std::fs::read(&output).unwrap(), sentinel);

        for target in [
            "ユーザー <x id=\"wrong\" ctype=\"x-placeholder\"/> を維持します。",
            "ユーザー <g id=\"ph-user\" ctype=\"x-placeholder\">broken",
            "ユーザー <evil:x id=\"ph-user\"/> を維持します。",
            "ユーザー <x id=\"ph-user\"/><x id=\"ph-user\"/> を維持します。",
        ] {
            let mut parsed = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
            parsed.segments[1].target = target.to_string();
            std::fs::write(&output, sentinel).unwrap();
            parser.write_file(&output, &parsed).unwrap_err();
            assert_eq!(std::fs::read(&output).unwrap(), sentinel);
        }
    }

    #[test]
    fn native_code_payload_is_immutable_but_container_text_is_editable() {
        let parser = SdlXliffParser::new();
        let directory = tempfile::tempdir().unwrap();
        let sentinel_path = output_path(&directory, "native-code.sdlxliff");
        let sentinel = b"existing-client-artifact";
        let ph = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="native-code.txt"><body><trans-unit id="u"><source><ph id="p">&lt;br/&gt;</ph></source><target><ph id="p">&lt;br/&gt;</ph></target></trans-unit></body></file></xliff>"#;
        let paired = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="paired-code.txt"><body><trans-unit id="u"><source><bpt id="b" rid="r">&lt;b&gt;</bpt>source<ept id="e" rid="r">&lt;/b&gt;</ept></source><target><bpt id="b" rid="r">&lt;b&gt;</bpt>target<ept id="e" rid="r">&lt;/b&gt;</ept></target></trans-unit></body></file></xliff>"#;
        for (input, edit) in [
            (ph, "<ph id=\"p\">DESTROYED</ph>"),
            (
                paired,
                "<bpt id=\"b\" rid=\"r\">DESTROYED</bpt>target<ept id=\"e\" rid=\"r\"></b></ept>",
            ),
            (
                paired,
                "<bpt id=\"b\" rid=\"r\"><b></bpt>target<ept id=\"e\" rid=\"r\">DESTROYED</ept>",
            ),
        ] {
            let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
            parsed.segments[0].target = edit.to_string();
            std::fs::write(&sentinel_path, sentinel).unwrap();
            let error = parser.write_file(&sentinel_path, &parsed).unwrap_err();
            assert!(error.to_string().contains("inline code graph"));
            assert_eq!(std::fs::read(&sentinel_path).unwrap(), sentinel);
        }

        let native_text = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="native-text.txt"><body><trans-unit id="u"><source><ph id="p">&lt;br/&gt;</ph> hello</source><target><ph id="p">&lt;br/&gt;</ph> old</target></trans-unit></body></file></xliff>"#;
        let mut parsed = parser.parse_bytes(native_text.as_bytes()).unwrap();
        parsed.segments[0].target = "<ph id=\"p\"><br/></ph> changed".to_string();
        let native_text_path = output_path(&directory, "native-text.sdlxliff");
        parser.write_file(&native_text_path, &parsed).unwrap();
        assert_eq!(
            parser.parse_file(&native_text_path).unwrap().segments[0].target,
            parsed.segments[0].target
        );

        let container = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="container.txt"><body><trans-unit id="u"><source><g id="g">source text</g></source><target><g id="g">old target</g></target></trans-unit></body></file></xliff>"#;
        let mut parsed = parser.parse_bytes(container.as_bytes()).unwrap();
        parsed.segments[0].target = "<g id=\"g\">translated text</g>".to_string();
        let container_path = output_path(&directory, "container.sdlxliff");
        parser.write_file(&container_path, &parsed).unwrap();
        assert_eq!(
            parser.parse_file(&container_path).unwrap().segments[0].target,
            parsed.segments[0].target
        );
    }

    /// A Trados file whose target carries comments: `<mrk mtype="x-sdl-comment">`
    /// inside the segment markers, defined in `doc-info`, as Trados Studio
    /// writes them. Translating its lines keeps every comment.
    const COMMENTED: &str = r#"<?xml version="1.0" encoding="utf-8"?><xliff xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" xmlns="urn:oasis:names:tc:xliff:document:1.2" version="1.2" sdl:version="1.0"><doc-info xmlns="http://sdl.com/FileTypes/SdlXliff/1.0"><cmt-defs><cmt-def id="c-part"><Comments><Comment severity="Low" user="reviewer" date="2020-02-25T10:34:00Z" version="1.0">Check the term</Comment></Comments></cmt-def><cmt-def id="c-whole"><Comments><Comment severity="Medium" user="reviewer" date="2020-02-25T10:35:00Z" version="1.0">Too long</Comment></Comments></cmt-def><cmt-def id="c-source"><Comments><Comment severity="Low" user="author" date="2020-02-25T10:36:00Z" version="1.0">Source note</Comment></Comments></cmt-def></cmt-defs></doc-info><file original="quotes.docx" source-language="en-US" target-language="it-IT" datatype="x-sdlfilterframework2"><header/><body><trans-unit id="u1"><source>If you build a <mrk mtype="x-sdl-comment" sdl:cid="c-source">product</mrk> they will come. You will need a bigger boat.</source><seg-source><mrk mtype="seg" mid="1">If you build a <mrk mtype="x-sdl-comment" sdl:cid="c-source">product</mrk> they will come.</mrk> <mrk mtype="seg" mid="2">You will need a bigger boat.</mrk></seg-source><target><mrk mtype="seg" mid="1">Se si crea un <mrk mtype="x-sdl-comment" sdl:cid="c-part">prodotto </mrk>che verrà.</mrk> <mrk mtype="seg" mid="2"><mrk mtype="x-sdl-comment" sdl:cid="c-whole">Avrai bisogno di una barca più grande.</mrk></mrk></target><sdl:seg-defs><sdl:seg id="1" conf="Translated"/><sdl:seg id="2" conf="Translated"/></sdl:seg-defs></trans-unit></body></file></xliff>"#;

    #[test]
    fn translating_lines_with_trados_comments_keeps_every_comment() {
        let parser = SdlXliffParser::new();
        let directory = tempfile::tempdir().unwrap();
        let parsed = parser.parse_bytes(COMMENTED.as_bytes()).unwrap();
        assert_eq!(parsed.segments.len(), 2);

        // Untouched, it is the same file.
        let untouched = output_path(&directory, "untouched.sdlxliff");
        parser.write_file(&untouched, &parsed).unwrap();
        assert_eq!(std::fs::read_to_string(&untouched).unwrap(), COMMENTED);

        // Both lines retranslated without the comment markup: each comment
        // now covers its line's new text, and every definition is still used.
        let mut edited = parsed.clone();
        edited.segments[0].target = "Costruiscilo e verranno.".to_string();
        edited.segments[1].target = "Serve una barca più grande.".to_string();
        let output = output_path(&directory, "translated.sdlxliff");
        parser.write_file(&output, &edited).unwrap();
        let written = std::fs::read_to_string(&output).unwrap();
        assert!(written.contains(r#"<mrk mtype="seg" mid="1"><mrk mtype="x-sdl-comment" sdl:cid="c-part">Costruiscilo e verranno.</mrk></mrk>"#), "{written}");
        assert!(written.contains(r#"<mrk mtype="seg" mid="2"><mrk mtype="x-sdl-comment" sdl:cid="c-whole">Serve una barca più grande.</mrk></mrk>"#), "{written}");
        for id in ["c-part", "c-whole", "c-source"] {
            assert!(written.contains(&format!("<cmt-def id=\"{id}\">")), "{id} definition lost");
            assert!(written.contains(&format!("sdl:cid=\"{id}\"")), "{id} reference lost");
        }
        // Outside the two targets, every byte is the original's.
        let start = COMMENTED.find("<target>").unwrap();
        let end = COMMENTED.find("</target>").unwrap();
        assert_eq!(&written[..start], &COMMENTED[..start]);
        let tail = &COMMENTED[end..];
        assert!(written.ends_with(tail));
        let reread = parser.parse_file(&output).unwrap();
        assert!(reread.segments[0].target.contains("Costruiscilo e verranno."));
        assert!(reread.segments[0].target.contains("x-sdl-comment"));

        // A translator who keeps a comment marker where it belongs gets it
        // exactly where they put it.
        let mut placed = parsed.clone();
        placed.segments[0].target =
            r#"Se costruisci un <mrk mtype="x-sdl-comment" sdl:cid="c-part">prodotto</mrk>, verranno."#.to_string();
        let placed_path = output_path(&directory, "placed.sdlxliff");
        parser.write_file(&placed_path, &placed).unwrap();
        assert_eq!(parser.parse_file(&placed_path).unwrap().segments[0].target, placed.segments[0].target);

        // One copied from the source (F9) is not the target's own comment:
        // that one still wraps the line, so neither is lost.
        let mut copied = parsed.clone();
        copied.segments[0].target =
            r#"Se costruisci un <mrk mtype="x-sdl-comment" sdl:cid="c-source">prodotto</mrk>, verranno."#.to_string();
        let copied_path = output_path(&directory, "copied.sdlxliff");
        parser.write_file(&copied_path, &copied).unwrap();
        let target = parser.parse_file(&copied_path).unwrap().segments[0].target.clone();
        assert!(target.starts_with(r#"<mrk mtype="x-sdl-comment" sdl:cid="c-part">"#), "{target}");
        assert!(target.contains(r#"sdl:cid="c-source""#), "{target}");
    }

    #[test]
    fn imported_element_named_root_is_not_treated_as_synthetic_wrapper() {
        let input = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="root-collision.txt"><body><trans-unit id="u"><source><root><x id="p"/></root></source><target><root><x id="p"/></root></target></trans-unit></body></file></xliff>"#;
        let parser = SdlXliffParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        parsed.segments[0].target = "<x id=\"p\"/>".to_string();
        let directory = tempfile::tempdir().unwrap();
        let output = output_path(&directory, "root-collision.sdlxliff");
        let sentinel = b"existing-client-artifact";
        std::fs::write(&output, sentinel).unwrap();
        let error = parser.write_file(&output, &parsed).unwrap_err();
        assert!(error.to_string().contains("unsupported inline construct"));
        assert_eq!(std::fs::read(&output).unwrap(), sentinel);
    }

    #[test]
    fn invalid_xml_character_edit_rejects_before_publish() {
        let parser = SdlXliffParser::new();
        let mut parsed = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
        parsed.segments[1].target = "new\0text".to_string();
        let directory = tempfile::tempdir().unwrap();
        let output = output_path(&directory, "nul-target.sdlxliff");
        let sentinel = b"existing-client-artifact";
        std::fs::write(&output, sentinel).unwrap();
        let error = parser.write_file(&output, &parsed).unwrap_err();
        assert!(matches!(
            error,
            ParserError::Xml(_) | ParserError::InvalidFormat(_)
        ));
        assert_eq!(std::fs::read(&output).unwrap(), sentinel);
    }

    #[test]
    fn strict_xml_preflight_rejects_reviewer_malformed_document_corpus() {
        let missing_root_close = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>hello</source><target>old</target></trans-unit></body></file>"#;
        let extra_root = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>hello</source><target>old</target></trans-unit></body></file></xliff><extra/>"#;
        let undefined_entity = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>hello</source><target>old</target></trans-unit></body><opaque>&undefined;</opaque></file></xliff>"#;
        let reference_control = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>hello</source><target>&#1;</target></trans-unit></body></file></xliff>"#;
        let reference_noncharacter = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>hello</source><target>&#xFFFE;</target></trans-unit></body></file></xliff>"#;
        let bad_comment = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>hello</source><target>old</target></trans-unit></body><!-- bad -- comment --></file></xliff>"#;
        let invalid_name = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>hello</source><target>old</target></trans-unit></body><1bad/></file></xliff>"#;
        let undeclared_attribute_prefix = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>hello</source><target evil:a="b">old</target></trans-unit></body></file></xliff>"#;
        let duplicate_expanded_attribute = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>hello</source><target xmlns:a="urn:test" xmlns:b="urn:test" a:x="1" b:x="2">old</target></trans-unit></body></file></xliff>"#;
        let unescaped_attribute_less_than = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>hello</source><target data="a<b">old</target></trans-unit></body></file></xliff>"#;
        let cdata_close_in_text = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>hello</source><target>bad ]]> text</target></trans-unit></body></file></xliff>"#;
        let reserved_pi = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>hello</source><target>old</target></trans-unit></body><?XML version="1.0"?></file></xliff>"#;
        let doctype = r#"<!DOCTYPE xliff><xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2"><file original="a"><body><trans-unit id="u"><source>hello</source><target>old</target></trans-unit></body></file></xliff>"#;
        let parser = SdlXliffParser::new();
        for malformed in [
            missing_root_close,
            extra_root,
            undefined_entity,
            reference_control,
            reference_noncharacter,
            bad_comment,
            invalid_name,
            undeclared_attribute_prefix,
            duplicate_expanded_attribute,
            unescaped_attribute_less_than,
            cdata_close_in_text,
            reserved_pi,
            doctype,
        ] {
            assert!(matches!(
                parser.parse_bytes(malformed.as_bytes()),
                Err(ParserError::Xml(_))
            ));
        }
    }

    #[test]
    fn unsupported_segment_metadata_edits_preserve_existing_destination() {
        let parser = SdlXliffParser::new();
        let directory = tempfile::tempdir().unwrap();
        let output = output_path(&directory, "metadata.sdlxliff");
        let sentinel = b"existing-client-artifact";

        for (field, diagnostic) in [
            ("context", "context"),
            ("max_length", "maximum length"),
            ("speaker", "speaker"),
        ] {
            let mut parsed = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
            match field {
                "context" => parsed.segments[1].context = Some("changed".to_string()),
                "max_length" => parsed.segments[1].max_length = Some(42),
                "speaker" => parsed.segments[1].speaker = Some("Narrator".to_string()),
                _ => unreachable!(),
            }
            std::fs::write(&output, sentinel).unwrap();
            let error = parser.write_file(&output, &parsed).unwrap_err();
            assert!(error.to_string().contains(diagnostic));
            assert_eq!(std::fs::read(&output).unwrap(), sentinel);
        }
    }

    #[test]
    fn unique_legacy_id_upgrades_but_ambiguous_legacy_id_rejects() {
        let parser = SdlXliffParser::new();
        let mut unique = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
        for segment in &mut unique.segments {
            segment.properties.remove(preserved::BINDING_KEY);
        }
        let directory = tempfile::tempdir().unwrap();
        let output = output_path(&directory, "legacy-unique.sdlxliff");
        parser.write_file(&output, &unique).unwrap();
        assert_eq!(
            std::fs::read(&output).unwrap(),
            PRESERVED_FIXTURE.as_bytes()
        );

        let ambiguous = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2">
<file original="a"><body><trans-unit id="u1"><seg-source><mrk mtype="seg" mid="m">A</mrk></seg-source><target><mrk mtype="seg" mid="m">甲</mrk></target></trans-unit>
<trans-unit id="u2"><seg-source><mrk mtype="seg" mid="m">B</mrk></seg-source><target><mrk mtype="seg" mid="m">乙</mrk></target></trans-unit></body></file></xliff>"#;
        let mut parsed = parser.parse_bytes(ambiguous.as_bytes()).unwrap();
        for segment in &mut parsed.segments {
            segment.properties.remove(preserved::BINDING_KEY);
        }
        let error = parser.write_file(&output, &parsed).unwrap_err();
        assert!(error
            .to_string()
            .contains("legacy SDLXLIFF ID m is ambiguous"));
    }

    #[test]
    fn invalid_utf8_is_rejected_without_lossy_replacement() {
        let parser = SdlXliffParser::new();
        let mut invalid = PRESERVED_FIXTURE.as_bytes().to_vec();
        invalid.extend_from_slice(&[0xff, 0xfe]);
        assert!(matches!(
            parser.parse_bytes(&invalid),
            Err(ParserError::Encoding(_))
        ));
    }

    #[test]
    fn ordinary_target_xml_characters_are_escaped_while_codes_stay_elements() {
        let parser = SdlXliffParser::new();
        let mut parsed = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
        parsed.segments[1].target =
            "3 < 5 & 7 > 2 <strong>literal</strong> <x id=\"ph-user\" ctype=\"x-placeholder\"/>"
                .to_string();
        let directory = tempfile::tempdir().unwrap();
        let output = output_path(&directory, "escaped.sdlxliff");
        parser.write_file(&output, &parsed).unwrap();
        let written = std::fs::read_to_string(&output).unwrap();
        assert!(written.contains(
            "3 &lt; 5 &amp; 7 &gt; 2 &lt;strong&gt;literal&lt;/strong&gt; <x id=\"ph-user\" ctype=\"x-placeholder\"/>"
        ));
        assert_eq!(
            parser.parse_file(&output).unwrap().segments[1].target,
            parsed.segments[1].target
        );
    }

    #[test]
    fn atomic_publish_failure_keeps_destination_and_cleans_staging_file() {
        let parser = SdlXliffParser::new();
        let mut parsed = parser.parse_bytes(PRESERVED_FIXTURE.as_bytes()).unwrap();
        parsed.segments[1].target =
            "ユーザー <x id=\"ph-user\" ctype=\"x-placeholder\"/> のサインイン状態を保持します。"
                .to_string();

        let directory = tempfile::tempdir().unwrap();
        let destination = output_path(&directory, "destination.sdlxliff");
        std::fs::create_dir(&destination).unwrap();
        let entries_before = std::fs::read_dir(directory.path()).unwrap().count();

        parser.write_file(&destination, &parsed).unwrap_err();

        assert!(destination.is_dir());
        assert_eq!(
            std::fs::read_dir(directory.path()).unwrap().count(),
            entries_before
        );
    }
}
