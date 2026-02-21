# iron-concerto

I'm no musician, but maybe our computers are..

Oh! -- and I barely know Rust, but I wanted to try building something fun with it. So here we are: a CPU sonification tool that turns your machine's activity into music.

Connect it to GarageBand, Ableton, or any DAW and let your machine compose in real time.

## Requirements

- Rust (stable)
- macOS (uses CoreMIDI virtual ports via `midir`)
- A MIDI-capable app to receive output (GarageBand, Ableton, etc.)

## Build

```bash
cargo build --release
```

## Usage

```bash
cargo run -- [OPTIONS]
```

### Options

| Flag | Default | Description |
|------|---------|-------------|
| `-b, --beat-ms <ms>` | `200` | Sysinfo refresh interval and note timing base |
| `-s, --scale <scale>` | `pentatonic` | Musical scale: `pentatonic`, `major`, `minor` |
| `--sustain` | off | Invert duration mapping (high CPU = long notes) |
| `--min-velocity <v>` | `50` | Minimum MIDI velocity (loudness floor at idle) |

### Examples

```bash
# Default: pentatonic, 200ms beat, staccato on high load
cargo run

# Slower, minor scale
cargo run -- --beat-ms 400 --scale minor

# Sustained mode — busy cores hold notes longer
cargo run -- --sustain --scale major
```

## How It Works

| Parameter | Source |
|-----------|--------|
| Pitch | CPU usage per core → scale degree |
| Note duration | CPU usage per core (inverted by default: high CPU = short) |
| Velocity (loudness) | Global CPU average — busier system plays louder |

Each CPU core maps to its own MIDI channel, up to 16 (the MIDI channel limit). Notes are generated independently per core using a polling loop with 1ms resolution.

### Connecting to GarageBand

1. Open GarageBand and create a new Software Instrument track
2. Set the MIDI input to **iron-concerto**
3. Run `cargo run` — notes will appear immediately

## Dependencies

- [`midir`](https://crates.io/crates/midir) — MIDI output via CoreMIDI virtual port
- [`sysinfo`](https://crates.io/crates/sysinfo) — CPU and memory metrics
- [`clap`](https://crates.io/crates/clap) — CLI argument parsing
