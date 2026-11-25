//! `housecat-headless do <action>`: every action in
//! `housecat_core::services::actions`, as a subcommand generated from its
//! description. Nothing here knows any particular action: a new entry in the
//! registry appears here, in the MCP tool list and in the command palette
//! without a line being written in a front end.
//!
//! ```text
//! housecat-headless do --help
//! housecat-headless do kit_import --project-id <uuid> --path <kit folder> [--dry-run]
//! ```
//!
//! The result is printed as JSON on stdout. A refusal prints nothing on
//! stdout, as every other subcommand's failure does; `{"error": ..., "next":
//! ...}` goes to stderr as JSON and the process exits with code 1.

use clap::{Arg, ArgAction, Args, Command};
use housecat_core::services::actions::{self, ParamKind, Spec};
use serde_json::{Map, Value};

use super::Runtime;

#[derive(Args)]
pub struct DoArgs {
    /// The action and its flags; `do --help` lists the actions
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, num_args = 0..)]
    rest: Vec<String>,
}

/// `project_id` as `project-id`. clap wants `&'static str` for a flag name;
/// the handful of names are leaked once per process, which is the whole
/// lifetime of a command-line run.
fn flag(name: &str) -> &'static str {
    Box::leak(name.replace('_', "-").into_boxed_str())
}

/// The clap command for one action, built from its description.
fn subcommand(spec: &Spec) -> Command {
    let mut about = spec.about.to_string();
    if let Some(journey) = spec.journey {
        about.push_str(&format!(" (journey {journey})"));
    }
    let mut command = Command::new(spec.id).about(spec.title).long_about(about);
    for param in spec.params {
        let mut arg = Arg::new(param.name)
            .long(flag(param.name))
            .help(param.about)
            .required(param.required);
        arg = match param.kind {
            ParamKind::UuidList => arg.action(ArgAction::Append).value_name("UUID"),
            ParamKind::TextList => arg.action(ArgAction::Append).value_name("TEXT"),
            ParamKind::Uuid => arg.action(ArgAction::Set).value_name("UUID"),
            ParamKind::Path => arg.action(ArgAction::Set).value_name("PATH"),
            // Text is whatever the person means, a leading hyphen included
            // (`--find -1`, `--message "- fix"`).
            ParamKind::Text => arg.action(ArgAction::Set).value_name("TEXT").allow_hyphen_values(true),
            // JSON written as text; the action parses it.
            ParamKind::JsonText => arg.action(ArgAction::Set).value_name("JSON"),
            // May be empty: `--target ""` is an intentionally empty value.
            ParamKind::AnyText => arg.action(ArgAction::Set).value_name("TEXT").allow_hyphen_values(true),
            ParamKind::Integer => arg
                .action(ArgAction::Set)
                .value_name("N")
                .allow_negative_numbers(true)
                .value_parser(clap::value_parser!(i64)),
            // `--flag` alone means true; `--flag false` says false, which a
            // flag that defaults to true needs.
            ParamKind::Boolean => arg
                .action(ArgAction::Set)
                .value_name("BOOL")
                .num_args(0..=1)
                .default_missing_value("true")
                .value_parser(clap::value_parser!(bool)),
            // A JSON object, written as JSON: --patch '{"target": {"set": "..."}}'.
            ParamKind::Object => arg.action(ArgAction::Set).value_name("JSON").value_parser(json_object),
            // One JSON object per flag: --changes '{...}' --changes '{...}'.
            ParamKind::ObjectList => {
                arg.action(ArgAction::Append).value_name("JSON").value_parser(json_object)
            }
        };
        command = command.arg(arg);
    }
    if spec.writes {
        command = command.arg(
            Arg::new("dry_run")
                .long("dry-run")
                .action(ArgAction::SetTrue)
                .help("Report what would happen without writing anything"),
        );
    }
    command
}

/// A flag whose value is a JSON object.
fn json_object(raw: &str) -> Result<Value, String> {
    match serde_json::from_str::<Value>(raw) {
        Ok(value) if value.is_object() => Ok(value),
        Ok(_) => Err("expected a JSON object, such as '{\"key\": \"value\"}'".to_string()),
        Err(error) => Err(format!("not valid JSON ({error}); pass a JSON object in quotes")),
    }
}

/// The whole `do` command: one subcommand per registered action.
pub(crate) fn command() -> Command {
    let mut command = Command::new("housecat-headless do")
        .about("Run an action from the registry (the same actions the MCP server offers as tools)")
        .subcommand_required(true)
        .arg_required_else_help(true);
    for action in actions::all() {
        command = command.subcommand(subcommand(&action.spec));
    }
    command
}

/// Parse `do`'s arguments into an action id and its JSON arguments.
pub(crate) fn parse(rest: &[String]) -> Result<(String, Map<String, Value>), clap::Error> {
    let matches = command()
        .try_get_matches_from(std::iter::once("housecat-headless do".to_string()).chain(rest.iter().cloned()))?;
    let (id, sub) = matches.subcommand().expect("a subcommand is required");
    let spec = &actions::find(id).expect("subcommands come from the registry").spec;
    let mut arguments = Map::new();
    for param in spec.params {
        match param.kind {
            ParamKind::UuidList | ParamKind::TextList => {
                if let Some(values) = sub.get_many::<String>(param.name) {
                    arguments.insert(
                        param.name.to_string(),
                        Value::Array(values.cloned().map(Value::String).collect()),
                    );
                }
            }
            ParamKind::Integer => {
                if let Some(value) = sub.get_one::<i64>(param.name) {
                    arguments.insert(param.name.to_string(), Value::from(*value));
                }
            }
            ParamKind::Boolean => {
                if let Some(value) = sub.get_one::<bool>(param.name) {
                    arguments.insert(param.name.to_string(), Value::Bool(*value));
                }
            }
            ParamKind::Object => {
                if let Some(value) = sub.get_one::<Value>(param.name) {
                    arguments.insert(param.name.to_string(), value.clone());
                }
            }
            ParamKind::ObjectList => {
                if let Some(values) = sub.get_many::<Value>(param.name) {
                    arguments.insert(param.name.to_string(), Value::Array(values.cloned().collect()));
                }
            }
            _ => {
                if let Some(value) = sub.get_one::<String>(param.name) {
                    arguments.insert(param.name.to_string(), Value::String(value.clone()));
                }
            }
        }
    }
    if spec.writes && sub.get_flag("dry_run") {
        arguments.insert("dry_run".to_string(), Value::Bool(true));
    }
    Ok((id.to_string(), arguments))
}

impl DoArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        let (id, arguments) = match parse(&self.rest) {
            Ok(parsed) => parsed,
            // Help and usage errors: clap prints them and picks the exit code.
            Err(error) => error.exit(),
        };
        // An action is synchronous and may wait (a machine-translation
        // provider, the credential store), so it runs on a blocking thread.
        let db = std::sync::Arc::clone(&rt.db);
        let outcome = tokio::task::spawn_blocking(move || {
            actions::run_with_host(&db, &id, &arguments, "cli:local", &crate::keys::StoredKeys)
        })
        .await?;
        match outcome {
            Ok(value) => {
                println!("{}", serde_json::to_string_pretty(&value)?);
                Ok(())
            }
            Err(failure) => {
                eprintln!("{}", serde_json::to_string_pretty(&failure)?);
                std::process::exit(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn every_registered_action_is_a_subcommand_with_its_flags() {
        let command = command();
        for action in actions::all() {
            let sub = command
                .get_subcommands()
                .find(|sub| sub.get_name() == action.spec.id)
                .unwrap_or_else(|| panic!("{} has no subcommand", action.spec.id));
            for param in action.spec.params {
                let arg = sub
                    .get_arguments()
                    .find(|arg| arg.get_id() == param.name)
                    .unwrap_or_else(|| panic!("{} lacks --{}", action.spec.id, flag(param.name)));
                assert_eq!(arg.is_required_set(), param.required, "{}.{}", action.spec.id, param.name);
            }
            let has_dry_run = sub.get_arguments().any(|arg| arg.get_id() == "dry_run");
            assert_eq!(has_dry_run, action.spec.writes, "{}", action.spec.id);
        }
        command.debug_assert();
    }

    #[test]
    fn flags_become_the_arguments_the_registry_expects() {
        let id = "0b0e7a52-3a0e-4d53-9d0c-6f8f7e1d2c11";
        let (action, arguments) =
            parse(&words(&format!("kit_import --project-id {id} --path some/kit --dry-run"))).unwrap();
        assert_eq!(action, "kit_import");
        assert_eq!(arguments["project_id"], Value::String(id.to_string()));
        assert_eq!(arguments["path"], Value::String("some/kit".to_string()));
        assert_eq!(arguments["dry_run"], Value::Bool(true));

        let (_, arguments) = parse(&words(&format!(
            "file_restore_removed --file-id {id} --segment-ids {id} --segment-ids {id}"
        )))
        .unwrap();
        assert_eq!(arguments["segment_ids"].as_array().unwrap().len(), 2);
        assert!(arguments.get("dry_run").is_none());

        // Every kind of parameter has a flag: a number, a string that may be
        // empty, a JSON object, a boolean with and without a value.
        let (_, arguments) = parse(&words(&format!(
            "segment_edit_v2 --segment-id {id} --operation-id {id} --expected-revision 3 --patch {{\"target\":{{\"set\":\"\"}}}}"
        )))
        .unwrap();
        assert_eq!(arguments["expected_revision"], Value::from(3));
        assert_eq!(arguments["patch"]["target"]["set"], Value::String(String::new()));
        let update = vec![
            "segment_update".to_string(),
            "--id".into(), id.into(),
            "--operation-id".into(), id.into(),
            "--expected-revision".into(), "0".into(),
            "--target".into(), String::new(),
        ];
        let (_, arguments) = parse(&update).unwrap();
        assert_eq!(arguments["target"], Value::String(String::new()));
        let (_, arguments) =
            parse(&words(&format!("project_tm_link --project-id {id} --tm-id {id} --read-only --priority -1"))).unwrap();
        assert_eq!(arguments["read_only"], Value::Bool(true));
        assert_eq!(arguments["priority"], Value::from(-1));
        let (_, arguments) =
            parse(&words(&format!("project_tm_relink --project-id {id} --tm-id {id} --read-only false"))).unwrap();
        assert_eq!(arguments["read_only"], Value::Bool(false));
        let (_, arguments) = parse(&words(&format!(
            "tm_find_matches --project-id {id} --text hello --source-lang ja --target-lang en --tm-ids {id} --tm-ids {id}"
        )))
        .unwrap();
        assert_eq!(arguments["tm_ids"].as_array().unwrap().len(), 2);
        assert!(parse(&words(&format!("segment_list --project-id {id} --limit many"))).is_err());
        assert!(parse(&words(&format!(
            "segment_edit_v2 --segment-id {id} --operation-id {id} --expected-revision 3 --patch not-json"
        )))
        .is_err());

        // A list of JSON objects is one flag per object.
        let (_, arguments) = parse(&words(&format!(
            "segment_grid_v2 --project-id {id} --operation-id {id} --groups {{\"a\":1}} --groups {{\"b\":2}}"
        )))
        .unwrap();
        assert_eq!(arguments["groups"], serde_json::json!([{ "a": 1 }, { "b": 2 }]));

        // Text may begin with a hyphen.
        let (_, arguments) =
            parse(&words(&format!("segment_find --project-id {id} --find -1 --replace -2"))).unwrap();
        assert_eq!(arguments["find"], Value::String("-1".to_string()));
        assert_eq!(arguments["replace"], Value::String("-2".to_string()));

        // A read has no --dry-run, and a missing required flag is a usage error.
        assert!(parse(&words(&format!("kit_list --project-id {id} --dry-run"))).is_err());
        assert!(parse(&words("kit_import --path some/kit")).is_err());
        assert!(parse(&words("no_such_action")).is_err());
    }
}
