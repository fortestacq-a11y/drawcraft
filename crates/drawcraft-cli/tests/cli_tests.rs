#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::ffi::OsString;

use drawcraft_cli::run;
use serde_json::Value;

fn exec_cli(args: &[&str]) -> (i32, String, String) {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run(args.iter().map(OsString::from), &mut out, &mut err);
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

#[test]
fn cli_help_commands_run_info_export_convert_diff() {
    let (code, out, _) = exec_cli(&["--help"]);
    assert_eq!(code, 0);
    assert!(out.contains("drawcraft-cli"));

    let (code, _, _) = exec_cli(&["--no-such-flag"]);
    assert_eq!(code, 2);

    let (code, out, _) = exec_cli(&["commands", "--json", "--filter", "arrow"]);
    assert_eq!(code, 0);
    let cmds: Vec<Value> = serde_json::from_str(&out).unwrap();
    assert!(cmds.iter().any(|c| c["id"] == "arrow.connect"));

    // Scratch dir under the project's target folder, not the system temp
    // dir: on this machine /tmp has a small quota that can be full while
    // the home drive has space, which otherwise fails with quota errors.
    let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-scratch")
        .join(format!("drawcraft_cli_test_{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let script = tmp.join("script.json");
    let scene_a = tmp.join("a.drawcraft");
    let scene_b = tmp.join("b.excalidraw");
    let out_png = tmp.join("out.png");
    let out_svg = tmp.join("out.svg");

    std::fs::write(
        &script,
        r#"[
          {"command": "element.create", "as": "r1", "params": {"type": "rectangle", "x": 0, "y": 0, "width": 120, "height": 60}},
          {"command": "element.create", "as": "r2", "params": {"type": "ellipse", "x": 240, "y": 0, "width": 120, "height": 60}},
          {"command": "arrow.connect", "params": {"from": {"$ref": "r1"}, "to": {"$ref": "r2"}, "label": "ok"}}
        ]"#,
    )
    .unwrap();

    let (code, out, err) = exec_cli(&[
        "run",
        script.to_str().unwrap(),
        "--out",
        scene_a.to_str().unwrap(),
        "--automation-read-root",
        tmp.to_str().unwrap(),
        "--automation-write-root",
        tmp.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "stderr: {err}\nstdout: {out}");
    assert!(scene_a.exists());

    let (code, out, _) = exec_cli(&["info", scene_a.to_str().unwrap(), "--json"]);
    assert_eq!(code, 0);
    let info: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(info["elementCount"], 4);

    let (code, _, _) = exec_cli(&[
        "export",
        scene_a.to_str().unwrap(),
        "-o",
        out_png.to_str().unwrap(),
        "--embed-scene",
    ]);
    assert_eq!(code, 0);
    assert!(out_png.exists());

    let (code, _, _) = exec_cli(&[
        "export",
        scene_a.to_str().unwrap(),
        "-o",
        out_svg.to_str().unwrap(),
    ]);
    assert_eq!(code, 0);
    assert!(out_svg.exists());

    // Refuses overwrite without --in-place
    let (code, _, err) = exec_cli(&[
        "convert",
        scene_a.to_str().unwrap(),
        scene_a.to_str().unwrap(),
    ]);
    assert_eq!(code, 2, "{err}");

    let (code, _, _) = exec_cli(&[
        "convert",
        scene_a.to_str().unwrap(),
        scene_b.to_str().unwrap(),
    ]);
    assert_eq!(code, 0);

    let (code, out, _) = exec_cli(&["diff", scene_a.to_str().unwrap(), scene_b.to_str().unwrap()]);
    assert_eq!(code, 0, "{out}");

    // Embedded PNG roundtrip
    let (code, out, _) = exec_cli(&["info", out_png.to_str().unwrap(), "--json"]);
    assert_eq!(code, 0);
    let png_info: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(png_info["elementCount"], 4);

    // Negative --scale yields validation exit code 2 (not swallowed as an option flag)
    let (code, _, err) = exec_cli(&[
        "export",
        scene_a.to_str().unwrap(),
        "-o",
        out_png.to_str().unwrap(),
        "--scale",
        "-1",
    ]);
    assert_eq!(
        code, 2,
        "expected exit code 2 for negative --scale, got: {err}"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}
