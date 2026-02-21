use midir::MidiOutput;
use midir::os::unix::VirtualOutput;
use std::time::{Duration, Instant};
use std::thread::sleep;
use sysinfo::System;

fn main() {
    // Setup sysinfo
    let mut sys: System = System::new();
    sys.refresh_cpu_usage();
    let number_of_cpus = sys.cpus().len();

    // Setup MIDI — creates a virtual port visible in GarageBand etc.
    let midi_out = MidiOutput::new("iron-concerto").unwrap();
    let mut conn = midi_out.create_virtual("iron-concerto").unwrap();
    let mut active_notes: Vec<u8> = vec![0u8; number_of_cpus];

    const BEAT: Duration = Duration::from_millis(200);

    // Main loop
    loop {
        sys.refresh_cpu_usage();
        sys.refresh_memory();

        let memory_pressure = compute_memory_pressure(&sys);
        // Velocity driven by memory pressure (global)
        let velocity = ((memory_pressure * 127.0) as u8).max(1);

        let beat_end = Instant::now() + BEAT;

        // Send Note On for all cores, recording when each note should end
        let mut note_ends: Vec<Instant> = Vec::with_capacity(number_of_cpus);
        for (i, cpu) in sys.cpus().iter().enumerate() {
            let note = compute_midi_note(cpu.cpu_usage());
            conn.send(&[0x90 | i as u8, note, velocity]).unwrap();
            active_notes[i] = note;
            // Inverted: high CPU = short note, low CPU = long sustained note
            note_ends.push(Instant::now() + compute_note_duration(cpu.cpu_usage()));
        }

        // Polling loop — send Note Off for each core as its duration expires
        let mut notes_off = vec![false; number_of_cpus];
        while Instant::now() < beat_end {
            for i in 0..number_of_cpus {
                if !notes_off[i] && Instant::now() >= note_ends[i] {
                    conn.send(&[0x80 | i as u8, active_notes[i], 0]).unwrap();
                    notes_off[i] = true;
                }
            }
            sleep(Duration::from_millis(5));
        }

        // Ensure any notes still held at beat end are turned off
        for i in 0..number_of_cpus {
            if !notes_off[i] {
                conn.send(&[0x80 | i as u8, active_notes[i], 0]).unwrap();
            }
        }
    }
}

fn compute_midi_note(cpu_usage: f32) -> u8 {
    // C major pentatonic: C D E G A — always consonant, inherently "happy"
    // Two octaves starting from middle C (60)
    let scale = [60u8, 62, 64, 67, 69, 72, 74, 76, 79, 81]; // C4–A5
    let index = ((cpu_usage / 100.0) * (scale.len() - 1) as f32).round() as usize;
    scale[index]
}

fn compute_note_duration(cpu_usage: f32) -> Duration {
    // Inverted: high CPU = short (staccato), low CPU = long (sustained)
    // Clamp to BEAT max so notes always end within the beat
    let inverted = 1.0 - (cpu_usage / 100.0);
    let min_ms = 50.0_f32;
    let max_ms = 480.0_f32; // just under BEAT (500ms)
    Duration::from_millis((min_ms + inverted * (max_ms - min_ms)) as u64)
}

fn compute_memory_pressure(sys: &System) -> f32 {
    sys.used_memory() as f32 / sys.total_memory() as f32
}
