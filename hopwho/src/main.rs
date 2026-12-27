//! `hopwho <input>`: one report about an IP address, a domain or a URL, on stdout.

use hopwho_core::dns::Resolver;
use hopwho_core::{NAME, Target, VERSION, gather};
use std::process::ExitCode;

const USAGE: &str = "\
What is this address: DNS, origin network and registration data in one report.

Usage: hopwho <input>
       hopwho -h | -v

  <input>   an IP address, a domain or a URL (the host name is taken from it)
  -h        this help
  -v        the version

The window with the route and per-hop details is `ghopwho`.";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (Some(arg), None) = (args.next(), args.next()) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match arg.as_str() {
        "-h" | "--help" => println!("{NAME} {VERSION}\n{USAGE}"),
        "-v" | "--version" => println!("{NAME} {VERSION}"),
        option if option.starts_with('-') => {
            eprintln!("unknown option `{option}`\n\n{USAGE}");
            return ExitCode::from(2);
        }
        input => {
            let target = match Target::parse(input) {
                Ok(target) => target,
                Err(reason) => {
                    eprintln!("{reason}");
                    return ExitCode::from(2);
                }
            };
            let report = gather(&target, &Resolver::System);
            print!("{}", report.text());
            if !report.found {
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}
