//! Writing a segment's translation into a TM, carrying its voice scope.
//!
//! # There is no automatic confirm-to-TM path, and this module does not add one
//!
//! Confirming a segment (`confirm_segment` / `update_segment_target`) writes the
//! segment row and nothing else; nothing in the desktop shell, the CLI or the
//! MCP server writes a translation unit as a side effect of a translator
//! finishing a line. The only ways a TU is created are the explicit
//! `add_tu_to_tm` command, TMX import, and now [`add_segment_to_tm`]. Milestone
//! B's step B11 is therefore about *what a TU carries when one is written*, not
//! about introducing a new moment at which one is written.
//!
//! # What this module is for
//!
//! [`add_segment_to_tm`] is the one place that turns a segment into a TU. It
//! exists because a segment knows things a caller would otherwise have to
//! re-derive by hand — its project's language pair, its neighbours' source text
//! (which is what makes a later 101%/102% context match possible), and above all
//! its voice scope. Every one of those was previously the caller's problem, and
//! a caller that forgot the last one would write a **voice-neutral TU from
//! in-voice prose**: a TU with NULL keys is 100%-eligible for every character in
//! every project forever, which is precisely the drift this milestone exists to
//! prevent.
//!
//! # Scope is recorded whether or not the project has voice matching switched on
//!
//! `ProjectSettings.voice.enabled` gates *matching* — whether a stored key is
//! allowed to demote a match. It does not gate truth. A segment attributed to
//! Miyako in her third phase came from Miyako in her third phase regardless of
//! which project settings were in force when it was filed, and the Master TM is
//! cross-project, so a NULL written here would leak into projects that *do* have
//! voice matching on and match everywhere. Since a segment can only carry a
//! `speaker_id` if the user built characters and aliases in the first place,
//! this cannot change behaviour for any pre-existing data: those segments have
//! NULL speakers and produce NULL keys either way.

use uuid::Uuid;

use crate::db::{Database, DbError, ProjectRepository, SegmentRepository, TmRepository};
use crate::models::{TranslationUnit, VoiceScope};
use crate::services::voice::{self, VoiceError};

/// Errors from writing a segment into a TM.
#[derive(Debug, thiserror::Error)]
pub enum TmWriteError {
    /// A repository call failed.
    #[error(transparent)]
    Database(#[from] DbError),

    /// Resolving the segment's voice scope failed.
    #[error(transparent)]
    Voice(#[from] VoiceError),

    /// No such segment.
    #[error("Segment {0} not found")]
    SegmentNotFound(Uuid),

    /// No such translation memory. Checked up front so the caller gets this
    /// rather than a raw foreign-key violation from SQLite.
    #[error("Translation memory {0} not found")]
    TmNotFound(Uuid),

    /// The segment's project row is gone, so there is no language pair to file
    /// the unit under.
    #[error("Project {0} not found")]
    ProjectNotFound(Uuid),

    /// The segment has no source text; there would be nothing to match against.
    #[error("Segment {0} has no source text")]
    EmptySource(Uuid),

    /// The segment has not been translated. Filing an empty target would put a
    /// permanent blank 100% match into the corpus.
    #[error("Segment {0} has no translation to store")]
    EmptyTarget(Uuid),
}

/// Drop a phase key that has no character key to belong to.
///
/// A phase without a character is meaningless — [`VoiceScope::compare`] reads
/// such a TU as out of scope for every attributed segment and neutral for every
/// unattributed one, so it can never match anything usefully. Callers that take
/// the two keys as separate optional inputs (the IPC command, the CLI) pass
/// theirs through here rather than each deciding what half a scope means.
pub fn normalize_scope(scope: VoiceScope) -> VoiceScope {
    if scope.character_key.is_none() {
        return VoiceScope::none();
    }
    scope
}

/// File a segment's translation in a TM as a new translation unit.
///
/// The unit carries, all derived from the segment rather than from the caller:
///
/// - the project's language pair;
/// - the source of the preceding and following segments, so the unit can later
///   match at 101% and 102%;
/// - the segment's voice scope, via [`voice::scope_for_segment`] — the same
///   function the match path uses, so what is written and what is looked up can
///   never disagree;
/// - the project and file names, as provenance.
///
/// A segment with no speaker yields NULL voice keys, which is exactly what every
/// pre-Milestone-B TU carries.
pub fn add_segment_to_tm(
    db: &Database,
    segment_id: &Uuid,
    tm_id: &Uuid,
) -> Result<TranslationUnit, TmWriteError> {
    let segment_repo = SegmentRepository::new(db);
    let project_repo = ProjectRepository::new(db);
    let tm_repo = TmRepository::new(db);

    let (previous, segment, next) = segment_repo
        .get_segment_with_context(segment_id)?
        .ok_or(TmWriteError::SegmentNotFound(*segment_id))?;

    if segment.source.trim().is_empty() {
        return Err(TmWriteError::EmptySource(segment.id));
    }
    if segment.target.trim().is_empty() {
        return Err(TmWriteError::EmptyTarget(segment.id));
    }

    if tm_repo.get_tm(tm_id)?.is_none() {
        return Err(TmWriteError::TmNotFound(*tm_id));
    }

    let project = project_repo
        .get_project(&segment.project_id)?
        .ok_or(TmWriteError::ProjectNotFound(segment.project_id))?;

    let mut tu = TranslationUnit::with_context(
        *tm_id,
        project.source_lang.clone(),
        project.target_lang.clone(),
        segment.source.clone(),
        segment.target.clone(),
        previous.map(|s| s.source),
        next.map(|s| s.source),
    );

    // The whole point of the step: the scope comes from the segment, through the
    // same resolver the lookup path uses.
    let scope = voice::scope_for_segment(db, &segment)?;
    tu.voice_character_key = scope.character_key;
    tu.voice_phase_key = scope.phase_key;

    tu.metadata.project = Some(project.name.clone());
    tu.metadata.filename = project_repo.get_file(&segment.file_id)?.map(|f| f.filename);

    tm_repo.add_tu(&tu)?;

    Ok(tu)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::db::test_support::{insert_test_file, insert_test_project};
    use crate::db::{CharacterRepository, SegmentRepository};
    use crate::models::{
        Character, CharacterPhase, LanguageCode, Segment, SegmentStatus, TranslationMemory,
    };

    /// A project, a file, a TM, and Miyako with a third phase.
    struct Fixture {
        db: Database,
        project_id: Uuid,
        file_id: Uuid,
        tm: TranslationMemory,
        miyako: Character,
        p3: CharacterPhase,
    }

    fn fixture() -> Fixture {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);
        let file_id = insert_test_file(&db, &project_id);

        let tm = TranslationMemory::new_master(
            "Master".to_string(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
        );
        TmRepository::new(&db).create_tm(&tm).unwrap();

        let char_repo = CharacterRepository::new(&db);
        let miyako = Character::new("miyako".into(), "Miyako".into());
        char_repo.create_character(&miyako).unwrap();
        let p3 = CharacterPhase::new(miyako.id, "p3-yandere".into(), "Act 3".into(), 2);
        char_repo.create_phase(&p3).unwrap();

        Fixture {
            db,
            project_id,
            file_id,
            tm,
            miyako,
            p3,
        }
    }

    /// Insert a confirmed segment, optionally attributed and phased.
    fn confirmed(
        fx: &Fixture,
        idx: u32,
        source: &str,
        target: &str,
        speaker: Option<Uuid>,
        phase: Option<Uuid>,
    ) -> Segment {
        let mut segment = Segment::new(fx.file_id, fx.project_id, idx, source.to_string());
        segment.set_target(target.to_string());
        segment.status = SegmentStatus::Reviewed;
        segment.speaker_raw = speaker.map(|_| "Miyako".to_string());
        segment.speaker_id = speaker;
        segment.phase_id = phase;
        SegmentRepository::new(&fx.db)
            .bulk_insert_segments(std::slice::from_ref(&segment))
            .unwrap();
        segment
    }

    // ---------------------------------------------------------
    // The gate: a confirmed segment with a speaker and a phase
    // produces a TU carrying the right keys.
    // ---------------------------------------------------------

    #[test]
    fn a_confirmed_segment_with_speaker_and_phase_yields_a_scoped_tu() {
        let fx = fixture();
        let segment = confirmed(
            &fx,
            0,
            "きらい",
            "I hate you.",
            Some(fx.miyako.id),
            Some(fx.p3.id),
        );

        let tu = add_segment_to_tm(&fx.db, &segment.id, &fx.tm.id).unwrap();

        assert_eq!(tu.voice_character_key.as_deref(), Some("miyako"));
        assert_eq!(tu.voice_phase_key.as_deref(), Some("p3-yandere"));
        assert_eq!(tu.source, "きらい");
        assert_eq!(tu.target, "I hate you.");

        // And it is what was actually stored, not just what was returned.
        let stored = TmRepository::new(&fx.db).get_tu(&tu.id).unwrap().unwrap();
        assert_eq!(stored.voice_scope(), VoiceScope::new("miyako", "p3-yandere"));
    }

    #[test]
    fn a_speakerless_segment_yields_null_voice_keys() {
        let fx = fixture();
        let segment = confirmed(&fx, 0, "こんにちは", "Hello.", None, None);

        let tu = add_segment_to_tm(&fx.db, &segment.id, &fx.tm.id).unwrap();

        assert_eq!(tu.voice_character_key, None);
        assert_eq!(tu.voice_phase_key, None);
        assert!(tu.voice_scope().is_empty(), "voice-neutral, as legacy TUs are");

        let stored = TmRepository::new(&fx.db).get_tu(&tu.id).unwrap().unwrap();
        assert!(stored.voice_scope().is_empty());
    }

    /// An attributed segment whose phase nobody has marked keeps the character
    /// and claims no phase — `PhaseUnconfirmed`, never an invented phase.
    #[test]
    fn a_speaker_without_a_phase_yields_a_character_only_scope() {
        let fx = fixture();
        let segment = confirmed(&fx, 0, "あのね", "Um...", Some(fx.miyako.id), None);

        let tu = add_segment_to_tm(&fx.db, &segment.id, &fx.tm.id).unwrap();

        assert_eq!(tu.voice_scope(), VoiceScope::character("miyako"));
    }

    /// The unit carries its neighbours' source, which is what makes it eligible
    /// for a 101%/102% context match later.
    #[test]
    fn context_comes_from_the_neighbouring_segments() {
        let fx = fixture();
        confirmed(&fx, 0, "before", "before", None, None);
        let segment = confirmed(&fx, 1, "middle", "middle!", None, None);
        confirmed(&fx, 2, "after", "after", None, None);

        let tu = add_segment_to_tm(&fx.db, &segment.id, &fx.tm.id).unwrap();

        assert_eq!(tu.context_prev.as_deref(), Some("before"));
        assert_eq!(tu.context_next.as_deref(), Some("after"));
        assert!(tu.context_prev_hash.is_some(), "101% matching needs the hash");
    }

    #[test]
    fn language_pair_and_provenance_come_from_the_project() {
        let fx = fixture();
        let segment = confirmed(&fx, 0, "犬", "dog", None, None);

        let tu = add_segment_to_tm(&fx.db, &segment.id, &fx.tm.id).unwrap();

        assert_eq!(tu.source_lang.as_str(), "ja-JP");
        assert_eq!(tu.target_lang.as_str(), "en-US");
        assert!(tu.metadata.filename.is_some());
        assert!(tu.metadata.project.is_some());
    }

    // ---------------------------------------------------------
    // Refusals
    // ---------------------------------------------------------

    #[test]
    fn an_untranslated_segment_is_refused() {
        let fx = fixture();
        let segment = confirmed(&fx, 0, "まだ", "   ", None, None);

        assert!(matches!(
            add_segment_to_tm(&fx.db, &segment.id, &fx.tm.id),
            Err(TmWriteError::EmptyTarget(_))
        ));
    }

    #[test]
    fn an_unknown_segment_or_tm_is_an_error_not_a_silent_no_op() {
        let fx = fixture();
        let segment = confirmed(&fx, 0, "犬", "dog", None, None);

        assert!(matches!(
            add_segment_to_tm(&fx.db, &Uuid::new_v4(), &fx.tm.id),
            Err(TmWriteError::SegmentNotFound(_))
        ));
        assert!(matches!(
            add_segment_to_tm(&fx.db, &segment.id, &Uuid::new_v4()),
            Err(TmWriteError::TmNotFound(_))
        ));
    }

    /// Once the character is gone the segment has no nameable voice — the
    /// `ON DELETE SET NULL` clears its `speaker_id` — and the write records
    /// absence rather than erroring or guessing. Already-written TUs keep their
    /// text keys, which is why those are text and not foreign keys.
    #[test]
    fn a_deleted_character_yields_no_scope() {
        let fx = fixture();
        let segment = confirmed(&fx, 0, "誰", "Who?", Some(fx.miyako.id), None);
        CharacterRepository::new(&fx.db)
            .delete_character(&fx.miyako.id)
            .unwrap();

        let tu = add_segment_to_tm(&fx.db, &segment.id, &fx.tm.id).unwrap();

        assert!(tu.voice_scope().is_empty());
    }

    // ---------------------------------------------------------
    // normalize_scope
    // ---------------------------------------------------------

    #[test]
    fn a_phase_without_a_character_is_dropped() {
        let orphan = VoiceScope {
            character_key: None,
            phase_key: Some("p3-yandere".into()),
        };
        assert!(normalize_scope(orphan).is_empty());

        // Whole scopes survive untouched.
        let whole = VoiceScope::new("miyako", "p3-yandere");
        assert_eq!(normalize_scope(whole.clone()), whole);
        assert_eq!(
            normalize_scope(VoiceScope::character("miyako")),
            VoiceScope::character("miyako")
        );
    }

    // =========================================================
    // confirm_to_tm_in_tx — the transaction participant (L04-05)
    // =========================================================
    //
    // Every test here asserts on a `SELECT *` dump of `translation_units`
    // taken through the same connection after the transaction is resolved,
    // never on the returned value alone.

    mod confirm {
        use super::*;

        use std::cell::RefCell;
        use std::collections::HashMap;

        use rusqlite::Connection;

        use crate::db::ProjectRepository;
        use crate::models::{ActorId, OperationId, RevisionToken, TmType};

        type Row = HashMap<String, String>;

        /// `SELECT *` over translation_units, every column stringified, keyed by
        /// column name so an assertion reads as the column it is about.
        fn dump_units(conn: &Connection) -> Vec<Row> {
            let mut stmt = conn
                .prepare("SELECT * FROM translation_units ORDER BY created_at, id")
                .unwrap();
            let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
            stmt.query_map([], |row| {
                let mut out = Row::new();
                for (i, name) in names.iter().enumerate() {
                    let value = match row.get_ref(i)? {
                        rusqlite::types::ValueRef::Null => "NULL".to_string(),
                        rusqlite::types::ValueRef::Integer(v) => v.to_string(),
                        rusqlite::types::ValueRef::Real(v) => v.to_string(),
                        rusqlite::types::ValueRef::Text(t) => {
                            String::from_utf8_lossy(t).into_owned()
                        }
                        rusqlite::types::ValueRef::Blob(b) => format!("<blob {}>", b.len()),
                    };
                    out.insert(name.clone(), value);
                }
                Ok(out)
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
        }

        fn entry_count(conn: &Connection, tm_id: &Uuid) -> i64 {
            conn.query_row(
                "SELECT entry_count FROM translation_memories WHERE id = ?",
                [tm_id.to_string()],
                |row| row.get(0),
            )
            .unwrap()
        }

        /// The four provenance keys, read back out of the stored metadata JSON.
        fn provenance(row: &Row) -> HashMap<String, String> {
            let metadata: crate::models::TuMetadata =
                serde_json::from_str(&row["metadata"]).unwrap();
            metadata.properties
        }

        /// A memory of the given type, created directly so a Project memory
        /// needs no client row. `linked` adds the `project_tm_links` row.
        fn memory(fx: &Fixture, tm_type: TmType, linked: bool) -> TranslationMemory {
            let mut tm = TranslationMemory::new_master(
                format!("{tm_type:?}"),
                LanguageCode::new_unchecked("ja-JP"),
                LanguageCode::new_unchecked("en-US"),
            );
            tm.tm_type = tm_type;
            TmRepository::new(&fx.db).create_tm(&tm).unwrap();
            if linked {
                ProjectRepository::new(&fx.db)
                    .link_tm(&fx.project_id, &tm.id, 0, false)
                    .unwrap();
            }
            tm
        }

        fn actor() -> ActorId {
            ActorId("test:reviewer".to_string())
        }

        fn confirmed_input<'a>(
            fx: &Fixture,
            segment: &'a Segment,
            revision: i64,
            voice: VoiceScope,
        ) -> ConfirmedSegment<'a> {
            ConfirmedSegment {
                segment_id: segment.id,
                project_id: fx.project_id,
                file_id: fx.file_id,
                revision: RevisionToken(revision),
                source: &segment.source,
                target: &segment.target,
                target_present: !segment.target.is_empty(),
                context_prev: None,
                context_next: None,
                voice,
            }
        }

        thread_local! {
            static TRACE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        }

        fn record_sql(sql: &str) {
            TRACE.with(|t| t.borrow_mut().push(sql.to_string()));
        }

        // ---------------------------------------------------------
        // Rule 1: no policy, no reads, no writes
        // ---------------------------------------------------------

        #[test]
        fn none_policy_touches_nothing() {
            let fx = fixture();
            let segment = confirmed(&fx, 0, "きらい", "I hate you.", None, None);

            let mut conn = fx.db.get().unwrap();
            conn.trace(Some(record_sql));
            let tx = conn.transaction().unwrap();
            TRACE.with(|t| t.borrow_mut().clear());

            let receipt = confirm_to_tm_in_tx(
                &tx,
                &confirmed_input(&fx, &segment, 3, VoiceScope::none()),
                &ConfirmTmPolicy::None,
                OperationId(Uuid::new_v4()),
                &actor(),
            )
            .unwrap();

            let statements = TRACE.with(|t| t.borrow().clone());
            tx.commit().unwrap();
            conn.trace(None);

            assert_eq!(receipt, None);
            assert!(
                statements.is_empty(),
                "policy None must execute no SQL at all, saw: {statements:?}"
            );
            assert!(dump_units(&conn).is_empty());
        }

        // ---------------------------------------------------------
        // Rule 2: only a linked Project memory is a destination
        // ---------------------------------------------------------

        #[test]
        fn a_master_tm_is_never_a_destination() {
            let fx = fixture();
            // `fx.tm` is a real TmType::Master row; link it anyway to prove the
            // type check comes before the link check.
            ProjectRepository::new(&fx.db)
                .link_tm(&fx.project_id, &fx.tm.id, 0, false)
                .unwrap();
            let segment = confirmed(&fx, 0, "きらい", "I hate you.", None, None);

            let mut conn = fx.db.get().unwrap();
            let tx = conn.transaction().unwrap();
            let result = confirm_to_tm_in_tx(
                &tx,
                &confirmed_input(&fx, &segment, 3, VoiceScope::none()),
                &ConfirmTmPolicy::ProjectResource { tm_id: fx.tm.id },
                OperationId(Uuid::new_v4()),
                &actor(),
            );
            assert!(
                matches!(
                    result,
                    Err(TmWriteError::ProtectedResource { tm_id, tm_type: TmType::Master })
                        if tm_id == fx.tm.id
                ),
                "{result:?}"
            );
            tx.commit().unwrap();

            assert!(dump_units(&conn).is_empty());
            assert_eq!(entry_count(&conn, &fx.tm.id), 0);
        }

        #[test]
        fn a_reference_tm_is_never_a_destination() {
            let fx = fixture();
            let reference = memory(&fx, TmType::Reference, true);
            let segment = confirmed(&fx, 0, "きらい", "I hate you.", None, None);

            let mut conn = fx.db.get().unwrap();
            let tx = conn.transaction().unwrap();
            let result = confirm_to_tm_in_tx(
                &tx,
                &confirmed_input(&fx, &segment, 3, VoiceScope::none()),
                &ConfirmTmPolicy::ProjectResource { tm_id: reference.id },
                OperationId(Uuid::new_v4()),
                &actor(),
            );
            assert!(
                matches!(
                    result,
                    Err(TmWriteError::ProtectedResource { tm_id, tm_type: TmType::Reference })
                        if tm_id == reference.id
                ),
                "{result:?}"
            );
            tx.commit().unwrap();

            assert!(dump_units(&conn).is_empty());
        }

        #[test]
        fn an_unlinked_project_tm_is_refused() {
            let fx = fixture();
            let unlinked = memory(&fx, TmType::Project, false);
            let segment = confirmed(&fx, 0, "きらい", "I hate you.", None, None);

            let mut conn = fx.db.get().unwrap();
            let tx = conn.transaction().unwrap();
            let result = confirm_to_tm_in_tx(
                &tx,
                &confirmed_input(&fx, &segment, 3, VoiceScope::none()),
                &ConfirmTmPolicy::ProjectResource { tm_id: unlinked.id },
                OperationId(Uuid::new_v4()),
                &actor(),
            );
            assert!(
                matches!(
                    result,
                    Err(TmWriteError::ResourceNotLinked { tm_id, project_id })
                        if tm_id == unlinked.id && project_id == fx.project_id
                ),
                "{result:?}"
            );
            tx.commit().unwrap();

            assert!(dump_units(&conn).is_empty());
        }

        #[test]
        fn a_missing_tm_is_an_error() {
            let fx = fixture();
            let segment = confirmed(&fx, 0, "きらい", "I hate you.", None, None);
            let missing = Uuid::new_v4();

            let mut conn = fx.db.get().unwrap();
            let tx = conn.transaction().unwrap();
            let result = confirm_to_tm_in_tx(
                &tx,
                &confirmed_input(&fx, &segment, 3, VoiceScope::none()),
                &ConfirmTmPolicy::ProjectResource { tm_id: missing },
                OperationId(Uuid::new_v4()),
                &actor(),
            );
            assert!(
                matches!(result, Err(TmWriteError::TmNotFound(id)) if id == missing),
                "{result:?}"
            );
            tx.commit().unwrap();
            assert!(dump_units(&conn).is_empty());
        }

        // ---------------------------------------------------------
        // Rules 4 and 5: the first confirm, and its provenance
        // ---------------------------------------------------------

        #[test]
        fn first_confirm_writes_one_provenanced_unit() {
            let fx = fixture();
            let project_tm = memory(&fx, TmType::Project, true);
            let segment = confirmed(
                &fx,
                0,
                "きらい",
                "I hate you.",
                Some(fx.miyako.id),
                Some(fx.p3.id),
            );
            // The same resolver the lookup path uses, run before the
            // transaction takes the pool's only connection.
            let scope = voice::scope_for_segment(&fx.db, &segment).unwrap();
            assert_eq!(scope, VoiceScope::new("miyako", "p3-yandere"));

            let operation_id = OperationId(Uuid::new_v4());
            let mut conn = fx.db.get().unwrap();
            let tx = conn.transaction().unwrap();
            let receipt = confirm_to_tm_in_tx(
                &tx,
                &confirmed_input(&fx, &segment, 3, scope.clone()),
                &ConfirmTmPolicy::ProjectResource { tm_id: project_tm.id },
                operation_id,
                &actor(),
            )
            .unwrap()
            .expect("a linked project memory is written");
            tx.commit().unwrap();

            assert!(receipt.created);
            assert_eq!(receipt.tm_id, project_tm.id);

            let units = dump_units(&conn);
            assert_eq!(units.len(), 1, "{units:?}");
            let unit = &units[0];
            assert_eq!(unit["id"], receipt.tu_id.to_string());
            assert_eq!(unit["tm_id"], project_tm.id.to_string());
            assert_eq!(unit["source"], "きらい");
            assert_eq!(unit["target"], "I hate you.");
            assert_eq!(unit["origin"], "confirm");
            assert_eq!(unit["created_by"], "test:reviewer");
            assert_eq!(unit["voice_character_key"], "miyako");
            assert_eq!(unit["voice_phase_key"], "p3-yandere");
            assert_eq!(unit["source_lang"], "ja-JP");
            assert_eq!(unit["target_lang"], "en-US");

            let props = provenance(unit);
            assert_eq!(props["confirm.segment_id"], segment.id.to_string());
            assert_eq!(props["confirm.revision"], "3");
            assert_eq!(props["confirm.operation_id"], operation_id.0.to_string());
            assert_eq!(props["confirm.file_id"], fx.file_id.to_string());

            assert_eq!(entry_count(&conn, &project_tm.id), 1);
        }

        #[test]
        fn a_retry_at_the_same_revision_replays_the_unit() {
            let fx = fixture();
            let project_tm = memory(&fx, TmType::Project, true);
            let segment = confirmed(&fx, 0, "きらい", "I hate you.", None, None);
            let policy = ConfirmTmPolicy::ProjectResource { tm_id: project_tm.id };

            let mut conn = fx.db.get().unwrap();
            let tx = conn.transaction().unwrap();
            let first = confirm_to_tm_in_tx(
                &tx,
                &confirmed_input(&fx, &segment, 3, VoiceScope::none()),
                &policy,
                OperationId(Uuid::new_v4()),
                &actor(),
            )
            .unwrap()
            .unwrap();
            tx.commit().unwrap();
            let before = dump_units(&conn);

            // A different operation id: the retry is a new attempt, not a
            // replay of the operation, and still lands on the same unit.
            let tx = conn.transaction().unwrap();
            let second = confirm_to_tm_in_tx(
                &tx,
                &confirmed_input(&fx, &segment, 3, VoiceScope::none()),
                &policy,
                OperationId(Uuid::new_v4()),
                &actor(),
            )
            .unwrap()
            .unwrap();
            tx.commit().unwrap();

            assert!(first.created);
            assert!(!second.created);
            assert_eq!(second.tu_id, first.tu_id);
            assert_eq!(second.tm_id, first.tm_id);
            assert_eq!(dump_units(&conn), before, "the retry changed the table");
            assert_eq!(entry_count(&conn, &project_tm.id), 1);
        }

        #[test]
        fn a_new_revision_is_a_new_unit() {
            let fx = fixture();
            let project_tm = memory(&fx, TmType::Project, true);
            let segment = confirmed(&fx, 0, "きらい", "I hate you.", None, None);
            let policy = ConfirmTmPolicy::ProjectResource { tm_id: project_tm.id };

            let mut conn = fx.db.get().unwrap();
            let tx = conn.transaction().unwrap();
            let first = confirm_to_tm_in_tx(
                &tx,
                &confirmed_input(&fx, &segment, 3, VoiceScope::none()),
                &policy,
                OperationId(Uuid::new_v4()),
                &actor(),
            )
            .unwrap()
            .unwrap();
            tx.commit().unwrap();

            let mut revised = segment.clone();
            revised.set_target("I can't stand you.".to_string());

            let tx = conn.transaction().unwrap();
            let second = confirm_to_tm_in_tx(
                &tx,
                &confirmed_input(&fx, &revised, 4, VoiceScope::none()),
                &policy,
                OperationId(Uuid::new_v4()),
                &actor(),
            )
            .unwrap()
            .unwrap();
            tx.commit().unwrap();

            assert!(second.created);
            assert_ne!(second.tu_id, first.tu_id);

            let units = dump_units(&conn);
            assert_eq!(units.len(), 2, "both revisions are retained");
            let targets: Vec<&str> = units.iter().map(|u| u["target"].as_str()).collect();
            assert!(targets.contains(&"I hate you."));
            assert!(targets.contains(&"I can't stand you."));
            let revisions: Vec<String> = units
                .iter()
                .map(|u| provenance(u)["confirm.revision"].clone())
                .collect();
            assert!(revisions.contains(&"3".to_string()));
            assert!(revisions.contains(&"4".to_string()));
            assert_eq!(entry_count(&conn, &project_tm.id), 2);
        }

        #[test]
        fn forged_text_at_a_known_revision_fails_closed() {
            let fx = fixture();
            let project_tm = memory(&fx, TmType::Project, true);
            let segment = confirmed(&fx, 0, "きらい", "I hate you.", None, None);
            let policy = ConfirmTmPolicy::ProjectResource { tm_id: project_tm.id };

            let mut conn = fx.db.get().unwrap();
            let tx = conn.transaction().unwrap();
            let first = confirm_to_tm_in_tx(
                &tx,
                &confirmed_input(&fx, &segment, 3, VoiceScope::none()),
                &policy,
                OperationId(Uuid::new_v4()),
                &actor(),
            )
            .unwrap()
            .unwrap();
            tx.commit().unwrap();
            let before = dump_units(&conn);

            // Same segment, same revision, different words.
            let mut forged = segment.clone();
            forged.set_target("I love you.".to_string());

            let tx = conn.transaction().unwrap();
            let result = confirm_to_tm_in_tx(
                &tx,
                &confirmed_input(&fx, &forged, 3, VoiceScope::none()),
                &policy,
                OperationId(Uuid::new_v4()),
                &actor(),
            );
            assert!(
                matches!(
                    result,
                    Err(TmWriteError::ProvenanceMismatch { tu_id, segment_id, revision })
                        if tu_id == first.tu_id
                            && segment_id == segment.id
                            && revision == RevisionToken(3)
                ),
                "{result:?}"
            );
            tx.commit().unwrap();

            assert_eq!(dump_units(&conn), before);
        }

        // ---------------------------------------------------------
        // Rule 3: nothing to reuse
        // ---------------------------------------------------------

        #[test]
        fn a_present_empty_target_is_refused() {
            let fx = fixture();
            let project_tm = memory(&fx, TmType::Project, true);
            let segment = confirmed(&fx, 0, "……", "", None, None);
            let policy = ConfirmTmPolicy::ProjectResource { tm_id: project_tm.id };

            let mut conn = fx.db.get().unwrap();
            let tx = conn.transaction().unwrap();

            // ("", present): a deliberate silence, not a translation to reuse.
            let mut input = confirmed_input(&fx, &segment, 1, VoiceScope::none());
            input.target_present = true;
            let result = confirm_to_tm_in_tx(
                &tx,
                &input,
                &policy,
                OperationId(Uuid::new_v4()),
                &actor(),
            );
            assert!(
                matches!(result, Err(TmWriteError::EmptyTarget(id)) if id == segment.id),
                "{result:?}"
            );

            // ("", absent): untranslated.
            input.target_present = false;
            let result = confirm_to_tm_in_tx(
                &tx,
                &input,
                &policy,
                OperationId(Uuid::new_v4()),
                &actor(),
            );
            assert!(matches!(result, Err(TmWriteError::EmptyTarget(_))), "{result:?}");

            // Whitespace-only, present: still nothing to reuse.
            input.target = "   ";
            input.target_present = true;
            let result = confirm_to_tm_in_tx(
                &tx,
                &input,
                &policy,
                OperationId(Uuid::new_v4()),
                &actor(),
            );
            assert!(matches!(result, Err(TmWriteError::EmptyTarget(_))), "{result:?}");

            // And a blank source with a real target.
            input.source = " ";
            input.target = "Silence.";
            let result = confirm_to_tm_in_tx(
                &tx,
                &input,
                &policy,
                OperationId(Uuid::new_v4()),
                &actor(),
            );
            assert!(
                matches!(result, Err(TmWriteError::EmptySource(id)) if id == segment.id),
                "{result:?}"
            );

            tx.commit().unwrap();
            assert!(dump_units(&conn).is_empty());
            assert_eq!(entry_count(&conn, &project_tm.id), 0);
        }

        // ---------------------------------------------------------
        // Rule 6 / atomicity: the write lives on the caller's transaction
        // ---------------------------------------------------------

        #[test]
        fn a_rolled_back_transaction_leaves_no_unit() {
            let fx = fixture();
            let project_tm = memory(&fx, TmType::Project, true);
            let segment = confirmed(&fx, 0, "きらい", "I hate you.", None, None);

            let mut conn = fx.db.get().unwrap();
            let tx = conn.transaction().unwrap();
            let receipt = confirm_to_tm_in_tx(
                &tx,
                &confirmed_input(&fx, &segment, 3, VoiceScope::none()),
                &ConfirmTmPolicy::ProjectResource { tm_id: project_tm.id },
                OperationId(Uuid::new_v4()),
                &actor(),
            )
            .unwrap()
            .unwrap();
            assert!(receipt.created);

            // Visible inside the transaction...
            let inside = dump_units(&tx);
            assert_eq!(inside.len(), 1);
            assert_eq!(inside[0]["id"], receipt.tu_id.to_string());

            // ...and gone once the caller rolls back, which is what proves the
            // participant wrote on `tx` and did not open a connection of its own.
            tx.rollback().unwrap();

            assert!(dump_units(&conn).is_empty());
            assert_eq!(entry_count(&conn, &project_tm.id), 0);

            // The pool's only connection is the one we hold: had the participant
            // fetched another it would have blocked or failed above.
        }

        /// A caller-supplied phase without a character is normalised away, the
        /// same rule `normalize_scope` applies for every other caller.
        #[test]
        fn an_orphan_phase_key_is_not_stored() {
            let fx = fixture();
            let project_tm = memory(&fx, TmType::Project, true);
            let segment = confirmed(&fx, 0, "きらい", "I hate you.", None, None);
            let orphan = VoiceScope {
                character_key: None,
                phase_key: Some("p3-yandere".into()),
            };

            let mut conn = fx.db.get().unwrap();
            let tx = conn.transaction().unwrap();
            confirm_to_tm_in_tx(
                &tx,
                &confirmed_input(&fx, &segment, 3, orphan),
                &ConfirmTmPolicy::ProjectResource { tm_id: project_tm.id },
                OperationId(Uuid::new_v4()),
                &actor(),
            )
            .unwrap()
            .unwrap();
            tx.commit().unwrap();

            let units = dump_units(&conn);
            assert_eq!(units[0]["voice_character_key"], "NULL");
            assert_eq!(units[0]["voice_phase_key"], "NULL");
        }

        /// The policy's wire shape: explicit, closed, snake_case.
        #[test]
        fn policy_serializes_explicitly() {
            let none: ConfirmTmPolicy = serde_json::from_str("\"none\"").unwrap();
            assert_eq!(none, ConfirmTmPolicy::None);

            let id = Uuid::new_v4();
            let json = format!("{{\"project_resource\":{{\"tm_id\":\"{id}\"}}}}");
            let resource: ConfirmTmPolicy = serde_json::from_str(&json).unwrap();
            assert_eq!(resource, ConfirmTmPolicy::ProjectResource { tm_id: id });
            assert_eq!(serde_json::to_string(&resource).unwrap(), json);

            // No guessing: an unknown key is rejected rather than read as None.
            assert!(serde_json::from_str::<ConfirmTmPolicy>("{\"master\":{}}").is_err());
        }
    }
}
