//! The command line.

use std::path::PathBuf;

use crate::command::Request;

pub const USAGE: &str = "\
polarized-headless: an always-on Polarized member with no UI

Usage:
  polarized-headless run              Run every map until SIGINT or SIGTERM
  polarized-headless join <invite>    Join an ungated map
  polarized-headless leave <map>      Leave a map
  polarized-headless list             List maps, their epochs, peers and last sync
  polarized-headless invite <map>     Print an invite listing this member first

<map> is a map's ID, or its name if no other map has it.

Options (with any subcommand):
  --data-dir <path>   The installation's data directory. Default:
                      $STATE_DIRECTORY, else $XDG_DATA_HOME/polarized-headless,
                      else ~/.local/share/polarized-headless
  -h, --help          Show this help
  -V, --version       Show the version
";

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cli {
    Help,
    Version,
    Run {
        data_dir: Option<PathBuf>,
        /// No Tor at all: for tests, which shouldn't touch the network.
        offline: bool,
    },
    Request {
        data_dir: Option<PathBuf>,
        request: Request,
    },
}

/// Parses the arguments after the program name. `--data-dir` may come
/// before or after the subcommand.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Cli, String> {
    let mut data_dir = None;
    let mut offline = false;
    let mut words = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Cli::Help),
            "-V" | "--version" => return Ok(Cli::Version),
            "--data-dir" => {
                let dir = args.next().ok_or("--data-dir needs a path")?;
                data_dir = Some(PathBuf::from(dir));
            }
            "--offline" => offline = true,
            _ => match arg.strip_prefix("--data-dir=") {
                Some(dir) => data_dir = Some(PathBuf::from(dir)),
                None if arg.starts_with('-') && arg.len() > 1 => {
                    return Err(format!("unknown option {arg}"));
                }
                None => words.push(arg),
            },
        }
    }
    let mut words = words.into_iter();
    let command = words.next().ok_or("no subcommand given")?;
    let mut one = |what: &str| {
        let arg = words
            .next()
            .ok_or_else(|| format!("{command} needs {what}"))?;
        Ok::<_, String>(arg)
    };
    let request = match command.as_str() {
        "run" => None,
        "join" => Some(Request::Join(one("an invite")?)),
        "leave" => Some(Request::Leave(one("a map's ID or name")?)),
        "invite" => Some(Request::Invite(one("a map's ID or name")?)),
        "list" => Some(Request::List),
        other => return Err(format!("unknown subcommand {other:?}")),
    };
    if let Some(extra) = words.next() {
        return Err(format!("unexpected argument {extra:?}"));
    }
    if offline && request.is_some() {
        return Err("--offline only goes with run".to_owned());
    }
    Ok(match request {
        None => Cli::Run { data_dir, offline },
        Some(request) => Cli::Request { data_dir, request },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, String> {
        super::parse(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn data_dir_goes_anywhere() {
        let expected = Cli::Request {
            data_dir: Some("/srv/pz".into()),
            request: Request::Leave("Home chain".into()),
        };
        assert_eq!(
            parse(&["--data-dir", "/srv/pz", "leave", "Home chain"]),
            Ok(expected.clone())
        );
        assert_eq!(
            parse(&["leave", "Home chain", "--data-dir=/srv/pz"]),
            Ok(expected)
        );
    }

    #[test]
    fn run_without_a_data_dir() {
        assert_eq!(
            parse(&["run"]),
            Ok(Cli::Run {
                data_dir: None,
                offline: false
            })
        );
    }

    #[test]
    fn mistakes_are_refused() {
        assert!(parse(&[]).is_err());
        assert!(parse(&["join"]).is_err());
        assert!(parse(&["list", "extra"]).is_err());
        assert!(parse(&["list", "--bogus"]).is_err());
        assert!(parse(&["list", "--offline"]).is_err());
        assert!(parse(&["list", "--data-dir"]).is_err());
    }
}
