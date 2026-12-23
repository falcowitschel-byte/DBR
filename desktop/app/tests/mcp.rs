//! MCP-Server: Weitergabe an die Befehle, abgelehnte Argumente und kaputte
//! Nachrichten. Eine falsche Anfrage darf die Sitzung nie beenden.

mod gemeinsam;

use gemeinsam::*;
use serde_json::{Value, json};

#[track_caller]
fn abgelehnt(calls: &[(&str, Value, &str)]) {
    let requests: Vec<_> = calls.iter().map(|(n, a, _)| (*n, a.clone())).collect();
    for ((name, _, expected), (error, text)) in calls.iter().zip(mcp_werkzeuge(&requests)) {
        assert!(error, "{name}: {text}");
        assert_eq!(text, format!("tool error: {expected}"), "{name}");
    }
}

#[test]
fn project_tools_pass_options_and_deviations_through() {
    let copy = Kopie::sample(1, "mcpprojekt");
    copy.zahl("HKD", "HKD01000000101", 88, 1700.0);
    let (projekt, katalog, sta) = (copy.text(), text(&catalog_path()), text(&sta_path()));
    let streng = |extra: Value| {
        let mut args = json!({"project": projekt, "require_exact": true});
        for (key, value) in extra.as_object().unwrap() {
            args[key] = value.clone();
        }
        args
    };
    let mit_katalog = json!({"catalog": katalog});
    let calls = [
        ("project_audit", streng(json!({}))),
        (
            "heating_outputs",
            streng(json!({"catalog": katalog, "deduction_percent": 10})),
        ),
        ("optimized_returns", streng(mit_katalog.clone())),
        ("hk_results", streng(mit_katalog)),
        (
            "valve_results",
            streng(
                json!({"catalog": katalog, "sta": sta, "v41d_prefix": "V41DDAN11A001000015001"}),
            ),
        ),
    ];
    let answers = mcp_werkzeuge(&calls);
    for ((name, _), (error, text)) in calls.iter().zip(&answers) {
        assert!(error, "{name}");
        // Der Bericht bleibt trotz Fehlercode erhalten.
        enthaelt(text, &["exact\": false", "stderr (exit 1): Fehler: "]);
    }
    // 10 % Abzug auf 1701 W: ffcc(0,9 · 1701) = 1531 W.
    enthaelt(&answers[1].1, &["\"computed_output_w\": 1531.0"]);
}

#[test]
fn passing_checks_return_no_error() {
    let (projekt, katalog) = (text(&sample_path(1)), text(&catalog_path()));
    let answers = mcp_werkzeuge(&[
        (
            "strand_results",
            json!({"project": projekt, "require_exact": true}),
        ),
        (
            "temperature_results",
            json!({"project": projekt, "catalog": katalog, "require_exact": null}),
        ),
        (
            "project_rooms",
            json!({"project": projekt, "format": "tsv"}),
        ),
        ("catalog_inspect", json!({"path": katalog, "labels": true})),
    ]);
    assert!(answers.iter().all(|(error, _)| !error), "{answers:?}");
    enthaelt(&answers[0].1, &["\"all_exact\": true"]);
    enthaelt(&answers[1].1, &["\"verification_passed\": true"]);
    enthaelt(&answers[2].1, &["01\t101\tHobbyraum"]);
    enthaelt(&answers[3].1, &["\"total_rows\": 58"]);
}

#[test]
fn wrong_argument_types_are_explained() {
    abgelehnt(&[
        (
            "project_summary",
            json!({}),
            "missing required argument project",
        ),
        (
            "project_summary",
            json!({"project": 5}),
            "project must be a string",
        ),
        (
            "project_summary",
            json!({"project": ""}),
            "project must not be empty",
        ),
        (
            "project_summary",
            json!({"project": "a", "write": 1}),
            "unknown argument \"write\"",
        ),
        (
            "project_rooms",
            json!({"project": "a", "format": "xml"}),
            "format must be json, csv or tsv",
        ),
        (
            "project_rooms",
            json!({"project": "a", "format": ""}),
            "format must not be empty",
        ),
        (
            "project_rooms",
            json!({"project": "a", "format": 1}),
            "format must be a string",
        ),
        (
            "project_audit",
            json!({"project": "a", "require_exact": "ja"}),
            "require_exact must be a boolean",
        ),
        (
            "heating_outputs",
            json!({"project": "a", "deduction_percent": "10"}),
            "deduction_percent must be a number",
        ),
        (
            "strand_results",
            json!({"project": "a\u{0}b"}),
            "project must not start with '-' or contain NUL",
        ),
    ]);
}

#[test]
fn no_tool_accepts_an_unknown_argument() {
    let list = mcp_roh(br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    let tools = list[0]["result"]["tools"].as_array().unwrap().clone();
    assert_eq!(tools.len(), 18);
    let calls: Vec<_> = tools
        .iter()
        .map(|tool| (tool["name"].as_str().unwrap(), json!({"schreiben": true})))
        .collect();
    for ((name, _), (error, text)) in calls.iter().zip(mcp_werkzeuge(&calls)) {
        assert!(error, "{name}");
        assert_eq!(text, "tool error: unknown argument \"schreiben\"", "{name}");
    }
    // Fehlen die Argumente ganz, gilt das wie ein leeres Objekt.
    let bare =
        br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"strand_results"}}"#;
    let answer = &mcp_roh(bare)[0]["result"];
    assert_eq!(answer["isError"], true);
    assert_eq!(
        answer["content"][0]["text"],
        "tool error: missing required argument project"
    );
}

#[test]
fn probe_arguments_are_checked_before_the_command_starts() {
    let regler = json!({"q_m3h": 1, "q_hi": 1, "x_hi": 1, "a_hi": 1, "y_hi": 1, "q_lo": 1, "x_lo": 1, "y_lo": 1});
    let mit = |key: &str, value: Value| {
        let mut args = regler.clone();
        args[key] = value;
        args
    };
    abgelehnt(&[
        (
            "einrohr_probe",
            json!({"formula": "x", "values": [1]}),
            "formula must be spread, pump-head, pressure-loss or pressure-loss-corrected",
        ),
        (
            "einrohr_probe",
            json!({}),
            "values must be an array of numbers",
        ),
        (
            "einrohr_probe",
            json!({"values": ["1"]}),
            "values must contain only numbers",
        ),
        (
            "vdi_part06_probe",
            json!({"formula": "x", "values": [1]}),
            "formula must be air, heating or cooling",
        ),
        (
            "vdi_part06_probe",
            json!({"values": 1}),
            "values must be an array of numbers",
        ),
        (
            "vdi_part06_probe",
            json!({"values": [null]}),
            "values must contain only numbers",
        ),
        (
            "vdi_part06_probe",
            json!({"values": [1, 2]}),
            "heating expects exactly 4 values, got 2",
        ),
        (
            "qt_setting_probe",
            json!({"tr_c": 40, "bereich_index": 2, "regler_percent": 50, "dn": 15}),
            "bereich_index must be integer 0 or 1",
        ),
        (
            "flow_controller_probe",
            mit("branch", json!("x")),
            "branch must be a or s",
        ),
        (
            "flow_controller_probe",
            mit("branch", json!("s")),
            "branch s requires kvs and rho",
        ),
        (
            "flow_controller_evaluate_probe",
            json!({"q_m3h": 1, "rho": 1}),
            "exactly one of family, v31d_key or tag_hex is required",
        ),
        (
            "flow_controller_evaluate_probe",
            json!({"q_m3h": 1, "rho": 1, "v31d_key": "V", "kvs": 1}),
            "kvs is only valid with family; v31d_key reads Kvs from V31D",
        ),
        (
            "flow_controller_evaluate_probe",
            json!({"q_m3h": 1, "rho": 1, "tag_hex": "0", "kvs": 1}),
            "kvs is only valid with family; tag_hex resolves Kvs from V31D",
        ),
    ]);
}

#[test]
fn probes_deliver_the_values_of_the_command() {
    let sta = text(&regler_path());
    let answers = mcp_werkzeuge(&[
        (
            "alt_valve_probe",
            json!({"sta": text(&sta_path()), "v41d_prefix": "V41DDAN11A001000015001", "volume_l_h": 50}),
        ),
        ("backcalc_probe", json!({"old_flow_c": 56, "mode": "E"})),
        (
            "einrohr_probe",
            json!({"formula": "pressure-loss-corrected", "values": [2, 4, 1000]}),
        ),
        (
            "vdi_part06_probe",
            json!({"formula": "air", "values": [20, 50]}),
        ),
        (
            "vdi_part06_probe",
            json!({"formula": "cooling", "values": [6, 12, 27, 50, 1.09]}),
        ),
        (
            "flow_controller_probe",
            json!({"q_m3h": 1, "q_hi": 1, "x_hi": 5, "a_hi": 0, "y_hi": 0, "q_lo": 0.5, "x_lo": 4, "y_lo": 0, "branch": "S", "kvs": 0, "rho": 1000}),
        ),
        (
            "flow_controller_evaluate_probe",
            json!({"family": "V44DSYN13N001000025001", "q_m3h": 0.6, "kvs": 0, "rho": 985.29, "sta": sta}),
        ),
        (
            "flow_controller_evaluate_probe",
            json!({"v31d_key": "V31DSYN23H023000065001", "q_m3h": 20, "rho": 985.29, "sta": sta}),
        ),
    ]);
    // Die Familie ist kein Typ L.
    enthaelt(&answers[0].1, &["\"ok\": false", "branch not ported"]);
    enthaelt(&answers[1].1, &["\"mode\": \"E\""]);
    // (2 / 4)² · 1000 = 250 mbar
    enthaelt(&answers[2].1, &["\"result\": 250.0"]);
    enthaelt(&answers[3].1, &["humidity_ratio"]);
    enthaelt(&answers[4].1, &["\"qpl_w\""]);
    enthaelt(&answers[5].1, &["\"branch\": \"s\"", "\"setting\": 5.0"]);
    enthaelt(
        &answers[6].1,
        &["\"kind\": \"branch_a\"", "\"selector\": \"family\""],
    );
    enthaelt(&answers[7].1, &["\"kvs\": 60.0", "\"setting\": 5.0"]);
    assert!(answers.iter().all(|(error, _)| !error), "{answers:?}");
}

#[test]
fn malformed_messages_get_an_error_and_the_session_goes_on() {
    let start = |params: Value| {
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": params}).to_string()
    };
    let call = |params: Value| {
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params}).to_string()
    };
    let faelle: Vec<(Vec<u8>, i64, &str)> = vec![
        (b"\xff\xfe".to_vec(), -32700, "invalid UTF-8"),
        (b"{".to_vec(), -32700, "parse error"),
        (b"5".to_vec(), -32600, "expected an object"),
        (b"[]".to_vec(), -32600, "empty batch"),
        (
            br#"{"jsonrpc":"2.0","id":[],"method":"ping"}"#.to_vec(),
            -32600,
            "id must be",
        ),
        (
            br#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#.to_vec(),
            -32600,
            "jsonrpc must be",
        ),
        (
            br#"{"jsonrpc":"2.0","id":1}"#.to_vec(),
            -32600,
            "missing method",
        ),
        (
            br#"{"jsonrpc":"2.0","id":1,"method":"nix"}"#.to_vec(),
            -32601,
            "method not found: nix",
        ),
        (
            br#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#.to_vec(),
            -32602,
            "requires an object params",
        ),
        (
            start(json!({})).into_bytes(),
            -32602,
            "requires params.protocolVersion",
        ),
        (
            start(json!({"protocolVersion": "2025-11-25", "capabilities": {}})).into_bytes(),
            -32602,
            "clientInfo{name,version}",
        ),
        (
            br#"{"jsonrpc":"2.0","id":1,"method":"tools/call"}"#.to_vec(),
            -32602,
            "tools/call requires an object params",
        ),
        (call(json!({})).into_bytes(), -32602, "requires params.name"),
        (
            call(json!({"name": "set_room"})).into_bytes(),
            -32602,
            "unknown tool \"set_room\"",
        ),
        (
            call(json!({"name": "project_audit", "arguments": 5})).into_bytes(),
            -32602,
            "arguments must be an object",
        ),
    ];
    // Leerzeilen und Benachrichtigungen ohne Kennung bleiben ohne Antwort.
    let mut input = b"  \r\n[{\"jsonrpc\":\"2.0\",\"method\":\"ping\"}]\n".to_vec();
    for (line, _, _) in &faelle {
        input.extend_from_slice(line);
        input.push(b'\n');
    }
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":\"ende\",\"method\":\"ping\"}");
    let answers = mcp_roh(&input);
    assert_eq!(answers.len(), faelle.len() + 1);
    for ((_, code, meldung), answer) in faelle.iter().zip(&answers) {
        assert_eq!(answer["error"]["code"], *code, "{answer}");
        enthaelt(answer["error"]["message"].as_str().unwrap(), &[meldung]);
    }
    assert_eq!(
        answers.last().unwrap(),
        &json!({"jsonrpc": "2.0", "id": "ende", "result": {}})
    );
}
