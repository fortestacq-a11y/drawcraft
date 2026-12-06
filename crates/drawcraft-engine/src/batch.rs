//! Step references in `command.batch` (`$ref`, `$step`, `field`).

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

const MAX_DEPTH: usize = 64;
const MAX_EXPANDED: usize = 8 << 20;

fn weight(v: &Value, limit: usize) -> usize {
    let mut total = 0usize;
    let mut stack = vec![v];
    while let Some(v) = stack.pop() {
        total += 1;
        match v {
            Value::String(s) => total += s.len(),
            Value::Array(a) => {
                if total + a.len() > limit {
                    return total + a.len();
                }
                stack.extend(a);
            }
            Value::Object(o) => {
                total += o.keys().map(String::len).sum::<usize>();
                if total + o.len() > limit {
                    return total + o.len();
                }
                stack.extend(o.values());
            }
            _ => {}
        }
        if total > limit {
            return total;
        }
    }
    total
}

#[derive(Clone, Debug, PartialEq)]
pub struct BatchStep {
    pub command: String,
    pub params: Value,
    pub name: Option<String>,
}

impl BatchStep {
    pub fn new(command: impl Into<String>, params: Value) -> Self {
        Self {
            command: command.into(),
            params,
            name: None,
        }
    }
}

pub fn step_name(step: usize, json: &Value) -> Result<Option<String>, String> {
    match json.get("as") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(name)) if !name.is_empty() => Ok(Some(name.clone())),
        Some(_) => Err(format!(
            "command.batch: step {step}: `as` must be a non-empty string"
        )),
    }
}

pub fn refuse_unknown_step_keys(step: usize, json: &Value) -> Result<(), String> {
    let Some(o) = json.as_object() else {
        return Ok(());
    };
    let unknown: Vec<String> = o
        .keys()
        .filter(|k| !matches!(k.as_str(), "command" | "params" | "as"))
        .map(|k| format!("`{k}`"))
        .collect();
    if unknown.is_empty() {
        return Ok(());
    }
    let s = if unknown.len() == 1 { "" } else { "s" };
    Err(format!(
        "command.batch: step {step}: unknown key{s} {} (a step takes command, params and as)",
        unknown.join(", ")
    ))
}

#[derive(Clone, Debug, Default)]
pub struct BatchScope {
    names: HashMap<String, usize>,
    results: Vec<Value>,
    failed: HashSet<usize>,
}

impl BatchScope {
    pub fn new(steps: &[BatchStep]) -> Result<Self, String> {
        let mut names = HashMap::new();
        for (i, step) in steps.iter().enumerate() {
            let Some(name) = &step.name else {
                continue;
            };
            if let Some(first) = names.insert(name.clone(), i) {
                return Err(format!(
                    "command.batch: step {i}: `as` \"{name}\" is already step {first}'s name"
                ));
            }
        }
        Ok(Self {
            names,
            results: Vec::with_capacity(steps.len()),
            failed: HashSet::new(),
        })
    }

    pub fn results(&self) -> &[Value] {
        &self.results
    }

    pub fn into_results(self) -> Vec<Value> {
        self.results
    }

    pub fn next_step(&self) -> usize {
        self.results.len()
    }

    pub fn push(&mut self, result: Value) {
        self.results.push(result);
    }

    pub fn push_failed(&mut self) {
        self.failed.insert(self.next_step());
        self.results.push(Value::Null);
    }

    pub fn resolve(&self, params: &Value) -> Result<Value, String> {
        let mut left = MAX_EXPANDED;
        self.resolve_in(params, 0, &mut left)
    }

    fn resolve_in(&self, v: &Value, depth: usize, left: &mut usize) -> Result<Value, String> {
        let step = self.next_step();
        if depth > MAX_DEPTH {
            return Err(format!(
                "command.batch: step {step}: params nest deeper than {MAX_DEPTH} levels"
            ));
        }
        match v {
            Value::Object(o) if o.contains_key("$step") || o.contains_key("$ref") => {
                self.reference(o, left)
            }
            Value::Object(o) => {
                let mut out = Map::with_capacity(o.len());
                for (k, x) in o {
                    out.insert(k.clone(), self.resolve_in(x, depth + 1, left)?);
                }
                Ok(Value::Object(out))
            }
            Value::Array(a) => a
                .iter()
                .map(|x| self.resolve_in(x, depth + 1, left))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array),
            _ => Ok(v.clone()),
        }
    }

    fn reference(&self, o: &Map<String, Value>, left: &mut usize) -> Result<Value, String> {
        let step = self.next_step();
        let fail = |msg: String| format!("command.batch: step {step}: {msg}");
        let key = if o.contains_key("$step") {
            "$step"
        } else {
            "$ref"
        };
        if let Some(k) = o.keys().find(|k| *k != key && *k != "field") {
            return Err(fail(format!(
                "a `{key}` reference takes only `field`, not `{k}`"
            )));
        }
        let (n, who) = if key == "$step" {
            let n = o
                .get("$step")
                .and_then(Value::as_u64)
                .ok_or_else(|| fail("`$step` must be a step index (0, 1, …)".into()))?;
            let n = usize::try_from(n)
                .ok()
                .filter(|n| *n < step)
                .ok_or_else(|| {
                    let range = if step == 0 {
                        "there is none before step 0".to_string()
                    } else {
                        format!("0 to {}", step - 1)
                    };
                    fail(format!("`$step` {n} must be an earlier step ({range})"))
                })?;
            (n, format!("step {n}"))
        } else {
            let name = o
                .get("$ref")
                .and_then(Value::as_str)
                .ok_or_else(|| fail("`$ref` must be a step name (a string)".into()))?;
            let n = *self
                .names
                .get(name)
                .ok_or_else(|| fail(format!("`$ref` \"{name}\" names no step")))?;
            if n >= step {
                return Err(fail(format!(
                    "`$ref` \"{name}\" is step {n}, not an earlier step"
                )));
            }
            (n, format!("step {n} (\"{name}\")"))
        };
        if self.failed.contains(&n) {
            return Err(fail(format!("references {who}, which failed")));
        }
        let path = match o.get("field") {
            None => "id",
            Some(Value::String(f)) => f.as_str(),
            Some(_) => return Err(fail("`field` must be a string".into())),
        };
        let result = self
            .results
            .get(n)
            .ok_or_else(|| fail(format!("{who} has no result")))?;
        let value = lookup(result, path)
            .map_err(|why| fail(format!("{who}'s result has no `{path}`{why}")))?;
        *left = left
            .checked_sub(weight(value, *left))
            .ok_or_else(|| fail("the references copy more than the batch may expand".into()))?;
        Ok(value.clone())
    }
}

fn lookup<'a>(root: &'a Value, path: &str) -> Result<&'a Value, String> {
    let mut cur = root;
    for seg in path.split('/') {
        if seg.is_empty() {
            return Err(" (empty path segment)".into());
        }
        cur = match cur {
            Value::Object(m) => m
                .get(seg)
                .ok_or_else(|| format!(" (missing key `{seg}`)"))?,
            Value::Array(a) => {
                let idx: usize = seg
                    .parse()
                    .map_err(|_| format!(" (`{seg}` is not an array index)"))?;
                a.get(idx)
                    .ok_or_else(|| format!(" (index {idx} out of bounds)"))?
            }
            _ => return Err(format!(" (cannot index into `{seg}`)")),
        };
    }
    Ok(cur)
}
