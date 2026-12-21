use std::io;
use std::process;

use entr_rs::cli::Cli;
use entr_rs::error::{exit_codes, EntrError};
use entr_rs::event_loop;
use entr_rs::executor;
use entr_rs::input;
use entr_rs::signals;
use entr_rs::terminal;
use entr_rs::watcher;

fn main() {
    // Initialize logging for EV_TRACE support
    env_logger::init();

    // Handle -h flag before clap (matches C behavior)
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "-h" {
        print_usage(true);
        process::exit(exit_codes::SUCCESS);
    }

    // Check if we have any arguments
    if args.len() < 2 {
        print_usage(false);
        process::exit(exit_codes::ERROR);
    }

    // Run the main application
    if let Err(e) = run() {
        // Special handling for directory altered (exit code 2)
        if matches!(e, EntrError::DirectoryAltered) {
            eprintln!("entr: {}", e);
            process::exit(exit_codes::DIRECTORY_ALTERED);
        }
        eprintln!("entr: {}", e);
        process::exit(e.exit_code());
    }
}

fn run() -> Result<(), EntrError> {
    // Parse CLI arguments
    let cli = Cli::parse()?;
    cli.validate()?;

    // Build configuration
    let config = cli.build_config()?;

    // Check for TTY (interactive mode requires TTY)
    if !config.noninteractive && terminal::is_tty() {
        // If stdin is a TTY and we're not in non-interactive mode, show usage
        print_usage(false);
        process::exit(exit_codes::ERROR);
    }

    // Process input from stdin
    let stdin = io::stdin();
    let watch_list = input::process_input(stdin.lock(), &config)?;

    // Initialize components
    let mut watcher = watcher::create_watcher()?;
    let signal_handler = signals::SignalHandler::new()?;
    let executor = executor::Executor::new(config.clone(), signal_handler.terminating_flag())?;
    let terminal_manager = terminal::TerminalManager::new(!config.noninteractive);

    // Register files with watcher
    for file in watch_list.files() {
        watcher.watch(file)?;
    }

    // Create and run event loop
    let mut event_loop = event_loop::EventLoop::new(
        watcher,
        config,
        watch_list,
        executor,
        signal_handler,
        terminal_manager,
    );

    event_loop.run(&cli.utility)
}

fn print_usage(summary: bool) {
    eprintln!("release: {}", env!("CARGO_PKG_VERSION"));
    eprintln!("usage: entr [-acdhnprsxz] utility [argument [/_] ...] < filenames");
    if !summary {
        eprintln!("hint: use -h to display option summary");
        return;
    }

    println!("summary:");
    println!("    -a  Do not consolidate events");
    println!("    -c  Clear screen before execution");
    println!("    -d  Track files added or removed from directories");
    println!("    -h  Display this option summary");
    println!("    -n  Non-interactive mode");
    println!("    -p  Wait for first event");
    println!("    -r  Run as a background process, use signal to restart");
    println!("    -s  Evaluate using a shell");
    println!("    -x  Format exit status");
    println!("    -z  Exit after the utility completes");
    println!("docs:");
    println!("    man entr");
}
