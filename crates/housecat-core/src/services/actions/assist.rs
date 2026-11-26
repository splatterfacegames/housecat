//! Advisory LLM actions for segments (journeys H-18 & H-25).

use serde_json::Value;

use super::{
    block_on, from_context, optional, required, to_value, write, Action, Args, Context, Db,
    Failure, ParamKind, NEXT_RETRY,
};
use crate::services::llm_assist::{
    self, AskLlmRequest, DraftInCharacterRequest, LlmAssistError, LlmProvider,
};

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: write(
            "segment_ask_llm",
            "Ask an LLM about this line",
            "Ask an advisory question about one segment using strictly scoped project context: \
             source, current target, speaker character card, matching glossary terms, and top \
             voice-scoped TM matches. Preview-gated via `dry_run` (returns exact context counts \
             without touching the network). Strictly advisory — never modifies any segment \
             (`changed: false`).",
            "H-18",
            &[
                from_context("segment_id", Context::Segment, "The segment to ask about"),
                required("question", ParamKind::Text, "The translator's question about this line"),
                required("provider", ParamKind::Text, "LLM provider: openai, openai_compatible, or ollama"),
                optional("model", ParamKind::Text, "Model name (defaults to provider default)"),
                optional("endpoint", ParamKind::Text, "Base URL (for openai_compatible or ollama)"),
                optional("api_key", ParamKind::Text, "API key; falls back to the stored host key"),
                optional("include_tm", ParamKind::Boolean, "Include top TM matches in context (default true)"),
                optional("include_glossary", ParamKind::Boolean, "Include matching project glossary terms (default true)"),
                optional("include_card", ParamKind::Boolean, "Include speaker's character card brief (default true)"),
            ],
        ),
        run: segment_ask_llm,
    },
    Action {
        spec: write(
            "segment_draft_in_character",
            "Draft candidate lines in character",
            "Generate 1 to 5 advisory candidate translations for a segment strictly in the \
             speaker's voice, using their character card, same-phase approved example lines, \
             project glossary hints, and optional tone direction. Preview-gated via `dry_run`. \
             Strictly advisory — never auto-inserts into any segment (`changed: false`).",
            "H-25",
            &[
                from_context("segment_id", Context::Segment, "The segment to draft in character"),
                required("provider", ParamKind::Text, "LLM provider: openai, openai_compatible, or ollama"),
                optional("model", ParamKind::Text, "Model name (defaults to provider default)"),
                optional("endpoint", ParamKind::Text, "Base URL (for openai_compatible or ollama)"),
                optional("api_key", ParamKind::Text, "API key; falls back to the stored host key"),
                optional("direction", ParamKind::Text, "Optional translator tone/style direction for this take"),
                optional("count", ParamKind::Integer, "Number of candidate drafts to request (1 to 5, default 2)"),
                optional("max_examples", ParamKind::Integer, "Maximum same-phase approved examples to include (0 to 10, default 5)"),
            ],
        ),
        run: segment_draft_in_character,
    },
];

fn assist_failure(error: LlmAssistError) -> Failure {
    let next = match &error {
        LlmAssistError::SegmentNotFound(_) => {
            "List segments with segment_list and pass a valid `segment_id`."
        }
        LlmAssistError::UnsupportedProvider(_) => {
            "Pass `provider` as `openai`, `openai_compatible`, or `ollama`."
        }
        LlmAssistError::NoCharacterCard => {
            "Bind this line's speaker to a character card (speaker_map or voice_set_speaker) first."
        }
        LlmAssistError::MissingApiKey(_) => {
            "Pass `api_key`, set the provider environment variable, or configure it in Settings."
        }
        LlmAssistError::InvalidArgument(_) => {
            "Check `question`, `count` (1..5), or `max_examples` (0..10) and try again."
        }
        LlmAssistError::Provider(_) => {
            "Check `endpoint`, `model`, and network connectivity; use `dry_run: true` to inspect the context without calling the provider."
        }
        _ => NEXT_RETRY,
    };
    Failure::new(error.to_string(), next)
}

fn resolve_key(args: &Args<'_>, provider_name: &str) -> Option<String> {
    args.text("api_key")
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_string)
        .or_else(|| args.host.api_key(provider_name))
}

fn segment_ask_llm(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let provider_name = args.text("provider").unwrap_or_default();
    let provider = LlmProvider::parse(provider_name).map_err(assist_failure)?;
    let req = AskLlmRequest {
        segment_id: args.uuid("segment_id"),
        question: args.text("question").unwrap_or_default().to_string(),
        provider,
        model: args.text("model").map(str::to_string),
        endpoint: args.text("endpoint").map(str::to_string),
        api_key: resolve_key(args, provider_name),
        include_tm: args.boolean("include_tm").unwrap_or(true),
        include_glossary: args.boolean("include_glossary").unwrap_or(true),
        include_card: args.boolean("include_card").unwrap_or(true),
        dry_run: args.dry_run,
    };
    let report = block_on(llm_assist::ask_llm_about_segment(db, &req))?
        .map_err(assist_failure)?;
    to_value(&report)
}

fn segment_draft_in_character(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let provider_name = args.text("provider").unwrap_or_default();
    let provider = LlmProvider::parse(provider_name).map_err(assist_failure)?;
    let count = args.integer_in("count", 1, 5)?.unwrap_or(2) as usize;
    let max_examples = args.integer_in("max_examples", 0, 10)?.unwrap_or(5) as usize;
    let req = DraftInCharacterRequest {
        segment_id: args.uuid("segment_id"),
        provider,
        model: args.text("model").map(str::to_string),
        endpoint: args.text("endpoint").map(str::to_string),
        api_key: resolve_key(args, provider_name),
        direction: args.text("direction").map(str::to_string),
        count,
        max_examples,
        dry_run: args.dry_run,
    };
    let report = block_on(llm_assist::draft_in_character(db, &req))?
        .map_err(assist_failure)?;
    to_value(&report)
}
