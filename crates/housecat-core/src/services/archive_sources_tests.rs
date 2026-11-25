//! Backup and restore through the paths the product uses (journey H-29):
//! files arrive by `file_io::import_file`, a kit by `byron_kit::import_kit`,
//! and nothing in these tests calls an asset producer. The import is what
//! records each file's source, a reimport what replaces it, and the backup
//! what adopts the files of a project that was imported before any of that
//! existed. Assertions read the databases and the restored files directly.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use super::archive_tests::{err_string, raw_members};
use super::*;
use crate::db::archive_store::archive_store_tests::SOURCE_GRAPH_DOCX;
use crate::db::project_archive_v3::{read_archive, ARCHIVE_LIMITS};
use crate::db::{ProjectRepository, SegmentRepository};
use crate::models::{LanguageCode, Project, SegmentStatus};
use crate::services::file_io::{self, ImportOutcome, OutsidePlacement};

const TXT: &str = "First line of the story.\nSecond line of the story.\n";
const JSON: &str = "{\n  \"greeting\": \"Hello\",\n  \"farewell\": \"Goodbye\"\n}\n";
const XLIFF: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file original="strings.txt" source-language="en" target-language="ja" datatype="plaintext">
    <body>
      <trans-unit id="1"><source>Open the door.</source></trans-unit>
      <trans-unit id="2"><source>Close the window.</source></trans-unit>
    </body>
  </file>
</xliff>
"#;

/// A machine: a directory with a database, and the asset store every front
/// end derives from it.
struct Machine {
    dir: tempfile::TempDir,
    db: Database,
    store: AssetStore,
}

fn machine() -> Machine {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::new(dir.path().join("housecat.db")).unwrap();
    let store = AssetStore::for_database(&db);
    Machine { dir, db, store }
}

fn create_project(machine: &Machine) -> Uuid {
    let root = machine.dir.path().join("project");
    std::fs::create_dir_all(&root).unwrap();
    let project = Project::new("H-29".into(), LanguageCode::new_unchecked("en"), LanguageCode::new_unchecked("ja"), root);
    ProjectRepository::new(&machine.db).create_project(&project).unwrap();
    project.id
}

/// Import a file that lies outside the project, the desktop app's way (a
/// copy in the project) or the CLI's (referenced where it is).
fn import(machine: &Machine, project: Uuid, name: &str, bytes: &[u8], placement: OutsidePlacement) -> Uuid {
    let incoming = machine.dir.path().join("incoming");
    std::fs::create_dir_all(&incoming).unwrap();
    let path = incoming.join(name);
    std::fs::write(&path, bytes).unwrap();
    file_io::import_file(&machine.db, project, &path, placement, "test:import").unwrap().file_id()
}

fn translate_first_segment(db: &Database, file: Uuid, target: &str) {
    let repo = SegmentRepository::new(db);
    let first = repo.list_segments_by_file(&file).unwrap().remove(0);
    repo.update_segment_target(&first.id, target, SegmentStatus::Translated).unwrap();
}

/// A project as a translator sees it: each file with its segments' text,
/// translation and status.
type ProjectView = BTreeMap<String, (String, Vec<(Uuid, u32, String, String, bool, String)>)>;

fn view(db: &Database, project: Uuid) -> ProjectView {
    let segments = SegmentRepository::new(db);
    ProjectRepository::new(db)
        .list_files(&project)
        .unwrap()
        .into_iter()
        .map(|file| {
            let rows = segments
                .list_segments_by_file(&file.id)
                .unwrap()
                .into_iter()
                .map(|s| (s.id, s.index, s.source, s.target, s.target_present, format!("{:?}", s.status)))
                .collect();
            (file.filename.clone(), (format!("{:?}:{}", file.format, file.id), rows))
        })
        .collect()
}

/// The bytes of each of a project's files where the project says they are.
fn source_files(db: &Database, project: Uuid) -> BTreeMap<String, Vec<u8>> {
    let repo = ProjectRepository::new(db);
    let root = repo.get_project(&project).unwrap().unwrap().path;
    repo.list_files(&project)
        .unwrap()
        .into_iter()
        .map(|file| {
            let path = root.join(&file.relative_path);
            let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            (file.filename, bytes)
        })
        .collect()
}

fn backup(machine: &Machine, project: Uuid, name: &str) -> PathBuf {
    let path = machine.dir.path().join(name);
    backup_project_v3(&machine.db, &machine.store, project, &path).unwrap();
    path
}

fn restore(archive: &Path) -> (Machine, Uuid) {
    let destination = machine();
    let root = destination.dir.path().join("restored").join("P");
    let receipt = restore_project_v3(&destination.db, &destination.store, archive, &root).unwrap();
    (destination, receipt.project_id)
}

fn chain_rows(db: &Database) -> (i64, i64) {
    let conn = db.get().unwrap();
    (
        conn.query_row("SELECT COUNT(*) FROM asset_owner_events", [], |r| r.get(0)).unwrap(),
        conn.query_row("SELECT COUNT(*) FROM asset_versions", [], |r| r.get(0)).unwrap(),
    )
}

#[test]
fn imported_files_back_up_and_restore_on_another_machine_without_any_explicit_adoption() {
    let source = machine();
    let project = create_project(&source);
    let txt = import(&source, project, "story.txt", TXT.as_bytes(), OutsidePlacement::CopyIntoProject);
    let json = import(&source, project, "strings.json", JSON.as_bytes(), OutsidePlacement::CopyIntoProject);
    // The CLI's and MCP's placement: the file stays where it is.
    let xliff = import(&source, project, "units.xlf", XLIFF.as_bytes(), OutsidePlacement::ReferenceInPlace);
    let docx = import(&source, project, "letter.docx", SOURCE_GRAPH_DOCX, OutsidePlacement::CopyIntoProject);
    translate_first_segment(&source.db, txt, "物語の最初の行。");
    translate_first_segment(&source.db, xliff, "ドアを開けて。");

    // Every import recorded its source: one chain and one generation each.
    assert_eq!(chain_rows(&source.db).0, 4);
    let before = view(&source.db, project);
    assert_eq!(before.len(), 4);
    let sources = source_files(&source.db, project);
    assert_eq!(sources["story.txt"], TXT.as_bytes());
    assert_eq!(sources["units.xlf"], XLIFF.as_bytes());

    let archive = backup(&source, project, "p.housecat");
    let read = read_archive(&archive, &ARCHIVE_LIMITS).unwrap();
    for file in [txt, json, xliff, docx] {
        assert!(
            read.manifest.assets.iter().any(|asset| asset.owner_table == "project_files" && asset.owner_row_id == file),
            "the archive carries the source of {file}"
        );
    }

    // Another machine: a fresh database and a fresh store.
    let (destination, restored) = restore(&archive);
    assert_eq!(restored, project);
    assert_eq!(view(&destination.db, project), before, "files, segments, targets and statuses");
    assert_eq!(source_files(&destination.db, project), sources, "the restored source files, byte for byte");

    // The restored project is an ordinary one: it backs up again.
    backup(&destination, project, "again.housecat");
}

#[test]
fn a_project_imported_before_sources_were_recorded_is_adopted_by_the_backup() {
    let source = machine();
    let project = create_project(&source);
    let txt = import(&source, project, "story.txt", TXT.as_bytes(), OutsidePlacement::CopyIntoProject);
    import(&source, project, "strings.json", JSON.as_bytes(), OutsidePlacement::CopyIntoProject);
    translate_first_segment(&source.db, txt, "物語の最初の行。");
    // The shape of a database from before this: files and segments, no
    // chain and no generation for any of them.
    {
        let conn = source.db.get().unwrap();
        conn.execute("DELETE FROM asset_owner_events", []).unwrap();
        conn.execute("DELETE FROM asset_versions", []).unwrap();
    }
    assert_eq!(chain_rows(&source.db), (0, 0));
    let before = view(&source.db, project);
    let sources = source_files(&source.db, project);

    let archive = backup(&source, project, "legacy.housecat");
    assert_eq!(chain_rows(&source.db), (2, 2), "one adopt event and one generation per file");
    let (destination, _) = restore(&archive);
    assert_eq!(view(&destination.db, project), before);
    assert_eq!(source_files(&destination.db, project), sources);

    // A second backup adopts nothing again.
    backup(&source, project, "legacy-again.housecat");
    assert_eq!(chain_rows(&source.db), (2, 2));
}

#[test]
fn a_legacy_file_that_is_gone_from_disk_fails_the_backup_by_name_with_what_to_do() {
    let source = machine();
    let project = create_project(&source);
    import(&source, project, "story.txt", TXT.as_bytes(), OutsidePlacement::CopyIntoProject);
    let gone = import(&source, project, "strings.json", JSON.as_bytes(), OutsidePlacement::CopyIntoProject);
    {
        let conn = source.db.get().unwrap();
        conn.execute("DELETE FROM asset_owner_events", []).unwrap();
        conn.execute("DELETE FROM asset_versions", []).unwrap();
    }
    std::fs::remove_file(source.dir.path().join("project").join("strings.json")).unwrap();

    let destination = source.dir.path().join("gone.housecat");
    let error = err_string(backup_project_v3(&source.db, &source.store, project, &destination));
    assert!(error.starts_with("asset_snapshot_unavailable:"), "{error}");
    assert!(error.contains("\"strings.json\"") && error.contains(&gone.to_string()), "{error}");
    assert!(error.contains("import it into the project again"), "{error}");
    assert!(!error.contains("adopt"), "{error}");
    assert!(!destination.exists());

    // A preserved Word document cannot be imported over itself, so the
    // message for one does not say to.
    let word = machine();
    let word_project = create_project(&word);
    let docx = import(&word, word_project, "letter.docx", SOURCE_GRAPH_DOCX, OutsidePlacement::CopyIntoProject);
    {
        let conn = word.db.get().unwrap();
        conn.execute("DELETE FROM asset_owner_events", []).unwrap();
        conn.execute("DELETE FROM asset_versions WHERE owner_table = 'project_files'", []).unwrap();
    }
    std::fs::remove_file(word.dir.path().join("project").join("letter.docx")).unwrap();
    let error = err_string(backup_project_v3(&word.db, &word.store, word_project, &word.dir.path().join("word.housecat")));
    assert!(error.starts_with("asset_snapshot_unavailable:") && error.contains(&docx.to_string()), "{error}");
    assert!(error.contains("Put the original document back at that path"), "{error}");
    assert!(error.contains("cannot be imported over itself") && !error.contains("import it into the project again"), "{error}");

    // Reimporting the file is the remedy the message names.
    import(&source, project, "strings.json", JSON.as_bytes(), OutsidePlacement::CopyIntoProject);
    backup(&source, project, "back.housecat");
}

#[test]
fn a_reimport_gives_the_file_a_new_generation_and_the_backup_carries_the_new_source() {
    let source = machine();
    let project = create_project(&source);
    let txt = import(&source, project, "story.txt", TXT.as_bytes(), OutsidePlacement::CopyIntoProject);
    translate_first_segment(&source.db, txt, "物語の最初の行。");

    // The same bytes again: reconciled, and no new generation. (The chain
    // does gain an `update` event: the reimport touched the file row's
    // modification time, and the chain is reconciled to the live row.)
    let again = file_io::import_file(
        &source.db,
        project,
        &source.dir.path().join("project").join("story.txt"),
        OutsidePlacement::CopyIntoProject,
        "test:reimport",
    )
    .unwrap();
    assert!(matches!(again, ImportOutcome::Reconciled(_)));
    assert_eq!(chain_rows(&source.db).1, 1);

    // The file grows a line and is imported again.
    let revised = format!("{TXT}A third line, added later.\n");
    std::fs::write(source.dir.path().join("project").join("story.txt"), &revised).unwrap();
    let outcome = file_io::import_file(
        &source.db,
        project,
        &source.dir.path().join("project").join("story.txt"),
        OutsidePlacement::CopyIntoProject,
        "test:reimport",
    )
    .unwrap();
    assert!(matches!(outcome, ImportOutcome::Reconciled(_)));
    assert_eq!(outcome.file_id(), txt);
    let roles: Vec<String> = source
        .db
        .get()
        .unwrap()
        .prepare("SELECT role FROM asset_versions WHERE owner_row_id = ?1 ORDER BY role")
        .unwrap()
        .query_map([txt.to_string()], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(roles, ["current", "historical"], "a new generation, the old one retained");

    let before = view(&source.db, project);
    assert_eq!(before["story.txt"].1.len(), 3);
    assert_eq!(before["story.txt"].1[0].3, "物語の最初の行。", "the translation survived the reimport");
    let archive = backup(&source, project, "revised.housecat");
    let members = raw_members(&archive);
    assert!(members.iter().any(|(_, bytes)| bytes == revised.as_bytes()), "the new source is in the archive");
    assert!(members.iter().any(|(_, bytes)| bytes == TXT.as_bytes()), "and the one it replaced, as history");

    let (destination, _) = restore(&archive);
    assert_eq!(view(&destination.db, project), before);
    assert_eq!(source_files(&destination.db, project)["story.txt"], revised.as_bytes());
}

#[test]
fn a_failed_import_leaves_no_file_row_and_no_source_behind() {
    let source = machine();
    let project = create_project(&source);
    let incoming = source.dir.path().join("incoming");
    std::fs::create_dir_all(&incoming).unwrap();
    let path = incoming.join("broken.xlf");
    std::fs::write(&path, "<xliff").unwrap();
    assert!(file_io::import_file(&source.db, project, &path, OutsidePlacement::CopyIntoProject, "test:import").is_err());
    assert!(ProjectRepository::new(&source.db).list_files(&project).unwrap().is_empty());
    assert_eq!(chain_rows(&source.db), (0, 0));
}

#[test]
fn an_import_whose_source_cannot_be_recorded_stores_nothing_and_removes_its_copy() {
    let source = machine();
    let project = create_project(&source);
    let incoming = source.dir.path().join("incoming");
    std::fs::create_dir_all(&incoming).unwrap();
    let path = incoming.join("story.txt");
    std::fs::write(&path, TXT).unwrap();

    // Another writer holds the project's catalog lease for the whole import.
    let mut holder = source.db.get().unwrap();
    let tx = holder.transaction().unwrap();
    let lease = crate::db::archive_store::AssetCatalogLease::acquire(&tx, &source.store, project).unwrap();
    let error = file_io::import_file(&source.db, project, &path, OutsidePlacement::CopyIntoProject, "test:import").unwrap_err();
    drop(lease);
    drop(tx);
    drop(holder);

    assert!(matches!(error, file_io::FileIoError::RecordSource(_)), "{error:?}");
    assert!(error.to_string().contains("was not imported"), "{error}");
    assert!(ProjectRepository::new(&source.db).list_files(&project).unwrap().is_empty());
    assert_eq!(chain_rows(&source.db), (0, 0));
    assert!(!source.dir.path().join("project").join("story.txt").exists(), "the copy it placed is removed");
    assert_eq!(std::fs::read(&path).unwrap(), TXT.as_bytes(), "the original is untouched");

    // With the lease free the same import goes through.
    import(&source, project, "story.txt", TXT.as_bytes(), OutsidePlacement::CopyIntoProject);
    assert_eq!(std::fs::read(source.dir.path().join("project").join("story.txt")).unwrap(), TXT.as_bytes());
}

/// Every adapter names the database's own directory as the restore root.
#[test]
fn a_restore_beside_the_database_reports_the_real_cause_twice_and_is_not_blocked_by_an_old_folder() {
    let source = machine();
    let project = create_project(&source);
    let txt = import(&source, project, "story.txt", TXT.as_bytes(), OutsidePlacement::CopyIntoProject);
    translate_first_segment(&source.db, txt, "物語の最初の行。");
    let before = view(&source.db, project);
    let archive = backup(&source, project, "p.housecat");

    let destination = machine();
    let data_dir = destination.dir.path();
    let receipt = restore_project_v3(&destination.db, &destination.store, &archive, data_dir).unwrap();
    assert_eq!(receipt.project_id, project);
    let first_root = data_dir.join("projects").join(project.to_string());
    let stored_root = ProjectRepository::new(&destination.db).get_project(&project).unwrap().unwrap().path;
    assert!(stored_root.is_absolute());
    assert_eq!(stored_root.canonicalize().unwrap(), first_root.canonicalize().unwrap());
    assert_eq!(view(&destination.db, project), before);

    // Again, the same way: the project is there, and that is what is said.
    let error = err_string(restore_project_v3(&destination.db, &destination.store, &archive, data_dir));
    assert_eq!(error, format!("collision: projects {project} already exists"));
    let leftovers: Vec<String> = std::fs::read_dir(data_dir.join("projects")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(leftovers, [project.to_string()], "the refused restore left no second folder");

    // The project is deleted; its folder stays, as a deleted project's does,
    // with something the user saved in it.
    std::fs::write(first_root.join("my-export.txt"), "mine").unwrap();
    ProjectRepository::new(&destination.db).delete_project(&project).unwrap();
    assert!(first_root.is_dir());

    // Restoring the archive again is not refused for the folder, and the
    // folder is not touched: the restore takes the next free name.
    restore_project_v3(&destination.db, &destination.store, &archive, data_dir).unwrap();
    let second_root = data_dir.join("projects").join(format!("{project}-2"));
    let stored = ProjectRepository::new(&destination.db).get_project(&project).unwrap().unwrap().path;
    assert_eq!(stored.canonicalize().unwrap(), second_root.canonicalize().unwrap());
    assert_eq!(view(&destination.db, project), before);
    assert_eq!(source_files(&destination.db, project)["story.txt"], TXT.as_bytes());
    assert_eq!(std::fs::read_to_string(first_root.join("my-export.txt")).unwrap(), "mine");
}
