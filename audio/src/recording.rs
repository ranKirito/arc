use std::fs::{self, File};
use std::io::{BufWriter, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail, ensure};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use hound::{WavSpec, WavWriter};
use rtrb::RingBuffer;

use crate::devices::{RecordingSource, SourceKind};

pub const SECONDS: u32 = 10;

pub struct Recording {
    pub path: PathBuf,
    pub frames: u32,
    pub dropped_frames: usize,
    pub overflows: usize,
    pub xruns: usize,
}

#[derive(Default)]
struct Counters {
    dropped_frames: AtomicUsize,
    overflows: AtomicUsize,
    xruns: AtomicUsize,
}

pub fn can_record(source: &RecordingSource) -> bool {
    match source.kind {
        SourceKind::Input => true,
        // CPAL opens the ordinary input on duplex CoreAudio devices. ALSA needs a monitor input.
        SourceKind::Playback => {
            cfg!(target_os = "windows")
                || (cfg!(target_os = "macos") && !source.device.supports_input())
        }
    }
}

pub fn record(source: &RecordingSource, output: &Path) -> Result<Recording> {
    ensure!(
        can_record(source),
        "Direct loopback is unavailable for this device. Choose a loopback or monitor input instead."
    );

    thread::scope(|scope| {
        thread::Builder::new()
            .name("wav-recorder".into())
            .spawn_scoped(scope, || record_file(source, output))?
            .join()
            .map_err(|_| anyhow!("Recording worker panicked"))?
    })
}

fn record_file(source: &RecordingSource, output: &Path) -> Result<Recording> {
    let capture = match source.config.sample_format() {
        SampleFormat::I8 => capture::<i8>,
        SampleFormat::I16 => capture::<i16>,
        SampleFormat::I24 => capture::<cpal::I24>,
        SampleFormat::I32 => capture::<i32>,
        SampleFormat::I64 => capture::<i64>,
        SampleFormat::U8 => capture::<u8>,
        SampleFormat::U16 => capture::<u16>,
        SampleFormat::U24 => capture::<cpal::U24>,
        SampleFormat::U32 => capture::<u32>,
        SampleFormat::U64 => capture::<u64>,
        SampleFormat::F32 => capture::<f32>,
        SampleFormat::F64 => capture::<f64>,
        format => bail!("Unsupported recording format {format}"),
    };

    fs::create_dir_all(output).with_context(|| format!("Cannot create {}", output.display()))?;
    let mut number = 1;
    let (path, file) = loop {
        let path = output.join(format!("recording-{number:03}.wav"));
        match File::create_new(&path) {
            Ok(file) => break (path, file),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => number += 1,
            Err(error) => {
                return Err(error).with_context(|| format!("Cannot create {}", path.display()));
            }
        }
    };

    match capture(source, file) {
        Ok((frames, counts)) => Ok(Recording {
            path,
            frames,
            dropped_frames: counts.dropped_frames.load(Relaxed),
            overflows: counts.overflows.load(Relaxed),
            xruns: counts.xruns.load(Relaxed),
        }),
        Err(error) => {
            if let Err(cleanup) = fs::remove_file(&path) {
                return Err(error).context(format!(
                    "Could not remove incomplete {}: {cleanup}",
                    path.display()
                ));
            }
            Err(error)
        }
    }
}

fn capture<T>(source: &RecordingSource, file: File) -> Result<(u32, Arc<Counters>)>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let config = source.config.config();
    let channels = usize::from(config.channels);
    let spec = WavSpec {
        channels: config.channels,
        sample_rate: config.sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    ensure!(
        channels > 0 && config.sample_rate > 0,
        "Invalid audio format"
    );
    let mut writer = WavWriter::new(BufWriter::new(file), spec)?;
    let samples_per_second = config.sample_rate as usize * channels;
    let target = samples_per_second * SECONDS as usize;
    let (mut producer, mut consumer) = RingBuffer::<T>::new(samples_per_second);
    let counts = Arc::new(Counters::default());
    let drops = Arc::clone(&counts);
    let errors = Arc::clone(&counts);
    let (send_error, stream_error) = mpsc::sync_channel(1);
    let mut remaining = target;

    // Both microphone and loopback capture use an input stream on the selected device.
    let stream = source
        .device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                let len = remaining.min(data.len());
                if len == 0 {
                    return;
                }
                // Enqueue whole blocks so a full buffer cannot shift the channel order.
                if producer.push_entire_slice(&data[..len]).is_ok() {
                    remaining -= len;
                } else {
                    drops.dropped_frames.fetch_add(len / channels, Relaxed);
                    drops.overflows.fetch_add(1, Relaxed);
                }
            },
            move |error| match error.kind() {
                cpal::ErrorKind::Xrun => {
                    errors.xruns.fetch_add(1, Relaxed);
                }
                cpal::ErrorKind::RealtimeDenied => {}
                _ => {
                    let _ = send_error.try_send(error);
                }
            },
            Some(Duration::from_secs(5)),
        )
        .context("Cannot open the audio capture stream")?;

    stream
        .play()
        .context("Cannot start the audio capture stream")?;
    // Stop by frame count. A stalled stream must also have a bounded wait.
    let deadline = Instant::now() + Duration::from_secs(u64::from(SECONDS) + 2);
    while (writer.len() as usize) < target {
        if let Ok(error) = stream_error.try_recv() {
            return Err(error).context("Audio capture failed");
        }
        ensure!(
            Instant::now() < deadline,
            "Capture timed out after {} frames. Check device access and playback activity.",
            writer.duration()
        );
        let available = consumer.slots();
        if available == 0 {
            thread::sleep(Duration::from_millis(2));
            continue;
        }
        for sample in consumer.read_chunk(available)? {
            writer.write_sample(sample.to_sample::<f32>())?;
        }
    }
    drop(stream);
    let frames = writer.duration();
    writer.finalize().context("Cannot finalize WAV file")?;
    Ok((frames, counts))
}
