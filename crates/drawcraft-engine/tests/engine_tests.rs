use std::sync::Arc;

use drawcraft_engine::file_access::{confined, read, write, Roots};
use drawcraft_engine::inspect::{scene_json, InspectOptions};
use drawcraft_engine::{all_commands, Session};
use serde_json::json;

#[test]
fn registry_has_no_duplicate_ids_and_rejects_unknown_params() {
    let cmds = all_commands();
    assert!(cmds.len() >= 25);
    let mut s = Session::new();
    let err = s
        .execute("element.create", &json!({"type": "rectangle", "bogus": 1}))
        .unwrap_err();
    assert!(err.contains("unknown parameter `bogus`"), "{err}");
}

#[test]
fn batch_step_refs_and_single_undo_step_and_rollback() {
    let mut s = Session::new();
    let res = s
        .execute(
            "command.batch",
            &json!({
                "commands": [
                    {"command": "element.create", "as": "a", "params": {"type": "rectangle", "x": 100, "y": 100, "width": 160, "height": 80}},
                    {"command": "element.create", "as": "b", "params": {"type": "ellipse", "x": 400, "y": 100, "width": 160, "height": 80}},
                    {"command": "text.create", "params": {"text": "Start", "containerId": {"$ref": "a"}}},
                    {"command": "arrow.connect", "as": "edge", "params": {"from": {"$ref": "a"}, "to": {"$ref": "b"}, "label": "next", "elbowed": true}}
                ]
            }),
        )
        .unwrap();
    let arr = res.as_array().unwrap();
    assert_eq!(arr.len(), 4);
    assert_eq!(s.ctrl.history.undo_len(), 1);
    // 2 shapes + bound text + arrow + arrow label = 5 elements
    assert_eq!(s.ctrl.scene.non_deleted_elements().count(), 5);

    // Undo removes the entire batch in one step
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(s.ctrl.scene.non_deleted_elements().count(), 0);
    s.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(s.ctrl.scene.non_deleted_elements().count(), 5);

    // Failing batch rolls back completely
    let err = s
        .execute(
            "command.batch",
            &json!({
                "commands": [
                    {"command": "element.create", "params": {"type": "diamond", "x": 0, "y": 0}},
                    {"command": "element.set", "params": {"ids": ["missing_id"], "props": {"opacity": 50}}}
                ]
            }),
        )
        .unwrap_err();
    assert!(err.contains("no such element"), "{err}");
    assert_eq!(s.ctrl.scene.non_deleted_elements().count(), 5);
    assert_eq!(s.ctrl.history.undo_len(), 1);
}

#[test]
fn batch_continue_keeps_valid_steps_and_reports_errors() {
    let mut s = Session::new();
    let res = s
        .execute(
            "command.batch",
            &json!({
                "onError": "continue",
                "commands": [
                    {"command": "element.create", "as": "ok_box", "params": {"type": "rectangle", "x": 10, "y": 10}},
                    {"command": "element.set", "as": "bad", "params": {"ids": ["nope"], "props": {"opacity": 10}}},
                    {"command": "element.set", "params": {"ids": [{"$ref": "ok_box"}], "props": {"backgroundColor": "#a5d8ff"}}}
                ]
            }),
        )
        .unwrap();
    let arr = res.as_array().unwrap();
    assert_eq!(arr[0]["ok"], true);
    assert_eq!(arr[1]["ok"], false);
    assert_eq!(arr[2]["ok"], true);
    assert_eq!(s.ctrl.scene.non_deleted_elements().count(), 1);
}

#[test]
fn inspect_supports_fields_and_outline_and_roots_confine_io() {
    let mut s = Session::new();
    s.execute(
        "element.create",
        &json!({"type": "text", "x": 10, "y": 20, "text": "Hello DrawCraft"}),
    )
    .unwrap();
    let outline = scene_json(
        &s,
        &InspectOptions::parse(&json!({"outline": true})).unwrap(),
    );
    assert_eq!(outline["elementCount"], 1);
    assert_eq!(outline["elements"][0]["text"], "Hello DrawCraft");

    let sparse = scene_json(
        &s,
        &InspectOptions::parse(&json!({"fields": ["type", "x"]})).unwrap(),
    );
    assert!(sparse["elements"][0].get("y").is_none());
    assert_eq!(sparse["elements"][0]["type"], "text");

    // File access confinement. Scratch dir under the project's target
    // folder, not /tmp: that temp dir has a small quota on this machine
    // that can be full while the home drive has space.
    let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-scratch")
        .join(format!("drawcraft_engine_test_{}", std::process::id()));
    let rdir = tmp.join("read_only");
    let wdir = tmp.join("write_ok");
    std::fs::create_dir_all(&rdir).unwrap();
    std::fs::create_dir_all(&wdir).unwrap();
    std::fs::write(rdir.join("in.txt"), b"hello").unwrap();

    let roots =
        Arc::new(Roots::new(&[rdir.display().to_string()], &[wdir.display().to_string()]).unwrap());
    confined(Some(&roots), || {
        assert_eq!(read(rdir.join("in.txt")).unwrap(), b"hello");
        assert!(write(rdir.join("nope.txt"), b"x").is_err());
        write(wdir.join("ok.txt"), b"ok").unwrap();
        assert!(read("/etc/passwd").is_err());
        assert!(write(wdir.join("sub/../escape.txt"), b"no").is_err());
    });
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn nested_batch_records_single_undo_and_validates_bindings() {
    let mut s = Session::new();
    s.execute(
        "command.batch",
        &json!({
            "commands": [
                {"command": "element.create", "params": {"type": "rectangle", "x": 10, "y": 10}},
                {
                    "command": "command.batch",
                    "params": {
                        "commands": [
                            {"command": "element.create", "params": {"type": "ellipse", "x": 200, "y": 10}},
                            {"command": "element.create", "params": {"type": "diamond", "x": 400, "y": 10}}
                        ]
                    }
                }
            ]
        }),
    )
    .unwrap();
    assert_eq!(s.ctrl.scene.non_deleted_elements().count(), 3);
    assert_eq!(s.ctrl.history.undo_len(), 1);
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(s.ctrl.scene.non_deleted_elements().count(), 0);

    // Invalid containerId and frameId must fail before mutating the scene
    let err = s
        .execute(
            "text.create",
            &json!({"text": "orphan", "containerId": "does_not_exist"}),
        )
        .unwrap_err();
    assert!(err.contains("container"), "{err}");
    let arrow = s
        .execute(
            "element.create",
            &json!({"type": "arrow", "points": [[0, 0], [50, 0]]}),
        )
        .unwrap();
    let arrow_id = arrow["id"].as_str().unwrap();
    let freedraw = s
        .execute(
            "element.create",
            &json!({"type": "freedraw", "points": [[0, 0], [20, 10]]}),
        )
        .unwrap();
    let freedraw_id = freedraw["id"].as_str().unwrap();
    let err = s
        .execute(
            "element.create",
            &json!({"type": "text", "text": "bad", "containerId": freedraw_id}),
        )
        .unwrap_err();
    assert!(err.contains("cannot contain bound text"), "{err}");
    let err = s
        .execute(
            "element.create",
            &json!({"type": "rectangle", "frameId": arrow_id}),
        )
        .unwrap_err();
    assert!(err.contains("frame"), "{err}");
    let rect = s
        .execute("element.create", &json!({"type": "rectangle"}))
        .unwrap();
    let rect_id = rect["id"].as_str().unwrap();
    let err = s
        .execute(
            "element.set",
            &json!({"ids": [rect_id], "props": {"frameId": arrow_id}}),
        )
        .unwrap_err();
    assert!(err.contains("frame"), "{err}");
}

#[test]
fn panic_hunt_every_command_rejects_hostile_params_without_panicking() {
    let mut s = Session::new();
    let non_object_inputs = [json!(123), json!(true), json!("bad"), json!([])];
    let object_or_null_inputs = [
        serde_json::Value::Null,
        json!({}),
        json!({"__unknown_hostile_key__": 1, "ids": ["nonexistent"], "x": f64::NAN, "width": -999999.0}),
    ];
    for spec in drawcraft_engine::all_commands() {
        // Avoid writing real files during the sweep by passing bogus paths or empty params;
        // file.* must explicitly fail cleanly rather than succeeding silently.
        if spec.id.starts_with("file.") {
            let err = s
                .execute(spec.id, &json!({"__unknown_hostile_key__": true}))
                .unwrap_err();
            assert!(!err.is_empty(), "{} should return non-empty error", spec.id);
            continue;
        }
        for input in &non_object_inputs {
            let err = s.execute(spec.id, input).unwrap_err();
            assert!(
                err.contains("object"),
                "{} should reject non-object params: {err}",
                spec.id
            );
        }
        for input in &object_or_null_inputs {
            let res = s.execute(spec.id, input);
            assert!(
                res.is_ok() || res.as_ref().is_err_and(|e| !e.is_empty()),
                "{} returned empty error for {input}",
                spec.id
            );
            for el in s.ctrl.scene.non_deleted_elements() {
                assert!(
                    el.x.is_finite()
                        && el.y.is_finite()
                        && el.width.is_finite()
                        && el.height.is_finite(),
                    "command {} produced non-finite element geometry",
                    spec.id
                );
            }
        }
    }
}

#[test]
fn run_guarded_catches_panics_and_preserves_caller() {
    let res: Result<(), String> = drawcraft_engine::run_guarded(|| {
        panic!("simulated command bug");
    });
    let err = res.unwrap_err();
    assert!(err.contains("simulated command bug"), "{err}");
}
