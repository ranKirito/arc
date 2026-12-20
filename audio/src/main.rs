mod cli;

use std::path::Path;

use anyhow::Result;
use audio::{Component, devices::Devices, load_components, recording};

fn main() -> Result<()> {
    let components: &[Component<Devices>] = &[
        ("input devices", Devices::load_inputs),
        ("playback devices", Devices::load_outputs),
    ];

    let mut devices = Devices::new(cpal::default_host());
    cli::show_loading();
    load_components(&mut devices, components)?;

    let Some(source) = cli::select_source(&devices)? else {
        return Ok(());
    };

    let output = Path::new(env!("CARGO_MANIFEST_DIR")).join("output");
    cli::show_recording_start(source);
    let result = recording::record(source, &output);
    cli::report_recording(source, result)
}
