//! The snippets of `agentSessions.search`: each hit's range read through the
//! agent plugin's `read` function, and the part of its messages round the
//! first searched word, with the words marked by the rules the index matches
//! by ([`lithe_agent_sessions::snippet`]).
//!
//! Reading costs a plugin call, so the reads are bounded: a hit longer than
//! [`MAX_SNIPPET_SOURCE_BYTES`] or past [`MAX_SNIPPET_TOTAL_BYTES`] of one
//! search gets no snippet, and neither does a hit the plugin cannot read.
//! None of them fails the search.

use super::{
    call_read, decode_messages, rooted_sources, source_index, text_lines, Records,
    RECORD_BATCH_BYTES,
};
use crate::catalog::CatalogAgent;
use crate::Runtime;
use lithe_agent_sessions::{snippet, SearchHit, Snippet};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// Most bytes of one hit read for its snippet.
pub(crate) const MAX_SNIPPET_SOURCE_BYTES: u64 = 256 * 1024;
/// Most bytes one search reads for its snippets, in the order of its hits.
pub(crate) const MAX_SNIPPET_TOTAL_BYTES: u64 = 4 * 1024 * 1024;

impl Records {
    /// The snippet of each of `hits`, in order, `None` where there is none.
    pub(super) fn snippets(
        &self,
        runtime: &Runtime,
        hits: &[SearchHit],
        query: &str,
    ) -> Vec<Option<Snippet>> {
        let mut snippets = vec![None; hits.len()];
        let Some(config) = self.config() else {
            return snippets;
        };
        let mut bytes: Vec<Option<Vec<u8>>> = vec![None; hits.len()];
        {
            let reader = self.lock_reader();
            let Some(store) = reader.as_ref() else {
                return snippets;
            };
            let mut total = 0;
            for (index, hit) in hits.iter().enumerate() {
                let size = hit.range.end.saturating_sub(hit.range.start);
                if size == 0
                    || size > MAX_SNIPPET_SOURCE_BYTES
                    || total + size > MAX_SNIPPET_TOTAL_BYTES
                {
                    continue;
                }
                total += size;
                bytes[index] = store
                    .read_range(&hit.agent, &hit.path, hit.range)
                    .ok()
                    .flatten();
            }
        }
        // One read call per agent and source, each with at most a batch of
        // bytes unless one hit alone is larger.
        let mut agents: BTreeMap<&str, Option<(CatalogAgent, Vec<_>)>> = BTreeMap::new();
        let mut batches: BTreeMap<(&str, usize), Vec<Vec<usize>>> = BTreeMap::new();
        let mut batch_bytes: BTreeMap<(&str, usize), usize> = BTreeMap::new();
        for (index, hit) in hits.iter().enumerate() {
            let Some(read) = &bytes[index] else { continue };
            let route = agents.entry(hit.agent.as_str()).or_insert_with(|| {
                let agent = runtime.catalog.find_key(&hit.agent)?;
                let sources = rooted_sources(&agent, &config);
                Some((agent, sources))
            });
            let Some((_, sources)) = route else { continue };
            let Some(source) = source_index(sources, Path::new(&hit.path)) else {
                continue;
            };
            let key = (hit.agent.as_str(), source);
            let groups = batches.entry(key).or_default();
            let used = batch_bytes.entry(key).or_default();
            if groups.is_empty() || *used + read.len() > RECORD_BATCH_BYTES {
                groups.push(Vec::new());
                *used = 0;
            }
            *used += read.len();
            groups.last_mut().expect("a batch").push(index);
        }
        for ((agent_key, source), groups) in batches {
            let Some(Some((agent, sources))) = agents.get(agent_key) else {
                continue;
            };
            for group in groups {
                let items: Vec<Value> = group
                    .iter()
                    .map(|index| {
                        let lines = text_lines(bytes[*index].as_deref().unwrap_or_default());
                        json!({ "path": hits[*index].path, "lines": lines })
                    })
                    .collect();
                let Ok(answers) = call_read(
                    &*runtime.link,
                    agent,
                    &sources[source].source,
                    "messages",
                    items,
                    false,
                ) else {
                    continue;
                };
                for (index, answer) in group.into_iter().zip(answers) {
                    let Ok(messages) = decode_messages(answer, false) else {
                        continue;
                    };
                    snippets[index] =
                        snippet(messages.iter().map(|message| message.text.as_str()), query);
                }
            }
        }
        snippets
    }
}
