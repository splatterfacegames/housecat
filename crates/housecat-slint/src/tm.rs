//! The translation memory pane (journeys H-11 and H-12): what each match is
//! called on screen and to a screen reader. The matches themselves come from
//! `services::tm_match` through [`crate::workspace::Workspace::matches`];
//! nothing here ranks or filters them.

use housecat_core::models::{TmMatch, TmMatchType, TmSourceType};

/// How many matches have a Ctrl+digit shortcut.
pub const SHORTCUTS: usize = 9;

/// Where a match came from, as the translator reads it. A client memory is
/// quarantined from client packages, and says so.
pub fn origin(found: &TmMatch) -> &'static str {
    match found.tm_source {
        Some(TmSourceType::Master) => "master TM",
        Some(TmSourceType::Project) => "project TM",
        Some(TmSourceType::Client) => "client TM (quarantined)",
        Some(TmSourceType::Reference) => "reference TM",
        Some(TmSourceType::Mt) => "machine translation",
        None if found.from_project_tm => "project TM",
        None => "master TM",
    }
}

/// What kind of match it is, with its score. An out-of-voice exact match is
/// named as such and shows the penalty that demoted it: the words are the
/// same, but it was said by another character or in another phase.
pub fn kind(found: &TmMatch) -> String {
    let penalty = found.penalty_applied.filter(|penalty| *penalty > 0);
    let base = match found.match_type {
        TmMatchType::ContextDouble => "102% context match".to_string(),
        TmMatchType::ContextSingle => "101% context match".to_string(),
        TmMatchType::Exact => "100% match".to_string(),
        TmMatchType::ExactOutOfVoice => format!("{}%, same words in a different voice", found.score),
        TmMatchType::Fuzzy => format!("{}% fuzzy match", found.score),
    };
    match penalty {
        Some(penalty) if found.match_type != TmMatchType::ExactOutOfVoice => {
            format!("{base} (less {penalty}%)")
        }
        _ => base,
    }
}

/// The match's title line: its number (the digit that inserts it), kind and
/// origin.
pub fn title(index: usize, found: &TmMatch) -> String {
    let number = if index < SHORTCUTS { format!("{}. ", index + 1) } else { String::new() };
    format!("{number}{} · {}", kind(found), origin(found))
}

/// Compact mono score badge ("102", "101", "100", "90", "84", "MT").
pub fn score_badge(found: &TmMatch) -> String {
    if found.tm_source == Some(TmSourceType::Mt) {
        return "MT".to_string();
    }
    match found.match_type {
        TmMatchType::ContextDouble => "102".to_string(),
        TmMatchType::ContextSingle => "101".to_string(),
        TmMatchType::Exact => "100".to_string(),
        TmMatchType::ExactOutOfVoice | TmMatchType::Fuzzy => found.score.to_string(),
    }
}

/// What a screen reader says when the row's matches change.
pub fn announcement(matches: &[TmMatch]) -> String {
    match matches.first() {
        None => "No translation memory matches".to_string(),
        Some(best) => format!(
            "{} translation memory match{}, best {} from the {}",
            matches.len(),
            if matches.len() == 1 { "" } else { "es" },
            kind(best),
            origin(best)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use housecat_core::models::{LanguageCode, TranslationUnit};
    use uuid::Uuid;

    fn found(match_type: TmMatchType, score: u8, source: Option<TmSourceType>, penalty: Option<u8>) -> TmMatch {
        TmMatch {
            tu: TranslationUnit::new(
                Uuid::new_v4(),
                LanguageCode::new_unchecked("ja"),
                LanguageCode::new_unchecked("en"),
                "おはよう".into(),
                "Good morning.".into(),
            ),
            score,
            match_type,
            differences: None,
            from_project_tm: source == Some(TmSourceType::Project),
            original_score: None,
            penalty_applied: penalty,
            tm_source: source,
        }
    }

    #[test]
    fn every_kind_of_match_is_named_with_its_origin() {
        let context = found(TmMatchType::ContextDouble, 102, Some(TmSourceType::Master), None);
        assert_eq!(title(0, &context), "1. 102% context match · master TM");
        let single = found(TmMatchType::ContextSingle, 101, Some(TmSourceType::Project), None);
        assert_eq!(title(1, &single), "2. 101% context match · project TM");
        let client = found(TmMatchType::Exact, 100, Some(TmSourceType::Client), None);
        assert_eq!(title(2, &client), "3. 100% match · client TM (quarantined)");
        let voice = found(TmMatchType::ExactOutOfVoice, 90, Some(TmSourceType::Project), Some(10));
        assert_eq!(kind(&voice), "90%, same words in a different voice");
        let fuzzy = found(TmMatchType::Fuzzy, 83, None, Some(2));
        assert_eq!(title(9, &fuzzy), "83% fuzzy match (less 2%) · master TM");
        assert_eq!(
            announcement(&[context, single]),
            "2 translation memory matches, best 102% context match from the master TM"
        );
        assert_eq!(announcement(&[]), "No translation memory matches");
    }
}
