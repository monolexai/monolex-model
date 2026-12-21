#![deny(unsafe_op_in_unsafe_fn)]

use monolex_model_core as core;
use serde::Deserialize;
use serde_json::{json, Value};

const MAX_INPUT: usize = 4 * 1024 * 1024;
const MAX_OUTPUT: usize = 8 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Request {
    Init,
    Apply {
        state: core::State,
        commands: Vec<core::Command>,
    },
    ApplyJson {
        state: core::State,
        command_json: String,
    },
    Query {
        state: core::State,
        query: core::Query,
    },
    Load {
        snapshot: String,
    },
}

fn error(code: &str, message: impl ToString) -> Value {
    json!({"schema":"monolex-model.web-result.v1","outcome":"refused",
        "error":{"code":code,"message":message.to_string()},"native_effects":false})
}

fn apply(state: core::State, commands: Vec<core::Command>) -> Value {
    match core::apply(&state, &commands) {
        Ok(next) => json!({"schema":"monolex-model.web-result.v1","outcome":"ok",
            "state":next.state,"changed":next.changed,"events":next.events,"native_effects":false}),
        Err(e) => error(&e.code, e.message),
    }
}

fn answer(request: Request) -> Value {
    match request {
        Request::Init => json!({"schema":"monolex-model.web-result.v1","outcome":"ok",
            "state":core::State::default(),"adapter_version":env!("CARGO_PKG_VERSION"),
            "model_schema":core::SCHEMA_VERSION,"native_effects":false}),
        Request::Apply { state, commands } => apply(state, commands),
        Request::ApplyJson { state, command_json } => {
            // Parsing in JavaScript first would hide duplicate fields from serde.
            let commands = if command_json.trim_start().starts_with('[') {
                serde_json::from_str::<Vec<core::Command>>(&command_json)
            } else {
                serde_json::from_str::<core::Command>(&command_json).map(|command| vec![command])
            };
            match commands {
                Ok(commands) => apply(state, commands),
                Err(e) => error("invalid_command_json", e),
            }
        }
        Request::Query { state, query } => match core::query(&state, &query) {
            Ok(answer) => {
                json!({"schema":"monolex-model.web-result.v1","outcome":"ok","answer":answer,"native_effects":false})
            }
            Err(e) => error(&e.code, e.message),
        },
        Request::Load { snapshot } => match core::migrate_snapshot(snapshot.as_bytes()) {
            Ok(migration) => {
                json!({"schema":"monolex-model.web-result.v1","outcome":"ok","state":migration.state,"migration":migration.report,"native_effects":false})
            }
            Err(e) => error(&e.code, e.message),
        },
    }
}

pub fn execute(input: &[u8]) -> Vec<u8> {
    let result = if input.len() > MAX_INPUT {
        error("input_limit", "browser request exceeds 4 MiB")
    } else {
        match serde_json::from_slice::<Request>(input) {
            Ok(request) => answer(request),
            Err(e) => error("invalid_request", e),
        }
    };
    let bytes = serde_json::to_vec(&result).expect("JSON-compatible response");
    if bytes.len() <= MAX_OUTPUT {
        bytes
    } else {
        serde_json::to_vec(&error(
            "output_limit",
            "browser response exceeds 8 MiB; previous state remains selected",
        ))
        .expect("literal response")
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Buffers {
        input: Vec<u8>,
        output: Vec<u8>,
        overflow: bool,
    }
    thread_local! { static BUFFERS: RefCell<Buffers> = RefCell::new(Buffers::default()); }

    #[unsafe(no_mangle)]
    pub extern "C" fn monolex_model_input_reset() {
        BUFFERS.with(|cell| {
            let mut b = cell.borrow_mut();
            b.input.clear();
            b.output.clear();
            b.overflow = false;
        });
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn monolex_model_input_push(byte: u32) {
        BUFFERS.with(|cell| {
            let mut b = cell.borrow_mut();
            if byte > 255 || b.input.len() >= MAX_INPUT {
                b.overflow = true;
            } else if !b.overflow {
                b.input.push(byte as u8);
            }
        });
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn monolex_model_execute() -> u32 {
        BUFFERS.with(|cell| {
            let mut b = cell.borrow_mut();
            b.output = if b.overflow {
                serde_json::to_vec(&error("input_limit", "input buffer exceeded its bound"))
                    .expect("literal response")
            } else {
                execute(&b.input)
            };
            b.output.len() as u32
        })
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn monolex_model_output_byte(index: u32) -> u32 {
        BUFFERS.with(|cell| {
            cell.borrow()
                .output
                .get(index as usize)
                .copied()
                .map(u32::from)
                .unwrap_or(0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn call(request: Value) -> Value {
        serde_json::from_slice(&execute(&serde_json::to_vec(&request).unwrap())).unwrap()
    }
    fn fixture() -> (core::State, Vec<core::Command>) {
        let commands: Vec<core::Command> =
            serde_json::from_str(include_str!("../../../examples/two-machines.json")).unwrap();
        (core::State::default(), commands)
    }

    #[test]
    fn web_display_is_the_same_single_projection_as_the_cli_core() {
        let commands: Vec<core::Command> =
            serde_json::from_str(include_str!("../../../examples/single-display.json")).unwrap();
        let state = core::apply(&core::State::default(), &commands)
            .unwrap()
            .state;
        let expected = core::project_display(&state, 40, 18).unwrap();
        let result = call(
            json!({"action":"query","state":state,"query":{"op":"display.show","cols":40,"rows":18}}),
        );
        assert_eq!(result["answer"], serde_json::to_value(expected).unwrap());
        assert_eq!(result["answer"]["placements"].as_object().unwrap().len(), 1);
    }
    #[test]
    fn browser_command_transport_returns_the_same_core_transition() {
        let (state, commands) = fixture();
        let expected = core::apply(&state, &commands).unwrap();
        let actual =
            call(json!({"action":"apply","state":state,"commands":commands}));
        assert_eq!(
            actual["state"],
            serde_json::to_value(expected.state).unwrap()
        );
        assert_eq!(actual["native_effects"], false);
    }
    #[test]
    fn rejected_command_never_returns_a_replacement_state() {
        let (state, commands) = fixture();
        let state = core::apply(&state, &commands).unwrap().state;
        let actual = call(
            json!({"action":"apply_json","state":state,
            "command_json":r#"{"op":"group.add","group":"review","member":{"kind":"group","id":"development"}}"#}),
        );
        assert_eq!(actual["outcome"], "refused");
        assert_eq!(actual["error"]["code"], "group_cycle");
        assert!(actual.get("state").is_none());
    }
    #[test]
    fn raw_snapshot_and_command_keep_duplicate_field_rejection() {
        let snapshot = r#"{"schema_version":1,"schema_version":1,"revision":0,"projects":{},"workspaces":{},"tabs":{},"groups":{},"views":{}}"#;
        assert_eq!(
            call(json!({"action":"load","snapshot":snapshot}))["outcome"],
            "refused"
        );
        let result = call(
            json!({"action":"apply_json","state":core::State::default(),
            "command_json":r#"{"op":"project.create","id":"first","id":"second","name":"Name"}"#}),
        );
        assert_eq!(result["error"]["code"], "invalid_command_json");
    }
    #[test]
    fn init_query_and_snapshot_roundtrip_need_no_native_resources() {
        let initial = call(json!({"action":"init"}));
        let loaded = call(json!({"action":"load","snapshot":initial["state"].to_string()}));
        assert_eq!(loaded["state"], initial["state"]);
        let summary =
            call(json!({"action":"query","state":loaded["state"],"query":{"op":"state.summary"}}));
        assert_eq!(summary["answer"]["runtime_connection"], "none");
        assert_eq!(summary["answer"]["tabs"], 0);
        assert_eq!(
            call(json!({"action":"connect_machine"}))["outcome"],
            "refused"
        );
    }
    #[test]
    fn browser_refuses_inexact_revisions_without_replacing_state() {
        let snapshot = r#"{"schema_version":1,"revision":9007199254740992,"projects":{},"workspaces":{},"tabs":{},"groups":{},"views":{}}"#;
        let result = call(json!({"action":"load","snapshot":snapshot}));
        assert_eq!(result["error"]["code"], "revision_limit");
        assert!(result.get("state").is_none());
    }
}
