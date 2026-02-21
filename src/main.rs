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
}

#[derive(Clone, ValueEnum)]
enum Scale {
    Pentatonic,
    Major,
    Minor,
}

impl Scale {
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
        sys.refresh_memory();

        let memory_pressure = compute_memory_pressure(&sys);
        // Velocity 1–127; velocity 0 on a Note On is treated as Note Off in MIDI
        let velocity = ((memory_pressure * 127.0) as u8).max(1);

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

fn compute_midi_note(cpu_usage: f32, scale: &Scale) -> u8 {
    let notes = scale.notes();
    let index = ((cpu_usage / 100.0) * (notes.len() - 1) as f32).round() as usize;
    notes[index]
}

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

fn compute_memory_pressure(sys: &System) -> f32 {
    sys.used_memory() as f32 / sys.total_memory() as f32
}
