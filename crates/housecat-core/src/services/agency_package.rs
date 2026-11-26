//! Studio / agency translation packages (journey H-07):
//!
//! Import & lossless return of ZIP-bundled studio/agency translation packages:
//! - `.sdlppx` (Trados Studio package — ZIP with `*.sdlxliff` + project XML)
//! - `.mqxlz` (memoQ bilingual ZIP — ZIP with `document.mqxliff` / `*.xliff`)
//! - `.wsxz` (WorldServer package — ZIP with `*.xlf` / `*.xliff` + metadata)
//! - `.zip` (generic ZIP-bundled XLIFF / SDLXLIFF package)
//!
//! All non-bilingual package members (manifests, XML project configs, skeletons,
//! reference assets) are preserved byte-for-byte from the original archive when
//! building the return package; bilingual members are updated via HouseCat's
//! template-preserving file export.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::db::{Database, DbError, ProjectRepository};
use crate::parser::{BilingualParser, SdlXliffParser, XliffParser};
use crate::services::byron_kit;
use crate::services::file_io::{self, ImportOutcome, OutsidePlacement};

pub const META_PACKAGE_ID: &str = "housecat:agency_package_id";
pub const META_PACKAGE_KIND: &str = "housecat:agency_package_kind";
pub const META_PACKAGE_ORIG: &str = "housecat:agency_package_orig";
pub const META_PACKAGE_ORIG_REL: &str = "housecat:agency_package_orig_rel";
pub const META_PACKAGE_SHA256: &str = "housecat:agency_package_sha256";
pub const META_PACKAGE_MEMBER: &str = "housecat:agency_package_member";
pub const META_PACKAGE_MEMBER_COUNT: &str = "housecat:agency_package_member_count";

const MAX_PACKAGE_ENTRIES: usize = 4096;
const MAX_MEMBER_BYTES: u64 = 128 * 1024 * 1024;
const MAX_TOTAL_PACKAGE_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum AgencyPackageError {
    #[error("database error: {0}")]
    Database(#[from] DbError),
    #[error("project {0} does not exist")]
    ProjectNotFound(Uuid),
    #[error("package {0} not found in this project")]
    PackageNotFound(String),
    #[error("package file {0} does not exist")]
    FileMissing(String),
    #[error("invalid or hostile archive: {0}")]
    InvalidArchive(String),
    #[error("no translatable XLIFF or SDLXLIFF files found inside package {0}")]
    NoTranslatableMembers(String),
    #[error("{0}")]
    ByronGuard(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("ZIP error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("file service error: {0}")]
    FileIo(String),
}

pub type Result<T> = std::result::Result<T, AgencyPackageError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgencyPackageKind {
    Sdlppx,
    Mqxlz,
    Wsxz,
    Zip,
}

impl AgencyPackageKind {
    pub fn from_path(path: &Path) -> Self {
        match path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref()
        {
            Some("sdlppx" | "sdlrpx") => Self::Sdlppx,
            Some("mqxlz") => Self::Mqxlz,
            Some("wsxz") => Self::Wsxz,
            _ => Self::Zip,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Sdlppx => "sdlppx",
            Self::Mqxlz => "mqxlz",
            Self::Wsxz => "wsxz",
            Self::Zip => "zip",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedPackageMember {
    pub member_path: String,
    pub file_id: Option<Uuid>,
    pub segment_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageImportReport {
    pub package_id: String,
    pub kind: AgencyPackageKind,
    pub source_path: String,
    pub sha256: String,
    pub total_members: usize,
    pub bilingual_members: Vec<ImportedPackageMember>,
    pub total_segments: usize,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageExportReport {
    pub package_id: String,
    pub kind: String,
    pub output_path: String,
    pub total_members: usize,
    pub updated_members: usize,
    pub preserved_members: usize,
    pub changed: bool,
}

fn validate_zip_member_path(name: &str) -> Result<PathBuf> {
    if name.is_empty() || name.starts_with('/') || name.starts_with('\\') || name.contains(':') {
        return Err(AgencyPackageError::InvalidArchive(format!(
            "unsafe member path {name:?}"
        )));
    }
    let rel = PathBuf::from(name.replace('\\', "/"));
    for comp in rel.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            _ => {
                return Err(AgencyPackageError::InvalidArchive(format!(
                    "path traversal in member {name:?}"
                )));
            }
        }
    }
    Ok(rel)
}

fn is_bilingual_member(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".sdlxliff")
        || lower.ends_with(".xlf")
        || lower.ends_with(".xliff")
        || lower.ends_with(".mqxliff")
}

/// For `.mqxliff` (memoQ XML XLIFF 1.2), append `.xlf` (e.g. `chapter.mqxliff`
/// -> `chapter.mqxliff.xlf`) so HouseCat's `XliffParser` parses & exports it
/// template-preservingly without colliding with a sibling `chapter.xlf` member,
/// while `META_PACKAGE_MEMBER` preserves its exact ZIP member name.
fn extracted_disk_rel(member_path: &str) -> PathBuf {
    let normalized = member_path.replace('\\', "/");
    if normalized.to_ascii_lowercase().ends_with(".mqxliff") {
        PathBuf::from(format!("{normalized}.xlf"))
    } else {
        PathBuf::from(normalized)
    }
}

fn validate_bilingual_bytes(member_path: &str, bytes: &[u8]) -> Result<usize> {
    let lower = member_path.to_ascii_lowercase();
    let parsed = if lower.ends_with(".sdlxliff") {
        SdlXliffParser::new().parse_bytes(bytes)
    } else {
        XliffParser::new().parse_bytes(bytes)
    }
    .map_err(|e| {
        AgencyPackageError::InvalidArchive(format!(
            "bilingual member {member_path:?} failed to parse: {e}"
        ))
    })?;
    Ok(parsed.segments.len())
}

fn sha256_bytes(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Import a studio/agency ZIP translation package (`.sdlppx`, `.mqxlz`, `.wsxz`, `.zip`)
/// into `project_id`.
pub fn import_agency_package(
    db: &Database,
    project_id: Uuid,
    package_path: &Path,
    actor: &str,
    dry_run: bool,
) -> Result<PackageImportReport> {
    let repo = ProjectRepository::new(db);
    let project = repo
        .get_project(&project_id)?
        .ok_or(AgencyPackageError::ProjectNotFound(project_id))?;

    if !package_path.is_file() {
        return Err(AgencyPackageError::FileMissing(
            package_path.display().to_string(),
        ));
    }

    let raw_bytes = std::fs::read(package_path)?;
    let hash = sha256_bytes(&raw_bytes);
    let kind = AgencyPackageKind::from_path(package_path);

    // Validate ZIP and scan members with strict per-entry AND cumulative total
    // memory limits, and pre-parse every bilingual member BEFORE committing
    // anything to disk or SQLite (so dry_run and real runs refuse corrupt
    // archives identically and never leave partial imports).
    let mut archive = ZipArchive::new(std::io::Cursor::new(&raw_bytes))?;
    if archive.len() > MAX_PACKAGE_ENTRIES {
        return Err(AgencyPackageError::InvalidArchive(format!(
            "archive has {} entries (limit {MAX_PACKAGE_ENTRIES})",
            archive.len()
        )));
    }

    let mut bilingual_payloads: Vec<(String, Vec<u8>, usize)> = Vec::new();
    let mut total_members = 0usize;
    let mut cumulative_bytes: u64 = 0;

    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        validate_zip_member_path(&name)?;
        if entry.size() > MAX_MEMBER_BYTES {
            return Err(AgencyPackageError::InvalidArchive(format!(
                "member {name:?} exceeds per-entry size limit"
            )));
        }
        cumulative_bytes = cumulative_bytes.saturating_add(entry.size());
        if cumulative_bytes > MAX_TOTAL_PACKAGE_BYTES {
            return Err(AgencyPackageError::InvalidArchive(format!(
                "package decompressed size exceeds total limit ({MAX_TOTAL_PACKAGE_BYTES} bytes)"
            )));
        }
        total_members += 1;
        if is_bilingual_member(&name) {
            let mut limited = entry.take(MAX_MEMBER_BYTES + 1);
            let mut buf = Vec::new();
            limited.read_to_end(&mut buf)?;
            if (buf.len() as u64) > MAX_MEMBER_BYTES {
                return Err(AgencyPackageError::InvalidArchive(format!(
                    "member {name:?} decompressed payload exceeds per-entry size limit"
                )));
            }
            let seg_count = validate_bilingual_bytes(&name, &buf)?;
            bilingual_payloads.push((name, buf, seg_count));
        }
    }

    if bilingual_payloads.is_empty() {
        return Err(AgencyPackageError::NoTranslatableMembers(
            package_path.display().to_string(),
        ));
    }

    // Check idempotency: only skip as already imported when ALL bilingual
    // members of this package SHA-256 are already present in the project.
    let expected_member_count = bilingual_payloads.len();
    let existing_files = repo.list_files(&project_id)?;
    let already: Vec<_> = existing_files
        .iter()
        .filter(|f| f.metadata.get(META_PACKAGE_SHA256).map(String::as_str) == Some(hash.as_str()))
        .collect();
    if already.len() >= expected_member_count {
        let pkg_id = already[0]
            .metadata
            .get(META_PACKAGE_ID)
            .cloned()
            .unwrap_or_else(|| hash[..16].to_string());
        let members: Vec<ImportedPackageMember> = already
            .iter()
            .map(|f| ImportedPackageMember {
                member_path: f
                    .metadata
                    .get(META_PACKAGE_MEMBER)
                    .cloned()
                    .unwrap_or_else(|| f.filename.clone()),
                file_id: Some(f.id),
                segment_count: f.stats.total_segments as usize,
            })
            .collect();
        let total_segments = members.iter().map(|m| m.segment_count).sum();
        return Ok(PackageImportReport {
            package_id: pkg_id,
            kind,
            source_path: package_path.display().to_string(),
            sha256: hash,
            total_members,
            bilingual_members: members,
            total_segments,
            changed: false,
        });
    }

    let package_id = format!("pkg-{}", &hash[..12]);

    if dry_run {
        let members: Vec<ImportedPackageMember> = bilingual_payloads
            .iter()
            .map(|(member_path, _, seg_count)| ImportedPackageMember {
                member_path: member_path.clone(),
                file_id: None,
                segment_count: *seg_count,
            })
            .collect();
        let total_segments = members.iter().map(|m| m.segment_count).sum();
        return Ok(PackageImportReport {
            package_id,
            kind,
            source_path: package_path.display().to_string(),
            sha256: hash,
            total_members,
            bilingual_members: members,
            total_segments,
            changed: false,
        });
    }

    // Persist original package copy and extract bilingual members under project folder.
    let orig_rel = format!("agency-packages/{package_id}/original.{}", kind.as_str());
    let pkg_dir = project.path.join("agency-packages").join(&package_id);
    std::fs::create_dir_all(&pkg_dir)?;
    let orig_copy = project.path.join(&orig_rel);
    std::fs::write(&orig_copy, &raw_bytes)?;

    let mut imported_members = Vec::new();
    let mut total_segments = 0usize;

    for (member_path, bytes, _) in bilingual_payloads {
        let disk_path = pkg_dir.join("extracted").join(extracted_disk_rel(&member_path));
        if let Some(parent) = disk_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&disk_path, &bytes)?;

        let outcome = file_io::import_file(
            db,
            project_id,
            &disk_path,
            OutsidePlacement::ReferenceInPlace,
            actor,
        )
        .map_err(|e| AgencyPackageError::FileIo(e.to_string()))?;

        let (file_id, seg_count) = match outcome {
            ImportOutcome::New(report) => (report.file.id, report.segments.len()),
            ImportOutcome::Reconciled(receipt) => (receipt.file_id, receipt.preserved + receipt.added),
            ImportOutcome::PreservedDocx(receipt) => (receipt.file_id, receipt.unit_count),
        };

        // Stamp agency package provenance into project_files.metadata.
        if let Some(mut pf) = repo.get_file(&file_id)? {
            pf.metadata.insert(META_PACKAGE_ID.to_string(), package_id.clone());
            pf.metadata.insert(META_PACKAGE_KIND.to_string(), kind.as_str().to_string());
            pf.metadata.insert(META_PACKAGE_ORIG.to_string(), orig_copy.display().to_string());
            pf.metadata.insert(META_PACKAGE_ORIG_REL.to_string(), orig_rel.clone());
            pf.metadata.insert(META_PACKAGE_SHA256.to_string(), hash.clone());
            pf.metadata.insert(META_PACKAGE_MEMBER.to_string(), member_path.clone());
            pf.metadata.insert(
                META_PACKAGE_MEMBER_COUNT.to_string(),
                expected_member_count.to_string(),
            );
            update_file_metadata(db, file_id, &pf.metadata)?;
        }

        total_segments += seg_count;
        imported_members.push(ImportedPackageMember {
            member_path,
            file_id: Some(file_id),
            segment_count: seg_count,
        });
    }

    Ok(PackageImportReport {
        package_id,
        kind,
        source_path: package_path.display().to_string(),
        sha256: hash,
        total_members,
        bilingual_members: imported_members,
        total_segments,
        changed: true,
    })
}

fn update_file_metadata(
    db: &Database,
    file_id: Uuid,
    metadata: &std::collections::HashMap<String, String>,
) -> Result<()> {
    let conn = db.get()?;
    let json = serde_json::to_string(metadata)
        .map_err(|e| AgencyPackageError::FileIo(format!("metadata json: {e}")))?;
    conn.execute(
        "UPDATE project_files SET metadata = ?2 WHERE id = ?1",
        rusqlite::params![file_id.to_string(), json],
    )
    .map_err(DbError::from)?;
    Ok(())
}

/// Export a lossless return package (`.sdlrpx`, `.mqxlz`, `.wsxz`, `.zip`) for
/// an imported `package_id`, preserving every non-bilingual member byte-for-byte
/// and splicing updated bilingual members back into their exact ZIP paths.
///
/// If the project was restored on another machine and the cached copy under
/// `project.path` is missing, pass `original_package_path` pointing to a copy
/// of the original package (verified by SHA-256 against `META_PACKAGE_SHA256`).
pub fn export_agency_package(
    db: &Database,
    project_id: Uuid,
    package_id: &str,
    output_path: &Path,
    original_package_path: Option<&Path>,
    dry_run: bool,
) -> Result<PackageExportReport> {
    let repo = ProjectRepository::new(db);
    let project = repo
        .get_project(&project_id)?
        .ok_or(AgencyPackageError::ProjectNotFound(project_id))?;

    // Guard against writing into any .byron folder.
    let kit_roots: Vec<PathBuf> = byron_kit::list_kits(db, project_id)
        .unwrap_or_default()
        .into_iter()
        .map(|k| PathBuf::from(k.kit_path))
        .collect();
    byron_kit::refuse_byron_destination(output_path, &kit_roots)
        .map_err(|e| AgencyPackageError::ByronGuard(e.to_string()))?;

    let files = repo.list_files(&project_id)?;
    let pkg_files: Vec<_> = files
        .into_iter()
        .filter(|f| f.metadata.get(META_PACKAGE_ID).map(String::as_str) == Some(package_id))
        .collect();
    if pkg_files.is_empty() {
        return Err(AgencyPackageError::PackageNotFound(package_id.to_string()));
    }

    let kind = pkg_files[0]
        .metadata
        .get(META_PACKAGE_KIND)
        .cloned()
        .unwrap_or_else(|| "zip".to_string());
    let expected_sha = pkg_files[0].metadata.get(META_PACKAGE_SHA256).cloned();

    let orig_path = if let Some(supplied) = original_package_path {
        if !supplied.is_file() {
            return Err(AgencyPackageError::FileMissing(supplied.display().to_string()));
        }
        supplied.to_path_buf()
    } else if let Some(rel) = pkg_files[0].metadata.get(META_PACKAGE_ORIG_REL) {
        let candidate = project.path.join(rel);
        if candidate.is_file() {
            candidate
        } else if let Some(abs) = pkg_files[0].metadata.get(META_PACKAGE_ORIG) {
            let abs_path = PathBuf::from(abs);
            if abs_path.is_file() {
                abs_path
            } else {
                return Err(AgencyPackageError::FileMissing(format!(
                    "{} (pass `original_package_path` to supply the original archive after restore)",
                    candidate.display()
                )));
            }
        } else {
            return Err(AgencyPackageError::FileMissing(candidate.display().to_string()));
        }
    } else {
        let orig_path_str = pkg_files[0]
            .metadata
            .get(META_PACKAGE_ORIG)
            .cloned()
            .ok_or_else(|| AgencyPackageError::FileMissing("original package copy".into()))?;
        let abs_path = PathBuf::from(&orig_path_str);
        if !abs_path.is_file() {
            return Err(AgencyPackageError::FileMissing(format!(
                "{orig_path_str} (pass `original_package_path` to supply the original archive after restore)"
            )));
        }
        abs_path
    };

    let orig_bytes = std::fs::read(&orig_path)?;
    if let Some(ref want) = expected_sha {
        let got = sha256_bytes(&orig_bytes);
        if &got != want {
            return Err(AgencyPackageError::InvalidArchive(format!(
                "original package SHA-256 mismatch (expected {want}, got {got})"
            )));
        }
    }

    let mut member_to_file: BTreeMap<String, (Uuid, String)> = BTreeMap::new();
    for f in &pkg_files {
        if let Some(member) = f.metadata.get(META_PACKAGE_MEMBER) {
            member_to_file.insert(member.clone(), (f.id, f.format.as_str().to_string()));
        }
    }
    let mut orig_zip = ZipArchive::new(std::io::Cursor::new(&orig_bytes))?;
    let mut total_members = 0usize;
    let mut updated_members = 0usize;
    let mut preserved_members = 0usize;

    for i in 0..orig_zip.len() {
        let entry = orig_zip.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        total_members += 1;
        if member_to_file.contains_key(entry.name()) {
            updated_members += 1;
        } else {
            preserved_members += 1;
        }
    }

    if dry_run {
        return Ok(PackageExportReport {
            package_id: package_id.to_string(),
            kind,
            output_path: output_path.display().to_string(),
            total_members,
            updated_members,
            preserved_members,
            changed: false,
        });
    }

    let before_out = std::fs::read(output_path).ok();

    // Render updated bilingual members to a temporary directory, then assemble the return ZIP.
    let tmp = tempfile::tempdir()?;
    let mut rendered: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (idx, (member_path, (file_id, format))) in member_to_file.iter().enumerate() {
        let out_file = tmp.path().join(format!("member-{idx}.out"));
        file_io::export_file(db, *file_id, &out_file, format)
            .map_err(|e| AgencyPackageError::FileIo(e.to_string()))?;
        rendered.insert(member_path.clone(), std::fs::read(&out_file)?);
    }

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let out_file = File::create(output_path)?;
    let mut writer = ZipWriter::new(out_file);

    for i in 0..orig_zip.len() {
        let mut entry = orig_zip.by_index(i)?;
        let name = entry.name().to_string();
        if entry.is_dir() {
            writer.add_directory(&name, SimpleFileOptions::default())?;
            continue;
        }
        let opts = SimpleFileOptions::default().compression_method(entry.compression());
        writer.start_file(&name, opts)?;
        if let Some(updated_bytes) = rendered.get(&name) {
            writer.write_all(updated_bytes)?;
        } else {
            let mut raw = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut raw)?;
            writer.write_all(&raw)?;
        }
    }
    writer.finish()?;

    let after_out = std::fs::read(output_path).ok();
    Ok(PackageExportReport {
        package_id: package_id.to_string(),
        kind,
        output_path: output_path.display().to_string(),
        total_members,
        updated_members,
        preserved_members,
        changed: before_out != after_out,
    })
}
