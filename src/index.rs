use anyhow::Result;
use futures::stream::{self, StreamExt};

use crate::provider::{Message, Provider, Usage};
use crate::{Entry, Index};

const CONCURRENCY: usize = 16;
const BATCH: usize = 20;

pub const INDEX_SYSTEM_TMPL: &str =
    "Classify each numbered item into exactly one of these labels: {labels}. \
     Reply with one line per item in the form `<number>. <label>` and nothing else.";

/// Classify the corpus in batches of `BATCH` entries per call (minimal reasoning),
/// up to `CONCURRENCY` calls in flight, returning `id -> label`.
pub async fn build_index(
    provider: &Provider,
    corpus: &[Entry],
    labels: &[String],
) -> Result<(Index, Usage)> {
    let joined = labels.join(", ");

    let results: Vec<Result<(Vec<(String, String)>, Usage)>> = stream::iter(corpus.chunks(BATCH))
        .map(|batch| {
            let joined = joined.clone();
            async move {
                let mut listing = String::new();
                for (i, e) in batch.iter().enumerate() {
                    listing.push_str(&format!("{}. {}\n", i + 1, e.text));
                }
                // cache-prefix: the system message is identical across batches;
                // only the numbered listing varies, and it comes last.
                let messages = vec![
                    Message::system(INDEX_SYSTEM_TMPL.replace("{labels}", &joined)),
                    Message::user(listing),
                ];
                let mut usage = Usage::default();
                let msg = provider.chat(&messages, None, &mut usage).await?;
                let parsed = parse_batch_reply(&msg.content.unwrap_or_default(), batch.len(), labels);
                let out = batch
                    .iter()
                    .zip(parsed)
                    .map(|(e, l)| (e.id.clone(), l))
                    .collect();
                Ok((out, usage))
            }
        })
        .buffer_unordered(CONCURRENCY)
        .collect()
        .await;

    let mut index = Index::new();
    let mut total = Usage::default();
    for r in results {
        let (pairs, usage) = r?;
        total.add(usage);
        index.extend(pairs);
    }
    Ok((index, total))
}

/// Parse `<n>. <label>` lines into a `len`-long vector, `"unknown"` where missing.
fn parse_batch_reply(reply: &str, len: usize, labels: &[String]) -> Vec<String> {
    let mut out = vec!["unknown".to_string(); len];
    for line in reply.lines() {
        let line = line.trim();
        let digits: String = line.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<usize>() {
            if (1..=len).contains(&n) {
                out[n - 1] = normalize_label(&line[digits.len()..], labels);
            }
        }
    }
    out
}

/// Normalise a model reply to an exact label, or `"unknown"`.
pub fn normalize_label(reply: &str, labels: &[String]) -> String {
    let cleaned = reply.trim_matches(|c: char| {
        c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '.' | ',' | ':')
    });
    for l in labels {
        if cleaned.eq_ignore_ascii_case(l) {
            return l.clone();
        }
    }
    let lower = reply.to_lowercase();
    for l in labels {
        if lower.contains(&l.to_lowercase()) {
            return l.clone();
        }
    }
    "unknown".to_string()
}

#[cfg(test)]
mod tests {
    use super::{normalize_label, parse_batch_reply};

    fn labels() -> Vec<String> {
        vec!["cooking".into(), "astronomy".into(), "personal-finance".into()]
    }

    #[test]
    fn exact_and_case_insensitive() {
        assert_eq!(normalize_label("astronomy", &labels()), "astronomy");
        assert_eq!(normalize_label("  Astronomy\n", &labels()), "astronomy");
        assert_eq!(normalize_label("\"cooking\".", &labels()), "cooking");
    }

    #[test]
    fn substring_fallback() {
        assert_eq!(
            normalize_label("This text is about astronomy, clearly.", &labels()),
            "astronomy"
        );
    }

    #[test]
    fn unknown_when_no_match() {
        assert_eq!(normalize_label("politics", &labels()), "unknown");
    }

    #[test]
    fn batch_reply_parses_numbered_lines() {
        let reply = "1. cooking\n2. **astronomy**\n3. personal-finance";
        assert_eq!(
            parse_batch_reply(reply, 3, &labels()),
            vec!["cooking", "astronomy", "personal-finance"]
        );
    }

    #[test]
    fn batch_reply_missing_and_out_of_range() {
        let reply = "1: cooking\n5. astronomy"; // line 2 missing, line 5 out of range
        assert_eq!(
            parse_batch_reply(reply, 2, &labels()),
            vec!["cooking", "unknown"]
        );
    }
}
