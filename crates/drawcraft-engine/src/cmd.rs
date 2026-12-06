//! Unified command registry. Every command has a stable id, label, parameter doc, and undoable flag.

pub mod arrange;
pub mod create;
pub mod edit;
pub mod file;
pub mod library;
pub mod props;
pub mod tool;
pub mod view;

use std::collections::HashMap;
use std::sync::OnceLock;

use serde_json::Value;

use crate::session::Session;

pub type RunFn = fn(&mut Session, &Value) -> Result<Value, String>;

pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub params: &'static str,
    pub history: bool,
    pub run: RunFn,
}

#[macro_export]
macro_rules! spec {
    ($id:expr, $label:expr, $params:expr, $hist:expr, $run:expr) => {
        $crate::cmd::CommandSpec {
            id: $id,
            label: $label,
            params: $params,
            history: $hist,
            run: $run,
        }
    };
}

struct Registry {
    list: Vec<CommandSpec>,
    index: HashMap<&'static str, usize>,
    names: Vec<Option<Vec<&'static str>>>,
}

fn registry() -> &'static Registry {
    static R: OnceLock<Registry> = OnceLock::new();
    R.get_or_init(|| {
        let mut list = Vec::new();
        list.extend(create::specs());
        list.extend(props::specs());
        list.extend(edit::specs());
        list.extend(arrange::specs());
        list.extend(view::specs());
        list.extend(file::specs());
        list.extend(library::specs());
        list.extend(tool::specs());

        let mut index = HashMap::new();
        for (i, s) in list.iter().enumerate() {
            if index.insert(s.id, i).is_some() {
                log::warn!("duplicate command id {}", s.id);
            }
        }
        let names = list.iter().map(|s| doc_param_names(s.params)).collect();
        Registry { list, index, names }
    })
}

pub fn all_commands() -> &'static [CommandSpec] {
    &registry().list
}

pub fn find_command(id: &str) -> Option<&'static CommandSpec> {
    let r = registry();
    r.index.get(id).and_then(|i| r.list.get(*i))
}

pub fn param_names(id: &str) -> Option<&'static [&'static str]> {
    let r = registry();
    r.index
        .get(id)
        .and_then(|i| r.names.get(*i))
        .and_then(|n| n.as_deref())
}

pub fn refuse_unknown_params(id: &str, params: &Value) -> Result<(), String> {
    let (Some(names), Some(given)) = (param_names(id), params.as_object()) else {
        return Ok(());
    };
    let taken = |k: &str| matches!(k, "ids" | "id") || names.contains(&k);
    let unknown: Vec<String> = given
        .keys()
        .filter(|k| !taken(k))
        .map(|k| format!("`{k}`"))
        .collect();
    if unknown.is_empty() {
        return Ok(());
    }
    let s = if unknown.len() == 1 { "" } else { "s" };
    let takes = if names.is_empty() {
        "none".to_string()
    } else {
        names.join(", ")
    };
    Err(format!(
        "{id}: unknown parameter{s} {} (it takes {takes})",
        unknown.join(", ")
    ))
}

fn doc_items(doc: &'static str) -> Option<Vec<&'static str>> {
    let mut body = doc.trim_start().strip_prefix('{')?;
    let (mut items, mut depth, mut start) = (Vec::new(), 0usize, 0);
    loop {
        let mut rest = None;
        for (i, c) in body.char_indices() {
            match c {
                '{' | '[' | '(' => depth += 1,
                '}' | ']' | ')' if depth > 0 => depth -= 1,
                '}' | ',' if depth == 0 => {
                    items.push(body.get(start..i).unwrap_or_default());
                    start = i + c.len_utf8();
                    if c == '}' {
                        rest = body.get(start..);
                        break;
                    }
                }
                _ => {}
            }
        }
        let rest = rest?;
        match rest
            .trim_start()
            .strip_prefix('|')
            .and_then(|r| r.trim_start().strip_prefix('{'))
        {
            Some(next) => (body, start) = (next, 0),
            None => return Some(items),
        }
    }
}

fn item_names(item: &'static str) -> Vec<&'static str> {
    let mut outside = Vec::new();
    let (mut depth, mut start) = (0usize, None);
    for (i, c) in item.char_indices() {
        let value_follows = depth == 0 && matches!(c, ':' | '=' | '→');
        let in_word = depth == 0
            && !value_follows
            && !c.is_whitespace()
            && !matches!(c, '(' | '[' | '{' | ')' | ']' | '}');
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        match (in_word, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                outside.push(item.get(s..i).unwrap_or_default());
                start = None;
            }
            _ => {}
        }
        if value_follows {
            break;
        }
    }
    if let Some(s) = start {
        outside.push(item.get(s..).unwrap_or_default());
    }
    let is_name = |n: &&str| {
        n.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    let mut words = outside.into_iter();
    let (mut names, mut word) = (Vec::new(), words.next());
    while let Some(w) = word {
        names.extend(
            w.split(['/', '|'])
                .map(|n| n.trim_end_matches('?'))
                .filter(is_name),
        );
        word = match words.next() {
            Some("|" | "/" | "+") => words.next(),
            _ => None,
        };
    }
    names
}

fn doc_param_names(doc: &'static str) -> Option<Vec<&'static str>> {
    let mut names = Vec::new();
    for n in doc_items(doc)?.into_iter().flat_map(item_names) {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    Some(names)
}

pub fn ok() -> Result<Value, String> {
    Ok(serde_json::json!({"ok": true}))
}
