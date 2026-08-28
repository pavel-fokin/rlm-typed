use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Running totals recorded across every model call in one `ask` or `index`.
#[derive(Debug, Default, Clone, Copy)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub completion_tokens: u64,
    pub calls: u64,
}

impl Usage {
    pub fn add(&mut self, other: Usage) {
        self.prompt_tokens += other.prompt_tokens;
        self.cached_tokens += other.cached_tokens;
        self.completion_tokens += other.completion_tokens;
        self.calls += other.calls;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    /// Opaque items (e.g. `reasoning`) from a `/responses` reply, echoed back
    /// verbatim on the next request. Empty on the chat/completions path.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub carry: Vec<Value>,
}

impl Message {
    pub fn system(content: impl Into<String>) -> Self {
        Self::plain("system", content)
    }
    pub fn user(content: impl Into<String>) -> Self {
        Self::plain("user", content)
    }
    fn plain(role: &str, content: impl Into<String>) -> Self {
        Self { role: role.into(), content: Some(content.into()), tool_calls: None, tool_call_id: None, carry: vec![] }
    }
    pub fn tool_result(tool_call_id: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: "tool".into(),
            content: Some(content.into()),
            tool_calls: None,
            tool_call_id: Some(tool_call_id.into()),
            carry: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type", default = "function_type")]
    pub call_type: String,
    pub function: FunctionCall,
}

fn function_type() -> String {
    "function".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionCall {
    pub name: String,
    /// A JSON-encoded string of the arguments.
    pub arguments: String,
}

// --- chat/completions wire types ---
#[derive(Debug, Deserialize)]
struct ChatResponse {
    choices: Vec<Choice>,
    usage: Option<ChatUsage>,
}
#[derive(Debug, Deserialize)]
struct Choice {
    message: Message,
}
#[derive(Debug, Deserialize)]
struct ChatUsage {
    #[serde(default)]
    prompt_tokens: u64,
    #[serde(default)]
    completion_tokens: u64,
    #[serde(default)]
    prompt_tokens_details: Option<CachedDetails>,
}

// --- /responses wire types ---
#[derive(Debug, Deserialize)]
struct ResponsesReply {
    #[serde(default)]
    output: Vec<Value>,
    usage: Option<ResponsesUsage>,
}
#[derive(Debug, Deserialize)]
struct ResponsesUsage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    input_tokens_details: Option<CachedDetails>,
}
#[derive(Debug, Deserialize)]
struct CachedDetails {
    #[serde(default)]
    cached_tokens: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum Endpoint {
    Chat,
    Responses,
}

/// One OpenAI-compatible provider. `ask` may use `/chat/completions` or
/// `/responses` (via `LLM_ASK_ENDPOINT`); `index` always uses `/chat/completions`.
pub struct Provider {
    base_url: String,
    api_key: String,
    model: String,
    reasoning: Option<String>,
    endpoint: Endpoint,
    http: reqwest::Client,
}

impl Provider {
    /// `LLM_MODEL`, reasoning from `LLM_REASONING`, endpoint from `LLM_ASK_ENDPOINT`.
    pub fn for_ask() -> Result<Self> {
        let model = std::env::var("LLM_MODEL").context("LLM_MODEL not set")?;
        let endpoint = match std::env::var("LLM_ASK_ENDPOINT").as_deref() {
            Ok("responses") => Endpoint::Responses,
            _ => Endpoint::Chat,
        };
        Self::build(model, std::env::var("LLM_REASONING").ok(), endpoint)
    }

    /// `LLM_INDEX_MODEL` (falls back to `LLM_MODEL`), reasoning from
    /// `LLM_INDEX_REASONING` (default "minimal"), always chat/completions.
    pub fn for_index() -> Result<Self> {
        let model = std::env::var("LLM_INDEX_MODEL")
            .or_else(|_| std::env::var("LLM_MODEL"))
            .context("neither LLM_INDEX_MODEL nor LLM_MODEL set")?;
        let reasoning = std::env::var("LLM_INDEX_REASONING")
            .ok()
            .or_else(|| Some("minimal".to_string()));
        Self::build(model, reasoning, Endpoint::Chat)
    }

    fn build(model: String, reasoning: Option<String>, endpoint: Endpoint) -> Result<Self> {
        let base_url = std::env::var("LLM_BASE_URL")
            .context("LLM_BASE_URL not set")?
            .trim_end_matches('/')
            .to_string();
        let api_key = std::env::var("LLM_API_KEY").context("LLM_API_KEY not set")?;
        let reasoning = reasoning.filter(|s| !s.is_empty());
        Ok(Self { base_url, api_key, model, reasoning, endpoint, http: reqwest::Client::new() })
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    /// Force chat/completions (used for `stuff`, which has no tools and so never
    /// needs `/responses`, and which caches its big corpus prefix there).
    pub fn use_chat_endpoint(&mut self) {
        self.endpoint = Endpoint::Chat;
    }

    /// The reasoning setting actually in effect (for logging).
    pub fn reasoning(&self) -> Option<&str> {
        self.reasoning.as_deref()
    }

    /// What the request will carry for reasoning (for logging).
    pub fn effective_reasoning(&self, _has_tools: bool) -> Option<&str> {
        match self.endpoint {
            Endpoint::Responses => self.reasoning.as_deref().or(Some("default")),
            Endpoint::Chat => self.reasoning.as_deref(),
        }
    }

    /// One model call. Folds token counts and `calls += 1` into `usage`.
    pub async fn chat(
        &self,
        messages: &[Message],
        tools: Option<&[Value]>,
        usage: &mut Usage,
    ) -> Result<Message> {
        match self.endpoint {
            Endpoint::Chat => self.chat_completions(messages, tools, usage).await,
            Endpoint::Responses => self.responses(messages, tools, usage).await,
        }
    }

    async fn post_retry(&self, path: &str, body: &Value) -> Result<String> {
        for attempt in 0u32..6 {
            let resp = self
                .http
                .post(format!("{}/{path}", self.base_url))
                .bearer_auth(&self.api_key)
                .json(body)
                .send()
                .await
                .context("request to provider failed")?;
            let status = resp.status();
            let text = resp.text().await.context("reading provider response body")?;
            if status.is_success() {
                return Ok(text);
            }
            if (status == reqwest::StatusCode::TOO_MANY_REQUESTS || status.is_server_error())
                && attempt < 5
            {
                tokio::time::sleep(std::time::Duration::from_secs(2u64.pow(attempt + 1))).await;
                continue;
            }
            bail!("provider returned {status}: {text}");
        }
        unreachable!("retry loop always returns or bails")
    }

    async fn chat_completions(
        &self,
        messages: &[Message],
        tools: Option<&[Value]>,
        usage: &mut Usage,
    ) -> Result<Message> {
        let mut body = serde_json::Map::new();
        body.insert("model".into(), Value::String(self.model.clone()));
        body.insert("messages".into(), serde_json::to_value(messages)?);
        if let Some(t) = tools {
            body.insert("tools".into(), Value::Array(t.to_vec()));
            body.insert("tool_choice".into(), Value::String("auto".into()));
        }
        // Only send `reasoning_effort` when explicitly configured. (GPT-5.6 models
        // reject function tools on /chat/completions regardless -- use /responses.
        // gpt-5-mini rejects "none" and just wants the field omitted for default.)
        if let Some(e) = &self.reasoning {
            body.insert("reasoning_effort".into(), Value::String(e.clone()));
        }

        let text = self.post_retry("chat/completions", &Value::Object(body)).await?;
        let parsed: ChatResponse = serde_json::from_str(&text)
            .with_context(|| format!("parsing chat response: {text}"))?;
        if let Some(u) = parsed.usage {
            usage.prompt_tokens += u.prompt_tokens;
            usage.completion_tokens += u.completion_tokens;
            usage.cached_tokens += u.prompt_tokens_details.map_or(0, |d| d.cached_tokens);
        }
        usage.calls += 1;
        Ok(parsed
            .choices
            .into_iter()
            .next()
            .context("provider response had no choices")?
            .message)
    }

    async fn responses(
        &self,
        messages: &[Message],
        tools: Option<&[Value]>,
        usage: &mut Usage,
    ) -> Result<Message> {
        let mut input: Vec<Value> = Vec::new();
        for m in messages {
            for item in &m.carry {
                input.push(item.clone());
            }
            match m.role.as_str() {
                "tool" => input.push(json!({
                    "type": "function_call_output",
                    "call_id": m.tool_call_id.clone().unwrap_or_default(),
                    "output": m.content.clone().unwrap_or_default(),
                })),
                "assistant" => {
                    if let Some(c) = &m.content {
                        if !c.is_empty() {
                            input.push(json!({"role": "assistant", "content": c}));
                        }
                    }
                    for tc in m.tool_calls.iter().flatten() {
                        input.push(json!({
                            "type": "function_call",
                            "call_id": tc.id,
                            "name": tc.function.name,
                            "arguments": tc.function.arguments,
                        }));
                    }
                }
                role => input.push(json!({
                    "role": role,
                    "content": m.content.clone().unwrap_or_default(),
                })),
            }
        }

        let mut body = serde_json::Map::new();
        body.insert("model".into(), Value::String(self.model.clone()));
        body.insert("input".into(), Value::Array(input));
        body.insert("store".into(), Value::Bool(false));
        if let Some(t) = tools {
            let flat: Vec<Value> = t
                .iter()
                .map(|d| {
                    json!({
                        "type": "function",
                        "name": d["function"]["name"],
                        "description": d["function"]["description"],
                        "parameters": d["function"]["parameters"],
                    })
                })
                .collect();
            body.insert("tools".into(), Value::Array(flat));
            body.insert("tool_choice".into(), Value::String("auto".into()));
        }
        if let Some(e) = &self.reasoning {
            body.insert("reasoning".into(), json!({ "effort": e }));
        }

        let text = self.post_retry("responses", &Value::Object(body)).await?;
        let parsed: ResponsesReply = serde_json::from_str(&text)
            .with_context(|| format!("parsing responses reply: {text}"))?;
        if let Some(u) = parsed.usage {
            usage.prompt_tokens += u.input_tokens;
            usage.completion_tokens += u.output_tokens;
            usage.cached_tokens += u.input_tokens_details.map_or(0, |d| d.cached_tokens);
        }
        usage.calls += 1;

        let mut content = String::new();
        let mut tool_calls: Vec<ToolCall> = Vec::new();
        let mut carry: Vec<Value> = Vec::new();
        for item in &parsed.output {
            match item.get("type").and_then(Value::as_str) {
                Some("message") => {
                    for part in item.get("content").and_then(Value::as_array).into_iter().flatten() {
                        if part.get("type").and_then(Value::as_str) == Some("output_text") {
                            if let Some(t) = part.get("text").and_then(Value::as_str) {
                                content.push_str(t);
                            }
                        }
                    }
                }
                Some("function_call") => tool_calls.push(ToolCall {
                    id: item.get("call_id").and_then(Value::as_str).unwrap_or_default().to_string(),
                    call_type: "function".into(),
                    function: FunctionCall {
                        name: item.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
                        arguments: item.get("arguments").and_then(Value::as_str).unwrap_or("{}").to_string(),
                    },
                }),
                // reasoning (and anything else) is echoed back verbatim next turn
                _ => carry.push(item.clone()),
            }
        }

        Ok(Message {
            role: "assistant".into(),
            content: (!content.is_empty()).then_some(content),
            tool_calls: (!tool_calls.is_empty()).then_some(tool_calls),
            tool_call_id: None,
            carry,
        })
    }
}
