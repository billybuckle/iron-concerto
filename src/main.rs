use midir::MidiOutput;
use midir::os::unix::VirtualOutput;
use rodio::source::{SineWave, Source};
use rodio::{OutputStreamBuilder, Sink};
use std::{thread::sleep, time::Duration};
use sysinfo::System;

fn main() {
    // Setup sysinfo
    let mut sys: System = System::new();
    sys.refresh_cpu_usage();
    let number_of_cpus = sys.cpus().len();

    // Setup Rodio
    let stream_handle =
        OutputStreamBuilder::open_default_stream().expect("Failed to open audio stream");
    let mixer = stream_handle.mixer();

    // Create a sink for each CPU core
    let mut sinks: Vec<Sink> = Vec::new();
    for _ in 0..number_of_cpus {
        sinks.push(Sink::connect_new(mixer));
    }

    // Setup MIDI — creates a virtual port visible in GarageBand etc.
    let midi_out = MidiOutput::new("iron-concerto").unwrap();
    let mut conn = midi_out.create_virtual("iron-concerto").unwrap();
    let mut active_notes: Vec<u8> = vec![0u8; number_of_cpus];

    const BEAT: Duration = Duration::from_millis(500);

    // Main loop
    loop {
        sys.refresh_cpu_usage();
        sys.refresh_memory();

        // Compute memory-derived values once (same for all cores)
        let memory_pressure = compute_memory_pressure(&sys);
        let duration = compute_duration(memory_pressure);
        // Velocity 1–127; velocity 0 on a Note On is treated as Note Off in MIDI
        let velocity = ((memory_pressure * 127.0) as u8).max(1);

        // Phase 1: Note On for all cores
        for (i, cpu) in sys.cpus().iter().enumerate() {
            let channel = i as u8;
            let note = compute_midi_note(cpu.cpu_usage());
            conn.send(&[0x90 | channel, note, velocity]).unwrap();
            active_notes[i] = note;
        }

        // Hold the note for memory-pressure-derived duration
        sleep(duration);

        // Phase 2: Note Off for all cores
        for i in 0..number_of_cpus {
            conn.send(&[0x80 | i as u8, active_notes[i], 0]).unwrap();
        }

        // Rest until the next beat (saturating_sub prevents underflow if duration > BEAT)
        sleep(BEAT.saturating_sub(duration));
    }
}

fn compute_frequency(cpu_usage: f32) -> f32 {
    let min_freq: f32 = 1000.0;
    let max_freq: f32 = 10000.0;
    min_freq * (max_freq / min_freq).powf(cpu_usage / 100.0)
}

fn compute_midi_note(cpu_usage: f32) -> u8 {
    // C major pentatonic: C D E G A — always consonant, inherently "happy"
    // Two octaves starting from middle C (60)
    let scale = [60u8, 62, 64, 67, 69, 72, 74, 76, 79, 81]; // C4–A5
    let index = ((cpu_usage / 100.0) * (scale.len() - 1) as f32).round() as usize;
    scale[index]
}

fn compute_duration(memory_pressure: f32) -> Duration {
    let min_duration = Duration::from_millis(100);
    let max_duration = Duration::from_millis(1000);
    let duration_ms = min_duration.as_millis() as f32
        + memory_pressure * (max_duration.as_millis() as f32 - min_duration.as_millis() as f32);
    Duration::from_millis(duration_ms as u64)
}

fn compute_memory_pressure(sys: &System) -> f32 {
    sys.used_memory() as f32 / sys.total_memory() as f32
}
