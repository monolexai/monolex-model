#![allow(dead_code)]
use monolex_model_core::*;
use serde_json::Value;
pub fn fixture() -> State {
    let ops: Vec<Command> =
        serde_json::from_str(include_str!("../../../../examples/single-display.json")).unwrap();
    apply(&State::default(), &ops).unwrap().state
}
pub fn command(v: Value) -> Command {
    serde_json::from_value(v).unwrap()
}
pub fn run(s: &mut State, v: Value) {
    *s = apply(s, &[command(v)]).unwrap().state;
}
pub fn frame(s: &State, cols: u16, rows: u16) -> Value {
    serde_json::to_value(project_display(s, cols, rows).unwrap()).unwrap()
}
pub fn anchor(s: &State, parent: Container, subject: Subject) -> String {
    structure(s, &s.views["main"])
        .unwrap()
        .reference(&parent, &subject)
        .unwrap()
        .anchor
        .clone()
}
pub fn group(id: &str) -> Subject {
    Subject::Group { id: id.into() }
}
pub fn workspace(id: &str) -> Container {
    Container::Workspace { id: id.into() }
}
