//! Command line entry point.

use std::io::{stderr, stdout};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = testdata_generator::run(&args, &mut stdout().lock(), &mut stderr().lock());
    ExitCode::from(code)
}
