//! Desktop startup options. Tests use a separate database, never the default corpus.

use std::ffi::OsString;
use std::path::PathBuf;

/// Parse the desktop's optional `--db PATH` override before opening any database.
/// Reject malformed arguments rather than accidentally opening the personal corpus.
pub fn database_argument(args: impl IntoIterator<Item = OsString>) -> Result<Option<PathBuf>, String> {
    let mut args = args.into_iter();
    let mut database = None;
    while let Some(argument) = args.next() {
        if argument != "--db" {
            return Err("Unknown startup argument. Usage: housecat [--db PATH]".into());
        }
        if database.is_some() {
            return Err("--db may only be specified once".into());
        }
        let value = args.next().ok_or("--db requires a database file path")?;
        if value.to_string_lossy().trim().is_empty() || value.to_string_lossy().starts_with("--") {
            return Err("--db requires a nonempty database file path".into());
        }
        database = Some(PathBuf::from(value));
    }
    Ok(database)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::path::PathBuf;

    fn parse(args: &[&str]) -> Result<Option<PathBuf>, String> {
        database_argument(args.iter().map(OsString::from))
    }

    #[test]
    fn no_override_keeps_the_normal_desktop_location() {
        assert_eq!(parse(&[]).unwrap(), None);
    }

    #[test]
    fn explicit_database_preserves_spaces_and_unicode() {
        assert_eq!(parse(&["--db", "B:/fixture 日本語/housecat.db"]).unwrap(),
                   Some(PathBuf::from("B:/fixture 日本語/housecat.db")));
    }

    #[test]
    fn invalid_override_never_falls_back_to_the_personal_database() {
        for args in [vec!["--db"], vec!["--db", ""], vec!["--db", "--db"],
                     vec!["--db", "one.db", "--db", "two.db"], vec!["--unknown"]] {
            assert!(parse(&args).is_err(), "must reject {args:?}");
        }
    }
}
