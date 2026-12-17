use std::ffi::OsString;

use clap::{Arg, Command, value_parser};

/// The command `units::dispatch` gets when argv names no subcommand.
pub const ROOT: &str = "oracle";

fn rest() -> Arg {
    Arg::new("args")
        .num_args(0..)
        .trailing_var_arg(true)
        .allow_hyphen_values(true)
        .value_parser(value_parser!(OsString))
}

/// Routes argv to a command. Anything this parser rejects runs the original, so it never
/// has to match every way the original accepts its arguments.
pub fn command() -> Command {
    Command::new(ROOT)
        .disable_help_flag(true)
        .disable_version_flag(true)
        .disable_help_subcommand(true)
        .args_conflicts_with_subcommands(true)
        .arg(rest())
        .subcommand(Command::new("chattab").disable_help_flag(true).arg(rest()))
        .subcommand(
            Command::new("editorfiles")
                .disable_help_flag(true)
                .arg(rest()),
        )
        .subcommand(Command::new("focus").disable_help_flag(true).arg(rest()))
        .subcommand(Command::new("launch").disable_help_flag(true).arg(rest()))
        .subcommand(Command::new("layout").disable_help_flag(true).arg(rest()))
        .subcommand(Command::new("policy").disable_help_flag(true).arg(rest()))
        .subcommand(Command::new("settings").disable_help_flag(true).arg(rest()))
        .subcommand(Command::new("state").disable_help_flag(true).arg(rest()))
        .subcommand(Command::new("store").disable_help_flag(true).arg(rest()))
        .subcommand(Command::new("text").disable_help_flag(true).arg(rest()))
        .subcommand(
            Command::new("transitions")
                .disable_help_flag(true)
                .arg(rest()),
        )
        .subcommand(Command::new("ui").disable_help_flag(true).arg(rest()))
        .subcommand(Command::new("updater").disable_help_flag(true).arg(rest()))
        .subcommand(Command::new("usage").disable_help_flag(true).arg(rest()))
        .subcommand(
            Command::new("usagefile")
                .disable_help_flag(true)
                .arg(rest()),
        )
        .subcommand(Command::new("verbs").disable_help_flag(true).arg(rest()))
        .subcommand(Command::new("window").disable_help_flag(true).arg(rest()))
}
