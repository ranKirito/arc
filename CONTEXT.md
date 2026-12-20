---
name: Arc project context
last-updated: 2026-12-20
---

# Arc

Arc is a cross-platform Rust project for live Slovene and English captions, with dictation planned later. The `audio/` crate has CI for macOS, Windows and Linux.

## Current startup

Run `cargo run --locked` from `audio/`. Select a numbered input or playback device and press Enter to start a 10-second recording. The menu marks defaults and shows sample rates and channel counts. Invalid choices prompt again. Enter `q` or send EOF to quit before recording.

Arc saves a 32-bit float WAV in `audio/output/`, starting with `recording-001.wav` and skipping existing names. The file keeps the selected sample rate and channel count. The CLI reports the path, duration, frame count, dropped frames, ring buffer overflows and device buffer errors.

Playback capture uses WASAPI loopback on Windows and CPAL’s tap for output-only devices on macOS. A dash in place of a number means direct loopback is unavailable. For devices with both input and output on macOS, CPAL would open the input. On Linux with ALSA, select a configured monitor or loopback input. Start playback before selecting a playback source.

## Audio crate

- `src/main.rs` coordinates component loading, source selection and recording. It passes the selected `RecordingSource` and output directory to `recording::record`.
- `src/cli.rs` handles terminal input, the device menu, validation, warnings, progress and recording results. It belongs to the binary.
- `src/lib.rs` runs each component loader once in order and reports failures together before selection.
- `src/devices.rs` discovers inputs and outputs on `cpal::default_host()`. It keeps each device handle, role and default configuration. Devices with unreadable configurations are skipped with a warning.
- `src/recording.rs` opens the selected device and queues native samples in a preallocated one-second `rtrb` ring buffer. The worker converts samples to float and writes the WAV with Hound. It stops at 10 seconds of accepted frames and times out after 12 seconds if capture stalls. Full-buffer drops are counted and skipped. A failed recording removes its incomplete file.

## First milestone

1. **Done** — List microphones and playback devices with CPAL. Mark defaults and show sample rates and channel counts.
2. **Done** — Let the user choose one microphone or one playback device for loopback capture.
3. **Done** — Record 10 seconds at the selected sample rate and channel count, save a WAV and report capture statistics.
4. Add in-app replay to verify the source and sound quality.

## Design

Keep orchestration in `main.rs`, terminal interaction in `cli.rs` and reusable audio modules accessible through `lib.rs`. Keep processing and file I/O off the audio callback.

Later, add resampling, speech detection and transcription. A device mix loses app identity. For captions labelled by app, capture separate streams with native OS APIs and carry each source’s ID and timestamps through the pipeline. Keep microphone capture independently selectable.

## Kirito's thoughts:

if i am correct, we are buffering the audio in ram before saving. In other words should a recording go for too long, we will run out of ram. Therefore, I think we should periodically free ram after say a minute and then save to disk with another thread ofc. 