#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use find_plus_project_helper::write_project_tsv;

fn main() -> ExitCode {
    let mut arguments = std::env::args_os();
    let _program = arguments.next();
    let Some(path) = arguments.next() else {
        eprintln!("usage: find-plus-project-helper <project-file>");
        return ExitCode::from(2);
    };
    if arguments.next().is_some() {
        eprintln!("usage: find-plus-project-helper <project-file>");
        return ExitCode::from(2);
    }

    let stdout = io::stdout();
    let mut output = BufWriter::new(stdout.lock());
    let result = write_project_tsv(&PathBuf::from(path), &mut output)
        .and_then(|()| output.flush().map_err(Into::into));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
