//! MCP resources: active scene, command catalog, single element, single command.

use serde_json::{json, Value};

use crate::backend::Backend;

pub const SCENE_URI: &str = "drawcraft://scene";
pub const COMMANDS_URI: &str = "drawcraft://commands";
pub const ELEMENT_TEMPLATE: &str = "drawcraft://element/{id}";
pub const COMMAND_TEMPLATE: &str = "drawcraft://command/{id}";

pub enum ReadError {
    NotFound(String),
    Backend(String),
}

pub fn list() -> Value {
    json!({
        "resources": [
            {
                "uri": SCENE_URI,
                "name": "scene",
                "title": "Active scene",
                "description": "The active DrawCraft scene as JSON (elements, selection, camera, history counts).",
                "mimeType": "application/json",
            },
            {
                "uri": COMMANDS_URI,
                "name": "commands",
                "title": "Command catalog",
                "description": "Every DrawCraft command with label, parameter doc, and undoable flag.",
                "mimeType": "application/json",
            },
        ]
    })
}

pub fn templates() -> Value {
    json!({
        "resourceTemplates": [
            {
                "uriTemplate": ELEMENT_TEMPLATE,
                "name": "element",
                "title": "Element",
                "description": "One DrawCraft element as JSON.",
                "mimeType": "application/json",
            },
            {
                "uriTemplate": COMMAND_TEMPLATE,
                "name": "command",
                "title": "Command",
                "description": "One command's label, parameter docs, and undoable flag.",
                "mimeType": "application/json",
            },
        ]
    })
}

pub fn read(b: &mut dyn Backend, uri: &str) -> Result<Value, ReadError> {
    if uri == SCENE_URI {
        return b
            .call("document.inspect", json!({}))
            .map_err(ReadError::Backend);
    }
    if uri == COMMANDS_URI {
        return b
            .call("engine.commands", json!({}))
            .map_err(ReadError::Backend);
    }
    if let Some(id) = uri.strip_prefix("drawcraft://element/") {
        if id.is_empty() {
            return Err(ReadError::NotFound(uri.into()));
        }
        return match b.call("node.get", json!({ "id": id })) {
            Ok(Value::Null) => Err(ReadError::NotFound(uri.into())),
            Ok(v) => Ok(v),
            Err(e) if e.contains("no such element") => Err(ReadError::NotFound(uri.into())),
            Err(e) => Err(ReadError::Backend(e)),
        };
    }
    if let Some(id) = uri.strip_prefix("drawcraft://command/") {
        let all = b
            .call("engine.commands", json!({}))
            .map_err(ReadError::Backend)?;
        return all
            .as_array()
            .and_then(|a| {
                a.iter()
                    .find(|c| c.get("id").and_then(Value::as_str) == Some(id))
                    .cloned()
            })
            .ok_or_else(|| ReadError::NotFound(uri.into()));
    }
    Err(ReadError::NotFound(uri.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockBackend {
        fail_node_get: bool,
    }

    impl Backend for MockBackend {
        fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
            match method {
                "document.inspect" => Ok(json!({"elements": []})),
                "engine.commands" => Ok(json!([{"id": "element.create"}])),
                "node.get" => {
                    if self.fail_node_get {
                        Err("transport down".into())
                    } else if params["id"] == "ok1" {
                        Ok(json!({"id": "ok1"}))
                    } else if params["id"] == "null1" {
                        Ok(Value::Null)
                    } else {
                        Err("no such element".into())
                    }
                }
                _ => Err("unsupported".into()),
            }
        }

        fn has_ui(&self) -> bool {
            false
        }

        fn describe(&self) -> String {
            "mock".to_string()
        }
    }

    #[test]
    fn resources_list_templates_and_read_cover_all_paths() {
        let listed = list();
        assert_eq!(listed["resources"].as_array().unwrap().len(), 2);
        let tmpls = templates();
        assert_eq!(tmpls["resourceTemplates"].as_array().unwrap().len(), 2);

        let mut backend = MockBackend {
            fail_node_get: false,
        };
        assert!(read(&mut backend, SCENE_URI).is_ok());
        assert!(read(&mut backend, COMMANDS_URI).is_ok());
        assert_eq!(
            read(&mut backend, "drawcraft://element/ok1")
                .ok()
                .and_then(|v| v["id"].as_str().map(str::to_string))
                .as_deref(),
            Some("ok1")
        );
        assert!(matches!(
            read(&mut backend, "drawcraft://element/"),
            Err(ReadError::NotFound(_))
        ));
        assert!(matches!(
            read(&mut backend, "drawcraft://element/null1"),
            Err(ReadError::NotFound(_))
        ));
        assert!(matches!(
            read(&mut backend, "drawcraft://element/missing"),
            Err(ReadError::NotFound(_))
        ));
        assert!(read(&mut backend, "drawcraft://command/element.create").is_ok());
        assert!(matches!(
            read(&mut backend, "drawcraft://command/nonexistent"),
            Err(ReadError::NotFound(_))
        ));
        assert!(matches!(
            read(&mut backend, "drawcraft://unknown"),
            Err(ReadError::NotFound(_))
        ));

        let mut err_backend = MockBackend {
            fail_node_get: true,
        };
        assert!(matches!(
            read(&mut err_backend, "drawcraft://element/ok1"),
            Err(ReadError::Backend(_))
        ));
    }
}
