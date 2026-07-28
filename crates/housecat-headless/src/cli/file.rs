use clap::{Args, Subcommand};
use std::path::PathBuf;
use uuid::Uuid;
use housecat_core::db::{ProjectRepository, SegmentRepository};
use housecat_core::git::GitRepo;
use housecat_core::models::FileFormat;
use housecat_core::parser::{
    BilingualParser, TmParser, detect_format,
    XliffParser, SdlXliffParser, TmxParser, DocxParser, JsonI18nParser,
    SrtParser, VttParser, MarkdownParser, YamlParser, AndroidXmlParser,
    PoParser, ResxParser, PropertiesParser, ParsedFile,
};

use super::Runtime;

#[derive(Args)]
pub struct FileArgs {
    #[command(subcommand)]
    cmd: FileCommand,
}

#[derive(Subcommand)]
enum FileCommand {
    /// Import a file into a project
    Import {
        project_id: String,
        /// Path to the file to import
        file_path: String,
    },
    /// Export a file from a project
    Export {
        file_id: String,
        /// Output path
        output_path: String,
        /// Format: xliff, sdlxliff, json, srt, vtt, markdown, yaml, android_xml, po, resx, properties
        #[arg(long, default_value = "xliff")]
        format: String,
    },
    /// Import a TMX file into a translation memory
    ImportTmx {
        tm_id: String,
        file_path: String,
    },
    /// Export a TM to TMX
    ExportTmx {
        tm_id: String,
        output_path: String,
    },
    /// Save all project files back to disk
    SaveAll {
        project_id: String,
    },
}

fn parse_file_by_format(path: &PathBuf, format: FileFormat) -> Result<ParsedFile, String> {
    match format {
        FileFormat::Xliff | FileFormat::Xliff2 => {
            XliffParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::SdlXliff => {
            SdlXliffParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Docx => {
            DocxParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Json => {
            JsonI18nParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Srt => {
            SrtParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Vtt => {
            VttParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Markdown => {
            MarkdownParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Yaml => {
            YamlParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::AndroidXml => {
            AndroidXmlParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Po => {
            PoParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Resx => {
            ResxParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Properties => {
            PropertiesParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        _ => Err(format!("Unsupported file format: {:?}", format)),
    }
}

impl FileArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        match &self.cmd {
            FileCommand::Import { project_id, file_path } => {
                let project_uuid = Uuid::parse_str(project_id)?;
                let path = PathBuf::from(file_path);
                let format = detect_format(&path);
                let parsed = parse_file_by_format(&path, format).map_err(|e| anyhow::anyhow!("{}", e))?;

                let filename = path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("unknown")
                    .to_string();

                let project_repo = ProjectRepository::new(&rt.db);
                let project = project_repo.get_project(&project_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?
                    .ok_or_else(|| anyhow::anyhow!("Project not found"))?;

                let project_path = PathBuf::from(&project.path);
                let canonical_file = path.canonicalize().unwrap_or_else(|_| path.clone());
                let canonical_project = project_path.canonicalize().unwrap_or_else(|_| project_path.clone());

                let stored_path = if let Ok(rel) = canonical_file.strip_prefix(&canonical_project) {
                    rel.to_path_buf()
                } else {
                    canonical_file
                };

                use housecat_core::models::{ProjectFile, FileStats};
                let project_file = ProjectFile {
                    id: Uuid::new_v4(),
                    project_id: project_uuid,
                    filename: filename.clone(),
                    format,
                    relative_path: stored_path,
                    imported_at: chrono::Utc::now(),
                    modified_at: chrono::Utc::now(),
                    stats: FileStats {
                        total_segments: parsed.segments.len() as u32,
                        translated_segments: parsed.segments.iter().filter(|s| !s.target.is_empty()).count() as u32,
                        total_words: 0,
                        translated_words: 0,
                    },
                };

                project_repo.add_file(&project_file)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                use housecat_core::models::{Segment, SegmentStatus};
                let segments: Vec<Segment> = parsed.segments.iter().enumerate().map(|(i, s)| {
                    let mut segment = Segment::new(project_file.id, project_uuid, i as u32, s.source.clone());
                    segment.target = s.target.clone();
                    if !s.target.is_empty() {
                        segment.status = SegmentStatus::Translated;
                    }
                    if let Some(ref ctx) = s.context {
                        segment.metadata.resname = Some(ctx.clone());
                    }
                    segment.metadata.original_id = s.id.clone();
                    segment.metadata.max_length = s.max_length;
                    segment
                }).collect();

                let segment_repo = SegmentRepository::new(&rt.db);
                segment_repo.bulk_insert_segments(&segments)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "file_id": project_file.id.to_string(),
                    "filename": filename,
                    "segment_count": segments.len(),
                    "source_lang": parsed.source_lang,
                }))?);
            }
            FileCommand::Export { file_id, output_path, format } => {
                let file_uuid = Uuid::parse_str(file_id)?;
                let path = PathBuf::from(output_path);
                let segment_repo = SegmentRepository::new(&rt.db);
                let segments = segment_repo.list_segments_by_file(&file_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let project_repo = ProjectRepository::new(&rt.db);
                let file_info = project_repo.get_file(&file_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?
                    .ok_or_else(|| anyhow::anyhow!("File not found"))?;

                let parsed = ParsedFile {
                    segments: segments.iter().map(|s| housecat_core::parser::ParsedSegment {
                        id: s.metadata.original_id.clone(),
                        source: s.source.clone(),
                        target: s.target.clone(),
                        state: None,
                        notes: Vec::new(),
                        context: s.metadata.resname.clone(),
                        max_length: s.metadata.max_length,
                        properties: std::collections::HashMap::new(),
                    }).collect(),
                    source_lang: None,
                    target_lang: None,
                    format: file_info.format,
                    metadata: Default::default(),
                };

                match format.as_str() {
                    "xliff" => XliffParser::new().write_file(&path, &parsed),
                    "sdlxliff" => SdlXliffParser::new().write_file(&path, &parsed),
                    "json" => JsonI18nParser::new().write_file(&path, &parsed),
                    "srt" => SrtParser::new().write_file(&path, &parsed),
                    "vtt" => VttParser::new().write_file(&path, &parsed),
                    "markdown" | "md" => MarkdownParser::new().write_file(&path, &parsed),
                    "yaml" | "yml" => YamlParser::new().write_file(&path, &parsed),
                    "android_xml" | "xml" => AndroidXmlParser::new().write_file(&path, &parsed),
                    "po" => PoParser::new().write_file(&path, &parsed),
                    "resx" => ResxParser::new().write_file(&path, &parsed),
                    "properties" => PropertiesParser::new().write_file(&path, &parsed),
                    _ => return Err(anyhow::anyhow!("Unsupported export format: {}", format)),
                }.map_err(|e| anyhow::anyhow!("{}", e))?;

                println!(r#"{{"exported": "{}"}}"#, output_path);
            }
            FileCommand::ImportTmx { tm_id, file_path } => {
                let tm_uuid = Uuid::parse_str(tm_id)?;
                let path = PathBuf::from(file_path);
                let parsed = TmxParser::new().parse_file(&path)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let total = parsed.units.len();

                let tus: Vec<housecat_core::models::TranslationUnit> = parsed.units.iter().map(|tu| {
                    housecat_core::models::TranslationUnit::new(
                        tm_uuid,
                        housecat_core::models::LanguageCode::new_unchecked(&tu.source_lang),
                        housecat_core::models::LanguageCode::new_unchecked(&tu.target_lang),
                        tu.source.clone(),
                        tu.target.clone(),
                    )
                }).collect();

                let repo = housecat_core::db::TmRepository::new(&rt.db);
                for chunk in tus.chunks(500) {
                    repo.bulk_insert_tus(chunk)
                        .map_err(|e| anyhow::anyhow!("{}", e))?;
                }
                println!(r#"{{"imported": {}, "total": {}}}"#, total, total);
            }
            FileCommand::ExportTmx { tm_id, output_path } => {
                let tm_uuid = Uuid::parse_str(tm_id)?;
                let path = PathBuf::from(output_path);
                let repo = housecat_core::db::TmRepository::new(&rt.db);
                let tm = repo.get_tm(&tm_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?
                    .ok_or_else(|| anyhow::anyhow!("TM not found"))?;
                let tus = repo.get_tus_for_fuzzy(
                    &[tm_uuid], tm.source_lang.as_str(), tm.target_lang.as_str(), 0, 100000,
                ).map_err(|e| anyhow::anyhow!("{}", e))?;

                let parsed_tm = housecat_core::parser::ParsedTm {
                    units: tus.iter().map(|tu| housecat_core::parser::ParsedTu {
                        source: tu.source.clone(),
                        target: tu.target.clone(),
                        source_lang: tu.source_lang.to_string(),
                        target_lang: tu.target_lang.to_string(),
                        creation_date: Some(tu.created_at.to_rfc3339()),
                        created_by: tu.created_by.clone(),
                        change_date: Some(tu.modified_at.to_rfc3339()),
                        properties: std::collections::HashMap::new(),
                    }).collect(),
                    source_lang: Some(tm.source_lang.to_string()),
                    target_lang: Some(tm.target_lang.to_string()),
                    metadata: housecat_core::parser::TmMetadata {
                        creation_tool: Some("HouseCat".to_string()),
                        src_lang: Some(tm.source_lang.to_string()),
                        ..Default::default()
                    },
                };
                TmxParser::new().write_file(&path, &parsed_tm)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!(r#"{{"exported": "{}"}}"#, output_path);
            }
            FileCommand::SaveAll { project_id } => {
                let project_uuid = Uuid::parse_str(project_id)?;
                let project_repo = ProjectRepository::new(&rt.db);
                let project = project_repo.get_project(&project_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?
                    .ok_or_else(|| anyhow::anyhow!("Project not found"))?;

                let files = project_repo.list_files(&project_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                let segment_repo = SegmentRepository::new(&rt.db);
                let mut saved_count = 0usize;

                for file_info in files {
                    let segments = segment_repo.list_segments_by_file(&file_info.id)
                        .map_err(|e| anyhow::anyhow!("{}", e))?;
                    let parsed = housecat_core::parser::segments_to_parsed_file(
                        &segments, file_info.format, &file_info.filename,
                    );
                    let full_path = PathBuf::from(&project.path).join(&file_info.relative_path);
                    if housecat_core::parser::write_file_by_format(&full_path, &parsed).is_ok() {
                        saved_count += 1;
                    }
                }
                println!(r#"{{"saved": {}}}"#, saved_count);
            }
        }
        Ok(())
    }
}
