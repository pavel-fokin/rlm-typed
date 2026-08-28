use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::provider::{Message, Provider, ToolCall, Usage};
use crate::{Entry, Index};

const MAX_CALLS: u64 = 50;

/// Bump when any prompt / tool description / nudge changes. Frozen for Run B.
pub const PROMPT_VERSION: &str = "runb-1";

const STUFF_SYSTEM: &str =
    "Answer the question using only the corpus. Reply with just the answer, no explanation.";

const RLM_SYSTEM_TMPL: &str = "You are answering a question about a corpus you cannot see directly.\n\
     It has {n} entries with string ids \"0\"..\"{last_id}\", totaling {chars} characters.\n\
     Inspect it with tools, then call `final` with your answer.\n\n\
     Tools:\n\
     - peek(id, offset, length): a substring of one entry's text.\n\
     - grep(pattern): {id, line} for lines matching a regex. Only finds literal\n\
       matches, so it misses entries about a topic that don't use the search words.\n\
     - recurse(question, ids): asks a fresh model the question over ONLY those ids\n\
       and returns its answer. The child sees the full text of just those entries.\n\
     - final(answer): end.\n\n\
     For \"how many / which entries are about X\" questions you must cover every\n\
     entry, not just keyword hits. The reliable way: recurse over all ids (split\n\
     into batches if there are many), ask each child which of its entries are\n\
     about X, then combine. Answer counts as a bare number and id lists as the\n\
     ids only.";

const RLM_LABELS_TMPL: &str =
    "\n\nThe corpus is already labeled with: {labels}. Use by_label(label) to get the\n\
     exact ids for a label instead of searching. For a \"how many\" question,\n\
     call count_by_label(label) and return that number - do not recount or recurse.";

const RLM_NUDGE: &str =
    "If your answer is ready, call `final` with it now. Otherwise keep using tools.";

/// FNV-1a hash (8 hex) of every fixed prompt string, so `run.py` / `report.py`
/// can confirm two runs used the same prompts.
pub fn prompt_fingerprint() -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut eat = |s: &str| {
        for b in s.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    };
    eat(STUFF_SYSTEM);
    eat(RLM_SYSTEM_TMPL);
    eat(RLM_LABELS_TMPL);
    eat(RLM_NUDGE);
    eat(crate::index::INDEX_SYSTEM_TMPL);
    eat(&serde_json::to_string(&tool_defs(true)).unwrap_or_default());
    format!("{h:016x}")
}

pub struct AskResult {
    pub answer: String,
    pub usage: Usage,
    /// The full message history of this call (system, user, assistant, tool),
    /// written to disk when `ask --transcript` is given.
    pub transcript: Vec<Message>,
}

/// `stuff` mode: the whole corpus plus the question in one call, no tools.
/// Also used as the depth-1 child of the `recurse` tool.
pub async fn run_stuff(provider: &Provider, corpus: &[Entry], question: &str) -> Result<AskResult> {
    let mut body = String::new();
    for e in corpus {
        body.push_str(&format!("[{}] {}\n", e.id, e.text));
    }
    // cache-prefix: system + corpus are identical for every question over one
    // corpus, so the provider caches them; nothing variable before the question.
    let mut messages = vec![
        Message::system(STUFF_SYSTEM),
        Message::user(format!("Corpus:\n{body}")),
        Message::user(format!("Question: {question}")),
    ];
    let mut usage = Usage::default();
    let msg = provider.chat(&messages, None, &mut usage).await?;
    let answer = msg.content.clone().unwrap_or_default();
    messages.push(msg);
    Ok(AskResult { answer, usage, transcript: messages })
}

/// `rlm` mode (and `rlm-index` when `index` is `Some`): an agent loop with tools.
pub async fn run_rlm(
    provider: &Provider,
    corpus: &[Entry],
    question: &str,
    index: Option<&Index>,
    labels: Option<&[String]>,
) -> Result<AskResult> {
    let total_chars: usize = corpus.iter().map(|e| e.text.chars().count()).sum();
    let last_id = corpus.len().saturating_sub(1);
    let mut sys = RLM_SYSTEM_TMPL
        .replace("{n}", &corpus.len().to_string())
        .replace("{last_id}", &last_id.to_string())
        .replace("{chars}", &total_chars.to_string());
    if let Some(labels) = labels {
        sys.push_str(&RLM_LABELS_TMPL.replace("{labels}", &labels.join(", ")));
    }

    let defs = tool_defs(index.is_some());
    // cache-prefix: system prompt is the only stable prefix here (tools ride in
    // the request body, the question varies); small cache benefit, expected.
    let mut messages = vec![Message::system(sys), Message::user(question.to_string())];
    let mut usage = Usage::default();
    let mut last_text = String::new();

    while usage.calls < MAX_CALLS {
        let msg = provider.chat(&messages, Some(&defs), &mut usage).await?;

        if let Some(c) = msg.content.as_deref() {
            if !c.trim().is_empty() {
                last_text = c.to_string();
            }
        }

        let tool_calls = msg.tool_calls.clone().unwrap_or_default();
        if tool_calls.is_empty() {
            messages.push(msg);
            messages.push(Message::user(RLM_NUDGE));
            continue;
        }

        messages.push(msg);
        let mut final_answer: Option<String> = None;
        for call in &tool_calls {
            match handle_tool(provider, corpus, index, call, &mut usage).await {
                ToolOutcome::Final(answer) => {
                    final_answer.get_or_insert(answer);
                    messages.push(Message::tool_result(&call.id, "ok"));
                }
                ToolOutcome::Text(text) => {
                    messages.push(Message::tool_result(&call.id, text));
                }
            }
        }
        if let Some(answer) = final_answer {
            return Ok(AskResult { answer, usage, transcript: messages });
        }
    }

    Ok(AskResult { answer: last_text, usage, transcript: messages })
}

enum ToolOutcome {
    Text(String),
    Final(String),
}

#[derive(Deserialize)]
struct PeekArgs {
    id: String,
    offset: usize,
    length: usize,
}
#[derive(Deserialize)]
struct GrepArgs {
    pattern: String,
}
#[derive(Deserialize)]
struct RecurseArgs {
    question: String,
    ids: Vec<String>,
}
#[derive(Deserialize)]
struct ByLabelArgs {
    label: String,
}
#[derive(Deserialize)]
struct CountByLabelArgs {
    label: String,
}
#[derive(Deserialize)]
struct FinalArgs {
    answer: String,
}

async fn handle_tool(
    provider: &Provider,
    corpus: &[Entry],
    index: Option<&Index>,
    call: &ToolCall,
    usage: &mut Usage,
) -> ToolOutcome {
    let args = call.function.arguments.as_str();
    match call.function.name.as_str() {
        "final" => match serde_json::from_str::<FinalArgs>(args) {
            Ok(a) => ToolOutcome::Final(a.answer),
            Err(e) => ToolOutcome::Text(format!("bad arguments: {e}")),
        },
        "peek" => match serde_json::from_str::<PeekArgs>(args) {
            Ok(a) => ToolOutcome::Text(peek(corpus, &a.id, a.offset, a.length)),
            Err(e) => ToolOutcome::Text(format!("bad arguments: {e}")),
        },
        "grep" => match serde_json::from_str::<GrepArgs>(args) {
            Ok(a) => ToolOutcome::Text(grep(corpus, &a.pattern)),
            Err(e) => ToolOutcome::Text(format!("bad arguments: {e}")),
        },
        "recurse" => match serde_json::from_str::<RecurseArgs>(args) {
            Ok(a) => {
                let sub: Vec<Entry> =
                    corpus.iter().filter(|e| a.ids.contains(&e.id)).cloned().collect();
                match run_stuff(provider, &sub, &a.question).await {
                    Ok(child) => {
                        usage.add(child.usage);
                        ToolOutcome::Text(child.answer)
                    }
                    Err(e) => ToolOutcome::Text(format!("recurse failed: {e}")),
                }
            }
            Err(e) => ToolOutcome::Text(format!("bad arguments: {e}")),
        },
        "by_label" => match (index, serde_json::from_str::<ByLabelArgs>(args)) {
            (Some(idx), Ok(a)) => {
                let ids: Vec<&String> =
                    idx.iter().filter(|(_, v)| **v == a.label).map(|(k, _)| k).collect();
                ToolOutcome::Text(serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into()))
            }
            (None, _) => ToolOutcome::Text("by_label is not available in this mode".into()),
            (_, Err(e)) => ToolOutcome::Text(format!("bad arguments: {e}")),
        },
        "count_by_label" => match (index, serde_json::from_str::<CountByLabelArgs>(args)) {
            (Some(idx), Ok(a)) => {
                ToolOutcome::Text(idx.values().filter(|v| **v == a.label).count().to_string())
            }
            (None, _) => ToolOutcome::Text("count_by_label is not available in this mode".into()),
            (_, Err(e)) => ToolOutcome::Text(format!("bad arguments: {e}")),
        },
        other => ToolOutcome::Text(format!("unknown tool: {other}")),
    }
}

fn peek(corpus: &[Entry], id: &str, offset: usize, length: usize) -> String {
    match corpus.iter().find(|e| e.id == id) {
        None => format!("no entry {id}"),
        Some(e) => {
            let start = floor_char_boundary(&e.text, offset);
            let end = floor_char_boundary(&e.text, offset.saturating_add(length));
            e.text[start..end].to_string()
        }
    }
}

fn floor_char_boundary(s: &str, mut i: usize) -> usize {
    if i >= s.len() {
        return s.len();
    }
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn grep(corpus: &[Entry], pattern: &str) -> String {
    let re = match regex::Regex::new(pattern) {
        Ok(re) => re,
        Err(e) => return format!("bad regex: {e}"),
    };
    let mut hits: Vec<Value> = Vec::new();
    for e in corpus {
        for line in e.text.lines() {
            if re.is_match(line) {
                hits.push(json!({ "id": e.id, "line": line }));
                if hits.len() >= 200 {
                    return serde_json::to_string(&hits).unwrap_or_else(|_| "[]".into());
                }
            }
        }
    }
    serde_json::to_string(&hits).unwrap_or_else(|_| "[]".into())
}

fn tool_defs(with_by_label: bool) -> Vec<Value> {
    let obj = |props: Value, required: Value| {
        json!({ "type": "object", "properties": props, "required": required })
    };
    let mut defs = vec![
        json!({
            "type": "function",
            "function": {
                "name": "peek",
                "description": "Return a substring of one entry's text.",
                "parameters": obj(
                    json!({
                        "id": {"type": "string"},
                        "offset": {"type": "integer"},
                        "length": {"type": "integer"}
                    }),
                    json!(["id", "offset", "length"]),
                )
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "grep",
                "description": "Return up to 200 {id, line} pairs for lines matching a regex across all entries.",
                "parameters": obj(json!({ "pattern": {"type": "string"} }), json!(["pattern"]))
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "recurse",
                "description": "Ask a sub-question over only the given entry ids; returns the answer.",
                "parameters": obj(
                    json!({
                        "question": {"type": "string"},
                        "ids": {"type": "array", "items": {"type": "string"}}
                    }),
                    json!(["question", "ids"]),
                )
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "final",
                "description": "Submit your answer. This is the only way to answer the question; call it as soon as you know the answer.",
                "parameters": obj(json!({ "answer": {"type": "string"} }), json!(["answer"]))
            }
        }),
    ];
    if with_by_label {
        defs.push(json!({
            "type": "function",
            "function": {
                "name": "by_label",
                "description": "Return the list of entry ids that carry the given taxonomy label.",
                "parameters": obj(json!({ "label": {"type": "string"} }), json!(["label"]))
            }
        }));
        defs.push(json!({
            "type": "function",
            "function": {
                "name": "count_by_label",
                "description": "Return the integer count of entries that carry the given taxonomy label.",
                "parameters": obj(json!({ "label": {"type": "string"} }), json!(["label"]))
            }
        }));
    }
    defs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(id: &str, text: &str) -> Entry {
        Entry { id: id.to_string(), text: text.to_string() }
    }

    #[test]
    fn peek_clamps_bounds() {
        let corpus = vec![e("0", "hello world")];
        assert_eq!(peek(&corpus, "0", 0, 5), "hello");
        assert_eq!(peek(&corpus, "0", 6, 100), "world");
        assert_eq!(peek(&corpus, "0", 100, 10), "");
        assert_eq!(peek(&corpus, "9", 0, 5), "no entry 9");
    }

    #[test]
    fn grep_matches_lines() {
        let corpus = vec![e("0", "alpha\nbeta\ngamma")];
        let out = grep(&corpus, "^beta$");
        assert!(out.contains("beta"));
        assert!(!out.contains("alpha"));
    }

    #[test]
    fn grep_caps_at_200() {
        let corpus = vec![e("0", &"match\n".repeat(250))];
        let out = grep(&corpus, "match");
        let parsed: Vec<Value> = serde_json::from_str(&out).unwrap();
        assert_eq!(parsed.len(), 200);
    }
}
