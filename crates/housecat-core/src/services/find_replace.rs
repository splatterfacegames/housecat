//! The target-presence rule for find/replace (packet L08-03).
//!
//! Find/replace edits target *text*; it never decides whether a target
//! exists. The proposal's named rule:
//!
//! > find/replace skips absent targets and preserves presence when replacement
//! > turns a present nonempty target into present-empty.
//!
//! This module is that rule in one place. It is deliberately pure — it takes a
//! segment and a compiled pattern and returns the next [`TargetState`] or
//! `None` — so the desktop command, the CLI subcommand and the MCP tool can all
//! call it and then persist the returned pair. The three adapters still carry
//! their own copies of this loop today (see the packet report); they are not
//! owned by this packet and are listed there as the remaining sites.

use regex::Regex;

use crate::models::operation_v2::TargetState;
use crate::models::Segment;

/// Outcome of applying a replacement to one segment's target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replacement {
    /// How many matches the pattern found in the target text.
    pub match_count: u32,
    /// The target after replacement. Presence is carried over from the
    /// segment unchanged: a present target that becomes `""` is present-empty.
    pub next: TargetState,
}

/// Apply `pattern` → `replacement` to a segment's target text.
///
/// Returns `None` when the segment is not a candidate: its target is absent
/// (there is no text to search, and writing `""` would silently turn "never
/// translated" into "deliberately blank"), or the pattern does not match.
/// The caller decides about locked segments and search scope; those are
/// policy, not the presence rule.
pub fn replace_in_target(
    segment: &Segment,
    pattern: &Regex,
    replacement: &str,
) -> Option<Replacement> {
    if !segment.target_present {
        return None;
    }
    let match_count = pattern.find_iter(&segment.target).count() as u32;
    if match_count == 0 {
        return None;
    }
    let text = pattern.replace_all(&segment.target, replacement).into_owned();
    Some(Replacement {
        match_count,
        next: TargetState::present(text),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn segment(state: TargetState) -> Segment {
        let mut segment = Segment::new(Uuid::new_v4(), Uuid::new_v4(), 0, "x".into());
        segment.set_target_state(state);
        segment
    }

    #[test]
    fn replacement_that_empties_a_present_target_keeps_it_present() {
        let segment = segment(TargetState::present("x".into()));
        let pattern = Regex::new("x").unwrap();
        let outcome = replace_in_target(&segment, &pattern, "").unwrap();
        assert_eq!(outcome.match_count, 1);
        assert_eq!(outcome.next, TargetState::present(String::new()), "(\"\", 1) not (\"\", 0)");
    }

    #[test]
    fn absent_targets_are_skipped_even_when_the_pattern_matches_empty() {
        let segment = segment(TargetState::absent());
        let pattern = Regex::new("^$").unwrap();
        assert!(pattern.is_match(""), "the pattern would match an empty string");
        assert!(replace_in_target(&segment, &pattern, "filled").is_none());
    }

    #[test]
    fn present_empty_targets_stay_present_empty() {
        let segment = segment(TargetState::present(String::new()));
        let pattern = Regex::new("^$").unwrap();
        let outcome = replace_in_target(&segment, &pattern, "").unwrap();
        assert_eq!(outcome.next, TargetState::present(String::new()));
    }

    #[test]
    fn nonmatching_targets_are_untouched() {
        let segment = segment(TargetState::present("hello".into()));
        let pattern = Regex::new("zzz").unwrap();
        assert!(replace_in_target(&segment, &pattern, "").is_none());
    }

    #[test]
    fn ordinary_replacement_counts_matches_and_keeps_presence() {
        let segment = segment(TargetState::present("a-b-c".into()));
        let pattern = Regex::new("-").unwrap();
        let outcome = replace_in_target(&segment, &pattern, "+").unwrap();
        assert_eq!(outcome.match_count, 2);
        assert_eq!(outcome.next, TargetState::present("a+b+c".into()));
    }
}
