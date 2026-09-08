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
}
