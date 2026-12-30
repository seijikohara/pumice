//! Measures the time of the functions that only read.
//!
//! The example changes nothing. It leaves out the locations that macOS protects,
//! so macOS shows no question. `docs/development.md` describes its use.

use std::{
    env,
    path::PathBuf,
    time::{Instant, SystemTime},
};

use pumice_core::{Control, Error, LOCATIONS, format_size};
use pumice_macos::{Engine, LocationState};

fn main() -> Result<(), Error> {
    // No function in this example writes to the history.
    let engine = Engine::new(env::temp_dir().join("pumice-measure"))?;
    let control = Control::default();
    let locations: Vec<_> = LOCATIONS
        .iter()
        .filter(|location| !location.is_protected())
        .collect();

    let start = Instant::now();
    let mut files = 0;
    let mut previous = start;
    engine.scan(&locations, &control, &mut |report| {
        let now = Instant::now();
        if report.state == LocationState::Complete {
            println!(
                "{:>8.3} s  {:>10}  {:>10} freed  {:>8} files  {}",
                (now - previous).as_secs_f64(),
                format_size(report.usage.size),
                format_size(report.usage.freed),
                report.usage.files,
                report.location.id
            );
        }
        files += report.usage.files;
        previous = now;
    })?;
    println!(
        "{:>8.3} s  all locations, {files} files",
        start.elapsed().as_secs_f64()
    );

    let folders: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    if !folders.is_empty() {
        let start = Instant::now();
        let report = engine.find_cargo_targets(&folders, &control)?;
        println!(
            "{:>8.3} s  {} build folders of Cargo, {}, {} files",
            start.elapsed().as_secs_f64(),
            report.items.len(),
            format_size(report.usage.size),
            report.usage.files
        );
    }

    let start = Instant::now();
    let startup = engine.startup_items(&control)?;
    println!(
        "{:>8.3} s  {} startup items, login items: {}",
        start.elapsed().as_secs_f64(),
        startup.items.len(),
        startup.has_login_items
    );

    let start = Instant::now();
    let checks = engine.health().checks(SystemTime::now());
    println!(
        "{:>8.3} s  {} checks of the health",
        start.elapsed().as_secs_f64(),
        checks.len()
    );

    let start = Instant::now();
    let settings = engine.read_settings()?;
    println!(
        "{:>8.3} s  {} settings",
        start.elapsed().as_secs_f64(),
        settings.len()
    );

    let start = Instant::now();
    let damaged = engine.damaged_preferences(&control)?;
    println!(
        "{:>8.3} s  {} damaged preferences files",
        start.elapsed().as_secs_f64(),
        damaged.len()
    );
    Ok(())
}
