use clap::{Parser, ValueEnum};
use midir::MidiOutput;
use midir::os::unix::VirtualOutput;
use std::thread::sleep;
use std::time::{Duration, Instant};
use sysinfo::System;

#[derive(Parser)]
#[command(name = "iron-concerto", about = "CPU sonification via MIDI")]
struct Config {
    /// Beat duration in milliseconds
    #[arg(short, long, default_value_t = 200)]
    beat_ms: u64,

    /// Musical scale for note mapping
    #[arg(short, long, value_enum, default_value_t = Scale::Pentatonic)]
    scale: Scale,

    /// High CPU = long notes (default: high CPU = short/staccato)
    #[arg(long)]
    sustain: bool,

    /// Minimum MIDI velocity (loudness) for notes, driven by global CPU load
    #[arg(long, default_value_t = 50.0)]
    min_velocity: f32,
}

#[derive(Clone, ValueEnum)]
enum Scale {
    Pentatonic,
    Major,
    Minor,
}

impl Scale {
    /// Returns the MIDI note numbers for this scale, spanning roughly two octaves from C4.
    fn notes(&self) -> &[u8] {
        match self {
            Scale::Pentatonic => &[60, 62, 64, 67, 69, 72, 74, 76, 79, 81], // C D E G A (×2)
            Scale::Major => &[60, 62, 64, 65, 67, 69, 71, 72, 74, 76],      // C D E F G A B C D E
            Scale::Minor => &[60, 62, 63, 65, 67, 68, 70, 72, 74, 75], // C D Eb F G Ab Bb C D Eb
        }
    }
}

fn main() {
    let config = Config::parse();
    let beat = Duration::from_millis(config.beat_ms);

    // Setup sysinfo
    let mut sys: System = System::new();
    sys.refresh_cpu_usage();
    let number_of_cpus = sys.cpus().len();

    // Setup MIDI — creates a virtual port visible in GarageBand etc.
    let midi_out = MidiOutput::new("iron-concerto").unwrap();
    let mut conn = midi_out.create_virtual("iron-concerto").unwrap();
    let mut active_notes: Vec<u8> = vec![0u8; number_of_cpus];

    loop {
        sys.refresh_cpu_usage();

        let velocity = compute_velocity(sys.global_cpu_usage(), config.min_velocity);
        let beat_end = Instant::now() + beat;

        // Send Note On for all cores, recording when each note should end
        let mut note_ends: Vec<Instant> = Vec::with_capacity(number_of_cpus);
        for (i, cpu) in sys.cpus().iter().enumerate() {
            let note = compute_midi_note(cpu.cpu_usage(), &config.scale);
            conn.send(&[0x90 | i as u8, note, velocity]).unwrap();
            active_notes[i] = note;
            note_ends.push(
                Instant::now() + compute_note_duration(cpu.cpu_usage(), config.sustain, beat),
            );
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
            sleep(Duration::from_millis(1));
        }

        // Ensure any notes still held at beat end are turned off
        for i in 0..number_of_cpus {
            if !notes_off[i] {
                conn.send(&[0x80 | i as u8, active_notes[i], 0]).unwrap();
            }
        }
    }
}

/// Maps global CPU usage to a MIDI velocity in the range `[min_velocity, 127]`.
/// The floor ensures notes remain audible even at idle CPU loads.
fn compute_velocity(global_cpu_usage: f32, min_velocity: f32) -> u8 {
    (min_velocity + (global_cpu_usage / 100.0) * (127.0 - min_velocity)) as u8
}

/// Maps a single core's CPU usage to a MIDI note number by selecting a scale degree.
/// 0% usage maps to the lowest note; 100% maps to the highest.
fn compute_midi_note(cpu_usage: f32, scale: &Scale) -> u8 {
    let notes = scale.notes();
    let index = ((cpu_usage / 100.0) * (notes.len() - 1) as f32).round() as usize;
    notes[index]
}

/// Computes how long a note should be held for a given core's CPU usage.
/// In default (staccato) mode, high CPU = short notes; `sustain` inverts this.
/// Duration is capped just under one beat to avoid overlap with the next cycle.
fn compute_note_duration(cpu_usage: f32, sustain: bool, beat: Duration) -> Duration {
    // sustain mode: high CPU = long; default: high CPU = short (staccato)
    let ratio = if sustain {
        cpu_usage / 100.0
    } else {
        1.0 - (cpu_usage / 100.0)
    };
    let max_ms = (beat.as_millis() as f32 * 0.96) as u64; // cap just under beat
    let min_ms = 50u64;
    Duration::from_millis(min_ms + (ratio * (max_ms - min_ms) as f32) as u64)
}
