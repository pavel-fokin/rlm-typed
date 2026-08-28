mod agent;
mod index;
mod provider;

use std::collections::{BTreeSet, HashMap};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use serde::Deserialize;
use serde_json::json;

use provider::Provider;

#[derive(Debug, Clone, Deserialize)]
pub struct Entry {
    pub id: String,
    pub text: String,
}

pub type Corpus = Vec<Entry>;
pub type Index = HashMap<String, String>;

#[derive(Parser)]
#[command(name = "rlm")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Classify every corpus entry into one taxonomy label.
    Index {
        #[arg(long)]
        corpus: String,
        #[arg(long)]
        taxonomy: String,
        #[arg(long)]
        out: String,
    },
    /// Answer a question over the corpus in one of three modes.
    Ask {
        #[arg(long)]
        corpus: String,
        #[arg(long)]
        mode: Mode,
        #[arg(long)]
        index: Option<String>,
        #[arg(long)]
        question: String,
        /// If set, write the full message/tool-call history as JSON here.
        #[arg(long)]
        transcript: Option<String>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Mode {
    Stuff,
    Rlm,
    #[value(name = "rlm-index")]
    RlmIndex,
}

fn read_corpus(path: &str) -> Result<Corpus> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?;
    serde_json::from_str(&text).with_context(|| format!("parsing {path}"))
}

fn read_index(path: &str) -> Result<Index> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?;
    serde_json::from_str(&text).with_context(|| format!("parsing {path}"))
}

fn distinct_labels(index: &Index) -> Vec<String> {
    index
        .values()
        .filter(|l| l.as_str() != "unknown")
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();

    match Cli::parse().command {
        Command::Index { corpus, taxonomy, out } => {
            let provider = Provider::for_index()?;
            let labels: Vec<String> = taxonomy
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let corpus = read_corpus(&corpus)?;
            let (index, usage) = index::build_index(&provider, &corpus, &labels).await?;
            std::fs::write(&out, serde_json::to_string_pretty(&index)?)
                .with_context(|| format!("writing {out}"))?;
            println!(
                "{}",
                json!({
                    "model": provider.model(),
                    "prompt_tokens": usage.prompt_tokens,
                    "cached_tokens": usage.cached_tokens,
                    "completion_tokens": usage.completion_tokens,
                    "calls": usage.calls,
                    "reasoning": provider.reasoning(),
                    "prompt_version": agent::PROMPT_VERSION,
                    "prompt_fp": agent::prompt_fingerprint(),
                })
            );
        }
        Command::Ask { corpus, mode, index: index_path, question, transcript } => {
            let mut provider = Provider::for_ask()?;
            let tool_mode = matches!(mode, Mode::Rlm | Mode::RlmIndex);
            if !tool_mode {
                provider.use_chat_endpoint();
            }
            let corpus = read_corpus(&corpus)?;
            let result = match mode {
                Mode::Stuff => agent::run_stuff(&provider, &corpus, &question).await?,
                Mode::Rlm => agent::run_rlm(&provider, &corpus, &question, None, None).await?,
                Mode::RlmIndex => {
                    let path = index_path.context("--index is required for rlm-index mode")?;
                    let idx = read_index(&path)?;
                    let labels = distinct_labels(&idx);
                    agent::run_rlm(&provider, &corpus, &question, Some(&idx), Some(&labels)).await?
                }
            };
            if let Some(path) = transcript {
                if let Some(parent) = std::path::Path::new(&path).parent() {
                    std::fs::create_dir_all(parent).ok();
                }
                std::fs::write(&path, serde_json::to_string_pretty(&result.transcript)?)
                    .with_context(|| format!("writing {path}"))?;
            }
            println!(
                "{}",
                json!({
                    "answer": result.answer,
                    "model": provider.model(),
                    "reasoning": provider.effective_reasoning(tool_mode),
                    "prompt_tokens": result.usage.prompt_tokens,
                    "cached_tokens": result.usage.cached_tokens,
                    "completion_tokens": result.usage.completion_tokens,
                    "calls": result.usage.calls,
                    "prompt_version": agent::PROMPT_VERSION,
                    "prompt_fp": agent::prompt_fingerprint(),
                })
            );
        }
    }
    Ok(())
}
