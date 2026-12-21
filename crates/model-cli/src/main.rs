#![forbid(unsafe_code)]
mod args;
mod store;
mod import_herdr;

use args::*;
use clap::{CommandFactory, Parser};
use monolex_model_core as core;
use serde_json::{json, Value};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

pub(crate) struct Failure {
    outcome: &'static str,
    code: String,
    message: String,
    exit: i32,
}

impl Failure {
    fn refused(code: &str, message: impl Into<String>) -> Self {
        Self {
            outcome: "refused",
            code: code.into(),
            message: message.into(),
            exit: 1,
        }
    }
    fn indeterminate(code: &str, message: impl Into<String>) -> Self {
        Self {
            outcome: "indeterminate",
            code: code.into(),
            message: message.into(),
            exit: 3,
        }
    }
    fn io(error: std::io::Error) -> Self {
        Self::refused("io_error", error.to_string())
    }
    fn json(error: serde_json::Error) -> Self {
        Self::refused("invalid_json", error.to_string())
    }
    fn model(error: core::ModelError) -> Self {
        Self::refused(&error.code, error.message)
    }
}

struct Options {
    state: Option<PathBuf>,
    dry_run: bool,
}
impl Options {
    fn path(&self) -> Result<&Path, Failure> {
        self.state.as_deref().ok_or_else(|| {
            Failure::refused(
                "state_required",
                "pass --state PATH; no application store is selected implicitly",
            )
        })
    }
    fn no_mutation_flags(&self) -> Result<(), Failure> {
        if self.dry_run {
            return Err(Failure::refused(
                "invalid_option",
                "--dry-run and --expect-revision apply to model mutations only",
            ));
        }
        Ok(())
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, Failure> {
    serde_json::from_slice(&store::input(path)?).map_err(Failure::json)
}

fn mutate(options: &Options, commands: &[core::Command]) -> Result<Value, Failure> {
    let store = store::LockedStore::acquire(options.path()?)?;
    let current = store.load()?;
    let result = core::apply(&current, commands).map_err(Failure::model)?;
    if result.changed && !options.dry_run {
        store.publish(&result.state, true)?;
    }
    let mut answer = json!({"revision_before": current.revision, "revision":result.state.revision,
        "changed":result.changed, "dry_run":options.dry_run, "events":result.events,
        "native_effects":false, "runtime_connection":"none"});
    if options.dry_run {
        answer["preview_state"] = serde_json::to_value(&result.state).map_err(Failure::json)?;
    }
    Ok(answer)
}

fn read(options: &Options, query: &core::Query) -> Result<Value, Failure> {
    options.no_mutation_flags()?;
    core::query(&store::load(options.path()?)?, query).map_err(Failure::model)
}

fn schemas(kind: SchemaKind) -> Value {
    match kind {
        SchemaKind::State => json!(schemars::schema_for!(core::State)),
        SchemaKind::Command => json!(schemars::schema_for!(core::Command)),
        SchemaKind::Query => json!(schemars::schema_for!(core::Query)),
        SchemaKind::All => json!({"state":schemars::schema_for!(core::State),
            "command":schemars::schema_for!(core::Command), "query":schemars::schema_for!(core::Query),
            "note":"Structural schemas; core validation also enforces references, cycles, layouts and atomic transitions."}),
    }
}

fn catalog(command: &clap::Command) -> Value {
    json!({"name":command.get_name(), "about":command.get_about().map(ToString::to_string),
        "arguments":command.get_arguments().map(|arg| json!({"id":arg.get_id().as_str(),
            "long":arg.get_long(),"help":arg.get_help().map(ToString::to_string),
            "required":arg.is_required_set(), "global":arg.is_global_set(),
            "possible_values":arg.get_value_parser().possible_values().map(|values| values.map(|v|v.get_name().to_string()).collect::<Vec<_>>())
        })).collect::<Vec<_>>(),
        "subcommands":command.get_subcommands().map(catalog).collect::<Vec<_>>()})
}

fn run(options: &Options, command: Top) -> Result<Value, Failure> {
    match command {
        Top::ImportHerdr { file, machine, source, project } => {
            let (state, report) = import_herdr::import(&store::input(&file)?, &machine, &source, &project)?;
            if !options.dry_run { store::LockedStore::acquire(options.path()?)?.publish(&state, false)?; }
            Ok(json!({"imported":true,"created":!options.dry_run,"dry_run":options.dry_run,
                "revision":state.revision,"state":options.dry_run.then_some(&state),"lineage":report,
                "native_effects":false,"runtime_connection":"none"}))
        },
        Top::Preview {
            file,
            cols,
            rows,
            metrics,
        } => {
            if options.dry_run {
                return Err(Failure::refused(
                    "invalid_option",
                    "preview already has no write effect",
                ));
            }
            let bytes = store::input(&file)?;
            let commands: Vec<core::Command> =
                if bytes.iter().copied().find(|b| !b.is_ascii_whitespace()) == Some(b'[') {
                    serde_json::from_slice(&bytes)
                } else {
                    serde_json::from_slice::<core::Command>(&bytes).map(|c| vec![c])
                }
                .map_err(Failure::json)?;
            let metrics = metrics
                .as_deref()
                .map(read_json::<core::DisplayMetrics>)
                .transpose()?;
            let state = store::load(options.path()?)?;
            core::query(
                &state,
                &core::Query::Preview {
                    commands,
                    cols,
                    rows,
                    metrics,
                },
            )
            .map_err(Failure::model)
        }
        Top::Display {
            cols,
            rows,
            metrics: Some(path),
        } => {
            let metrics = read_json(&path)?;
            read(
                options,
                &core::Query::Display {
                    cols,
                    rows,
                    metrics: Some(metrics),
                },
            )
        }
        Top::Demo => {
            options.no_mutation_flags()?;
            let commands: Vec<core::Command> =
                serde_json::from_str(include_str!("../../../examples/single-display.json"))
                    .map_err(Failure::json)?;
            let result = core::apply(&core::State::default(), &commands).map_err(Failure::model)?;
            store::LockedStore::acquire(options.path()?)?.publish(&result.state, false)?;
            Ok(
                json!({"created":true,"schema_version":core::SCHEMA_VERSION,"revision":result.state.revision,"active_view":result.state.surface.active_view,"native_effects":false}),
            )
        }
        Top::View {
            command: ViewAction::Rules { view, file },
        } => {
            #[derive(serde::Deserialize)]
            struct Rules {
                filters: Vec<core::FilterRule>,
                grouping: Vec<core::GroupRule>,
            }
            let rules: Rules = read_json(&file)?;
            mutate(
                options,
                &[core::Command::ViewRules {
                    view,
                    filters: rules.filters,
                    grouping: rules.grouping,
                }],
            )
        }
        Top::Schema { kind } => {
            options.no_mutation_flags()?;
            Ok(schemas(kind))
        }
        Top::Commands => {
            options.no_mutation_flags()?;
            let mut cli = Cli::command();
            cli.build();
            Ok(
                json!({"cli":catalog(&cli),"core_commands":schemas(SchemaKind::Command),"core_queries":schemas(SchemaKind::Query)}),
            )
        }
        Top::Apply { file } => mutate(options, &[read_json(&file)?]),
        Top::Batch { file } => mutate(options, &read_json::<Vec<core::Command>>(&file)?),
        Top::Query { file } => read(options, &read_json(&file)?),
        Top::Layout {
            command: LayoutAction::Set { view, file },
        } => mutate(
            options,
            &[core::Command::LayoutSet {
                view,
                layout: read_json(&file)?,
            }],
        ),
        Top::State { command } => {
            options.no_mutation_flags()?;
            match command {
                StateAction::Init => {
                    let state = core::State::default();
                    store::LockedStore::acquire(options.path()?)?.publish(&state, false)?;
                    Ok(json!({"revision":0,"created":true,"native_effects":false}))
                }
                StateAction::Import { from } => {
                    let migrated =
                        core::migrate_snapshot(&store::input(&from)?).map_err(Failure::model)?;
                    store::LockedStore::acquire(options.path()?)?
                        .publish(&migrated.state, false)?;
                    Ok(
                        json!({"revision":migrated.state.revision,"imported":true,"migration":migrated.report,"native_effects":false}),
                    )
                }
                StateAction::Export { out } => {
                    let state = store::load(options.path()?)?;
                    if out == Path::new("-") {
                        return serde_json::to_value(state).map_err(Failure::json);
                    }
                    store::LockedStore::acquire(&out)?.publish(&state, false)?;
                    Ok(json!({"revision":state.revision,"exported":out,"native_effects":false}))
                }
                StateAction::Show => read(options, &core::Query::State),
                StateAction::Summary => read(options, &core::Query::Summary),
                StateAction::Validate => {
                    let state = store::load(options.path()?)?;
                    Ok(
                        json!({"valid":true,"schema_version":state.schema_version,"revision":state.revision,"runtime_connection":"none"}),
                    )
                }
            }
        }
        other => match args::model_action(other)
            .map_err(|message| Failure::refused("invalid_command", message))?
        {
            ModelAction::Read(query) => read(options, &query),
            ModelAction::Write(command) => mutate(options, &[command]),
        },
    }
}

fn emit(value: &Value, compact: bool) {
    let bytes = if compact {
        serde_json::to_vec(value)
    } else {
        serde_json::to_vec_pretty(value)
    };
    let Ok(mut bytes) = bytes else {
        std::process::exit(3)
    };
    bytes.push(b'\n');
    if std::io::stdout().lock().write_all(&bytes).is_err() {
        std::process::exit(3);
    }
}

fn main() {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            let metadata = matches!(
                error.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            );
            if metadata || !std::env::args_os().any(|arg| arg == "--json") {
                error.exit();
            }
            emit(
                &json!({"schema":"monolex-model.result.v1","outcome":"refused",
                "error":{"code":"usage","message":error.to_string()}}),
                true,
            );
            std::process::exit(2);
        }
    };
    let Some(command) = cli.command else {
        let _ = Cli::command().print_help();
        println!();
        return;
    };
    let options = Options {
        state: cli.state,
        dry_run: cli.dry_run,
    };
    match run(&options, command) {
        Ok(answer) => {
            if !cli.json {
                if let Some(tree) = answer.get("tree").and_then(Value::as_str) {
                    if std::io::stdout().lock().write_all(tree.as_bytes()).is_err() {
                        std::process::exit(3);
                    }
                    return;
                }
            }
            emit(
                &json!({"schema":"monolex-model.result.v1","outcome":"ok","answer":answer}),
                cli.json,
            );
        }
        Err(error) => {
            emit(
                &json!({"schema":"monolex-model.result.v1","outcome":error.outcome,
                "error":{"code":error.code,"message":error.message}}),
                cli.json,
            );
            std::process::exit(error.exit);
        }
    }
}
