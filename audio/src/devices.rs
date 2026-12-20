use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait};
use cpal::{Device, DeviceId, Host, SupportedStreamConfig};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Input,
    Playback,
}

pub struct RecordingSource {
    pub device: Device,
    pub kind: SourceKind,
    pub name: String,
    pub config: SupportedStreamConfig,
    pub is_default: bool,
}

pub struct Devices {
    host: Host,
    pub inputs: Vec<RecordingSource>,
    pub outputs: Vec<RecordingSource>,
    pub warnings: Vec<String>,
}

impl Devices {
    pub fn new(host: Host) -> Self {
        Self {
            host,
            inputs: Vec::new(),
            outputs: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub fn load_inputs(&mut self) -> Result<()> {
        self.inputs = collect_sources(
            self.host.input_devices()?,
            self.host.default_input_device(),
            SourceKind::Input,
            &mut self.warnings,
        );
        Ok(())
    }

    pub fn load_outputs(&mut self) -> Result<()> {
        self.outputs = collect_sources(
            self.host.output_devices()?,
            self.host.default_output_device(),
            SourceKind::Playback,
            &mut self.warnings,
        );
        Ok(())
    }
}

fn device_id(device: &Device, name: &str, warnings: &mut Vec<String>) -> Option<DeviceId> {
    match device.id() {
        Ok(id) => Some(id),
        Err(error) => {
            warnings.push(format!("Could not identify {name}: {error}"));
            None
        }
    }
}

fn collect_sources(
    devices: impl Iterator<Item = Device>,
    default: Option<Device>,
    kind: SourceKind,
    warnings: &mut Vec<String>,
) -> Vec<RecordingSource> {
    let mut sources = Vec::new();
    let default_id = default.and_then(|device| device_id(&device, "the default device", warnings));
    for device in devices {
        let name = match device.description() {
            Ok(description) => description.name().to_owned(),
            Err(error) => format!("Unknown device ({error})"),
        };
        let config = match kind {
            SourceKind::Input => device.default_input_config(),
            SourceKind::Playback => device.default_output_config(),
        };
        match config {
            Ok(config) => sources.push(RecordingSource {
                is_default: default_id.is_some()
                    && device_id(&device, &name, warnings) == default_id,
                device,
                kind,
                name,
                config,
            }),
            Err(error) => warnings.push(format!(
                "Skipping {name} — configuration unavailable ({error})"
            )),
        }
    }
    sources
}
