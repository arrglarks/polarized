//! `polarized-headless`: see the crate's README section and `--help`.

#[cfg(not(unix))]
fn main() -> std::process::ExitCode {
    eprintln!("polarized-headless runs on Linux only");
    std::process::ExitCode::FAILURE
}

#[cfg(unix)]
fn main() -> std::process::ExitCode {
    unix::main()
}

#[cfg(unix)]
mod unix {
    use std::io::Write;
    use std::process::ExitCode;
    use std::time::Duration;

    use polarized_headless::cli::{self, Cli, USAGE};
    use polarized_headless::command::Request;
    use polarized_headless::gate::Eve;
    use polarized_headless::login::{self, PrintUrl};
    use polarized_headless::{Config, client, data_dir, error, info};
    use polarized_net_arti::ArtiTransport;
    use polarized_releases::ReleasesConfig;
    use polarized_runtime::Offline;
    use polarized_zkillboard::ZkillboardConfig;
    use tokio::signal::unix::{SignalKind, signal};

    /// Exit code for a command line that doesn't parse.
    const USAGE_ERROR: u8 = 2;

    pub fn main() -> ExitCode {
        let cli = match cli::parse(std::env::args().skip(1)) {
            Ok(cli) => cli,
            Err(e) => {
                eprintln!("polarized-headless: {e}\n\n{USAGE}");
                return ExitCode::from(USAGE_ERROR);
            }
        };
        let (data_dir, work) = match cli {
            Cli::Help => {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            Cli::Version => {
                println!("polarized-headless {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            Cli::Run {
                data_dir,
                offline,
                update_check,
                kill_feed,
            } => (
                data_dir,
                Work::Run {
                    offline,
                    update_check,
                    kill_feed,
                },
            ),
            Cli::Login { data_dir } => (data_dir, Work::Login),
            Cli::Request { data_dir, request } => (data_dir, Work::Request(request)),
        };
        let Some(data_dir) = data_dir::from_env(data_dir) else {
            eprintln!(
                "polarized-headless: no data directory: pass --data-dir, or set STATE_DIRECTORY, XDG_DATA_HOME or HOME"
            );
            return ExitCode::FAILURE;
        };
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("couldn't start the Tokio runtime");
        let mut config = Config::new(data_dir, Eve::from_env());
        let code = runtime.block_on(async move {
            let result = match work {
                Work::Run {
                    offline,
                    update_check,
                    kill_feed,
                } => {
                    config.releases = update_check.then(ReleasesConfig::github);
                    config.zkillboard = kill_feed.then(ZkillboardConfig::zkillboard);
                    return run(config, offline).await;
                }
                Work::Request(request) => client::request(&config, &request).await,
                Work::Login => {
                    login::login(&config, std::sync::Arc::new(PrintUrl), stdin_lines()).await
                }
            };
            match result {
                Ok(text) => {
                    print!("{text}");
                    let _ = std::io::stdout().flush();
                    ExitCode::SUCCESS
                }
                Err(message) => {
                    eprintln!("polarized-headless: {message}");
                    ExitCode::FAILURE
                }
            }
        });
        // Don't wait on Arti's blocking work (its state database) for long.
        runtime.shutdown_timeout(Duration::from_secs(1));
        code
    }

    enum Work {
        Run {
            offline: bool,
            update_check: bool,
            kill_feed: bool,
        },
        Login,
        Request(Request),
    }

    /// Each line read from stdin, on a thread of its own; the channel
    /// closes at end of input.
    fn stdin_lines() -> tokio::sync::mpsc::Receiver<String> {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        std::thread::spawn(move || {
            for line in std::io::stdin().lines() {
                let Ok(line) = line else { return };
                if tx.blocking_send(line).is_err() {
                    return;
                }
            }
        });
        rx
    }

    async fn run(config: Config, offline: bool) -> ExitCode {
        let (Ok(mut terminate), Ok(mut interrupt)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::interrupt()),
        ) else {
            error!("couldn't listen for SIGTERM and SIGINT");
            return ExitCode::FAILURE;
        };
        let stop = async move {
            tokio::select! {
                _ = terminate.recv() => info!("SIGTERM received"),
                _ = interrupt.recv() => info!("SIGINT received"),
            }
            // A second signal exits at once, without waiting for shutdown.
            tokio::spawn(async move {
                tokio::select! {
                    _ = terminate.recv() => {}
                    _ = interrupt.recv() => {}
                }
                error!("second signal: exiting without finishing shutdown");
                std::process::exit(1);
            });
        };
        let result = if offline {
            polarized_headless::run(config, Offline, None, stop).await
        } else {
            let tor = std::sync::Arc::new(ArtiTransport::open(&config.data_dir.join("tor")));
            let status = tor.status();
            // Every map runs from disk at once; Tor connects in the
            // background, retrying until it can (offline first).
            tor.bootstrap();
            polarized_headless::run(config, tor, Some(status), stop).await
        };
        match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                error!("{e}");
                ExitCode::FAILURE
            }
        }
    }
}
