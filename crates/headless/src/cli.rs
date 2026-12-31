//! The command line.

use std::path::PathBuf;

use crate::command::Request;

pub const USAGE: &str = "\
polarized-headless: an always-on Polarized member with no UI

Usage:
  polarized-headless run              Run every map until SIGINT or SIGTERM
  polarized-headless join <invite>    Join an ungated map
  polarized-headless join <invite> --character <character>
                                      Join a gated map with a gate character.
                                      For a map it is in already, join only adds
                                      the invite's addresses; no character needed
  polarized-headless leave <map>      Leave a map
  polarized-headless list             List maps, their epochs, peers and last sync
  polarized-headless invite <map>     Print an invite listing this member first
  polarized-headless login            Log in a gate character (EVE SSO, no scopes)
  polarized-headless logout <character>
                                      Delete its gate login; switch it off everywhere
  polarized-headless characters       List the characters and the maps each is on in
  polarized-headless switch <map> <character> on|off
                                      Switch a gate character on or off for a gated map

<map> is a map's ID, or its name if no other map has it. <character> is a
character's ID or name.

Options (with any subcommand, unless they say otherwise):
  --data-dir <path>   The installation's data directory. Default:
                      $STATE_DIRECTORY, else $XDG_DATA_HOME/polarized-headless,
                      else ~/.local/share/polarized-headless
  --no-update-check   With run: don't ask GitHub, once a day, whether a new
                      version of Polarized is out
  --no-kill-feed      With run: never contact zKillboard; still pass on the
                      kills other members send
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
        /// Ask GitHub for new versions (#474): unless `--no-update-check`
        /// or `--offline` is given.
        update_check: bool,
        /// Read zKillboard's feed when it is this member's turn (#505):
        /// unless `--no-kill-feed` or `--offline` is given.
        kill_feed: bool,
    },
    /// Log in a gate character.
    Login {
        data_dir: Option<PathBuf>,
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
    let mut no_update_check = false;
    let mut no_kill_feed = false;
    let mut character = None;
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
            "--no-update-check" => no_update_check = true,
            "--no-kill-feed" => no_kill_feed = true,
            "--character" => {
                character = Some(args.next().ok_or("--character needs a name or ID")?);
            }
            _ => match arg.strip_prefix("--data-dir=") {
                Some(dir) => data_dir = Some(PathBuf::from(dir)),
                None if arg.starts_with("--character=") => {
                    character = Some(arg["--character=".len()..].to_owned());
                }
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
        "run" | "login" => None,
        "join" => Some(Request::Join {
            invite: one("an invite")?,
            character: character.take(),
        }),
        "leave" => Some(Request::Leave(one("a map's ID or name")?)),
        "invite" => Some(Request::Invite(one("a map's ID or name")?)),
        "list" => Some(Request::List),
        "characters" => Some(Request::Characters),
        "logout" => Some(Request::Logout(one("a character's name or ID")?)),
        "switch" => {
            let map = one("a map's ID or name")?;
            let character = one("a character's name or ID")?;
            let on = match one("on or off")?.as_str() {
                "on" => true,
                "off" => false,
                other => return Err(format!("switch takes on or off, not {other:?}")),
            };
            Some(Request::Switch { map, character, on })
        }
        other => return Err(format!("unknown subcommand {other:?}")),
    };
    if let Some(extra) = words.next() {
        return Err(format!("unexpected argument {extra:?}"));
    }
    if offline && command != "run" {
        return Err("--offline only goes with run".to_owned());
    }
    if no_update_check && command != "run" {
        return Err("--no-update-check only goes with run".to_owned());
    }
    if no_kill_feed && command != "run" {
        return Err("--no-kill-feed only goes with run".to_owned());
    }
    if character.is_some() {
        return Err("--character only goes with join".to_owned());
    }
    Ok(match request {
        None if command == "login" => Cli::Login { data_dir },
        None => Cli::Run {
            data_dir,
            offline,
            update_check: !(offline || no_update_check),
            kill_feed: !(offline || no_kill_feed),
        },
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
                offline: false,
                update_check: true,
                kill_feed: true,
            })
        );
    }

    #[test]
    fn run_checks_for_updates_unless_told_not_to_or_offline() {
        let checks = |args: &[&str]| match parse(args) {
            Ok(Cli::Run { update_check, .. }) => update_check,
            other => panic!("{other:?}"),
        };
        assert!(checks(&["run"]));
        assert!(!checks(&["run", "--no-update-check"]));
        assert!(!checks(&["--no-update-check", "run"]));
        assert!(!checks(&["run", "--offline"]));
        assert!(parse(&["list", "--no-update-check"]).is_err());
    }

    #[test]
    fn run_reads_zkillboards_feed_unless_told_not_to_or_offline() {
        let reads = |args: &[&str]| match parse(args) {
            Ok(Cli::Run { kill_feed, .. }) => kill_feed,
            other => panic!("{other:?}"),
        };
        assert!(reads(&["run"]));
        assert!(reads(&["run", "--no-update-check"]));
        assert!(!reads(&["run", "--no-kill-feed"]));
        assert!(!reads(&["--no-kill-feed", "run"]));
        assert!(!reads(&["run", "--offline"]));
        assert!(parse(&["list", "--no-kill-feed"]).is_err());
    }

    #[test]
    fn mistakes_are_refused() {
        assert!(parse(&[]).is_err());
        assert!(parse(&["join"]).is_err());
        assert!(parse(&["list", "extra"]).is_err());
        assert!(parse(&["list", "--bogus"]).is_err());
        assert!(parse(&["list", "--offline"]).is_err());
        assert!(parse(&["list", "--data-dir"]).is_err());
        assert!(parse(&["list", "--character", "Arr"]).is_err());
        assert!(parse(&["join", "pz1:abc", "--character"]).is_err());
        assert!(parse(&["switch", "Chain", "Arr"]).is_err());
        assert!(parse(&["switch", "Chain", "Arr", "maybe"]).is_err());
        assert!(parse(&["login", "--offline"]).is_err());
    }

    #[test]
    fn join_takes_a_character_before_or_after_the_invite() {
        let expected = Ok(Cli::Request {
            data_dir: None,
            request: Request::Join {
                invite: "pz1:abc".into(),
                character: Some("Arr Glarks".into()),
            },
        });
        assert_eq!(
            parse(&["join", "--character", "Arr Glarks", "pz1:abc"]),
            expected
        );
        assert_eq!(
            parse(&["join", "pz1:abc", "--character=Arr Glarks"]),
            expected
        );
    }

    #[test]
    fn switch_takes_a_map_a_character_and_on_or_off() {
        assert_eq!(
            parse(&["switch", "Chain", "2112625428", "off"]),
            Ok(Cli::Request {
                data_dir: None,
                request: Request::Switch {
                    map: "Chain".into(),
                    character: "2112625428".into(),
                    on: false,
                },
            })
        );
        assert_eq!(parse(&["login"]), Ok(Cli::Login { data_dir: None }));
    }
}
