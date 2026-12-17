//! Every command, answered by the logic crate. Written by hand: `rust-anything app wire` only
//! takes units it bridged, and these files can't cross its C# bridge (see ADR-013). Don't run
//! `wire` here, it would overwrite this file.

mod commands;
mod fixture;

use std::ffi::OsString;
use std::process::ExitCode;

use clap::ArgMatches;

pub fn dispatch(command: &str, matches: &ArgMatches) -> Option<ExitCode> {
    let extra = matches
        .get_many::<OsString>("args")
        .is_some_and(|mut args| args.next().is_some());
    Some(commands::run(if extra { "" } else { command }))
}
