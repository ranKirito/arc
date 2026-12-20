use std::io::{self, Write};

use anyhow::{Context, Result, ensure};
use audio::devices::{Devices, RecordingSource, SourceKind};
use audio::recording::{self, Recording};

pub(super) fn show_loading() {
    println!("Loading input and playback devices...");
}

pub(super) fn select_source(devices: &Devices) -> Result<Option<&RecordingSource>> {
    for warning in &devices.warnings {
        eprintln!("{warning}");
    }

    let mut sources = Vec::new();
    println!("\nRecording sources ({} seconds)", recording::SECONDS);
    for source in devices.inputs.iter().chain(&devices.outputs) {
        if !recording::can_record(source) {
            println!(
                "  - Playback — {} (direct loopback unavailable)",
                source.name
            );
            continue;
        }
        sources.push(source);
        let kind = match source.kind {
            SourceKind::Input => "Input",
            SourceKind::Playback => "Playback (loopback)",
        };
        let marker = if source.is_default { " (default)" } else { "" };
        println!(
            "  {}. {kind} — {}{marker} — {} Hz, {} ch",
            sources.len(),
            source.name,
            source.config.sample_rate(),
            source.config.channels()
        );
    }
    ensure!(!sources.is_empty(), "No recording sources available");

    loop {
        print!(
            "Select a source and then press enter (1-{}, q to quit)> ",
            sources.len()
        );
        io::stdout().flush()?;
        let mut line = String::new();
        let bytes = io::stdin()
            .read_line(&mut line)
            .context("Failed to read selection")?;
        let choice = line.trim();
        if bytes == 0 || choice.eq_ignore_ascii_case("q") {
            return Ok(None);
        }
        if let Ok(number) = choice.parse::<usize>()
            && (1..=sources.len()).contains(&number)
        {
            return Ok(Some(sources[number - 1]));
        }
        eprintln!("Enter a number from 1 to {} or q to quit.", sources.len());
    }
}

pub(super) fn show_recording_start(source: &RecordingSource) {
    println!(
        "Recording {} seconds from {}...",
        recording::SECONDS,
        source.name
    );
}

pub(super) fn report_recording(source: &RecordingSource, result: Result<Recording>) -> Result<()> {
    let report = result.with_context(|| format!("Failed to record from {}", source.name))?;
    println!("Saved {}", report.path.display());
    println!(
        "{:.2} s, {} frames, {} dropped frames, {} buffer overflows, {} device buffer glitches",
        report.frames as f64 / source.config.sample_rate() as f64,
        report.frames,
        report.dropped_frames,
        report.overflows,
        report.xruns,
    );
    Ok(())
}
