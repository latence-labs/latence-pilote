# latence-pilote

**Modern, portable, scriptable open-source Windows kernel DPC/ISR latency profiler in pure Rust** — built by **Latence Labs** (France).

A transparent, zero-installer alternative to LatencyMon: single portable `.exe` (~1.6 MiB), native CLI (`--json`, `--csv`, `--md`, CI exit codes), zero-allocation per-driver percentiles (`p50 / p95 / p99 / p99.9 / max`), explicit ETW capture integrity (`EventsLost` / `BuffersLost`), and a low-overhead interactive terminal UI.

> *Version française ci-dessous ([Français](#français)).*

---

## Why `latence-pilote`?

| Capability | Legacy Win32 monitors | `latence-pilote` |
| :--- | :--- | :--- |
| **Source & trust** | Closed-source installer | 100% open-source Rust (`MIT OR Apache-2.0`), single portable `.exe` (~1.6 MiB) + SHA-256 checksums |
| **Automation & CI** | GUI only | Native CLI (`--duration`, `--json`, `--csv`, `--md`, `--fail-over-us` exit code `2`) |
| **Statistical depth** | Peak + total only | Per-driver & global `p50 / p95 / p99 / p99.9 / max`, `% CPU`, 1-2-5-10 log histogram, 512-entry spike log with CPU core |
| **Measurement integrity** | Opaque | Reports `EventsLost`, `BuffersLost`, `BuffersWritten`, OS timer resolution (`NtQueryTimerResolution`), and its own CPU/RAM overhead; forbids an `OK` verdict when ETW drops events |
| **Shareable diagnostics** | Raw copy-paste | Self-contained Markdown & JSON reports (CPU, Windows build, Power Plan, Timer Resolution, VBS/HVCI, top culprits — never includes hostname or username) |
| **Interactive mode** | Fixed Win32 dialog | Instrument-grade TUI (`ratatui` + `crossterm`, 4 Hz default / 5 s `--quiet` mode, dark/light themes, `NO_COLOR`, `--ascii`, EN/FR, AZERTY support) |

---

## Quick Start

> **Requires Windows 10/11 with Administrator privileges** to open a kernel ETW System Logger session (`EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_SYSTEM_LOGGER_MODE`).
> Running without admin rights in interactive mode shows a clear explanation and offers one-key UAC relaunch (`Enter`).

### Interactive TUI (default in a terminal)

```powershell
# Continuous live capture (dark theme, auto-detected EN/FR)
.\latence-pilote.exe

# Low-overhead mode (5-second refresh to minimize terminal GPU/CPU impact)
.\latence-pilote.exe --quiet

# Light theme, ASCII-only glyphs, or explicit language
.\latence-pilote.exe --theme light --lang en
.\latence-pilote.exe --ascii --color never
```

### Headless CLI & Automation

```powershell
# 30-second capture with text summary
.\latence-pilote.exe --duration 30

# Machine-readable JSON or CSV export
.\latence-pilote.exe --duration 60 --json --out report.json
.\latence-pilote.exe --duration 30 --csv --out drivers.csv

# Shareable Markdown report (EN or FR)
.\latence-pilote.exe --duration 30 --md --lang en --out report.md

# CI / regression gate: exit code 2 if peak DPC/ISR exceeds 1000 us
.\latence-pilote.exe --duration 30 --fail-over-us 1000 --json

# Read-only host context without starting an ETW session (no admin required)
.\latence-pilote.exe --sysinfo

# Reproducible self-benchmark (tool CPU/RAM overhead + ETW capture integrity)
.\latence-pilote.exe --bench --duration 30
```

### Exit Codes

| Code | Meaning |
| :---: | :--- |
| `0` | Success (within `--fail-over-us` threshold, if set) |
| `1` | Runtime, argument, permission, or ETW session error |
| `2` | Peak DPC or ISR latency exceeded `--fail-over-us` |

---

## Interactive TUI Controls

Four views designed as a clean measurement instrument (no borders, no emojis, live log-scale DPC/ISR sparklines, and a per-driver `profile` boxplot `═──┤` showing `p50..p99` core vs tail to `max`):

| Key | Action |
| :--- | :--- |
| `1`–`4` (`& é " '` on AZERTY) / `Tab` | Switch views: **Live**, **Distribution**, **Spikes**, **System** |
| `Space` | Freeze / resume display (ETW capture keeps running continuously) |
| `↑` `↓` `PgUp` `PgDn` `Home` `End` | Select driver (selection tracks driver name, not row index) |
| `←` `→` then `s` | Change sort column and toggle ascending / descending |
| `/` or `f` | Filter drivers by filename, label, or category (`Esc` clears) |
| `m` | Toggle DPC / ISR series |
| `g` | In Distribution view: toggle selected driver vs global distribution |
| `r` (then `r` / `Enter`) | Live `reset_stats()` without restarting the ETW session |
| `e` | Export both JSON and Markdown snapshots (`latence-pilote_<timestamp>.{json,md}`) |
| `y` | Copy shareable Markdown report to clipboard |
| `l` | Toggle EN / FR live (applies to UI and subsequent exports) |
| `z` | Toggle quiet mode (5 s redraw interval) |
| `n` | Start a new capture |
| `?` / `h` / `F1` | Built-in help & legend |
| `q` / `Ctrl+C` | Clean exit and immediate ETW session teardown |

---

## Measured Footprint & Benchmarks

Full protocol, load sweeps, ETW buffer sensitivity results, and caveats are published in [BENCHMARKS.md](BENCHMARKS.md).

Summary on `Intel Core i9-10850K` (10C/20T), `Windows 11 Pro 26H2 (build 26300.9457)`, headless release binary (`1.56 MiB`):
- **Self-overhead (15 s idle, 10,179 events/s):** `0.40%` of one logical core (`~0.02%` total CPU), `4.62 MiB` avg / `4.80 MiB` max private RAM.
- **ETW integrity (default 64 KiB × 8..64 buffers):** `0` events lost, `0` buffers lost.
- **Why percentiles matter:** on the same 15 s idle run, `p50 = 2.75 us`, `p99 = 61.38 us`, `p99.9 = 98.88 us`, while `max = 469.50 us` (7.6× `p99`).

---

## Architecture & Building from Source

`latence-pilote` is built on [`latence-labs/etw-dpc`](https://github.com/latence-labs/etw-dpc) (`v0.2.1`) and keeps its core strictly decoupled from the interactive UI:

```text
src/
├── main.rs      # Entry point, mode dispatch, exit codes
├── cli.rs       # Argument parsing & validation (clap)
├── model.rs     # Immutable LiveFrame, SystemContext, Engine trait
├── runner.rs    # DpcTracer lifecycle, CTRL_C/CTRL_CLOSE cleanup, live reset
├── sysinfo.rs   # Read-only Windows diagnostics (CPU, build, power plan, timer res, VBS/HVCI, overhead)
├── report.rs    # Deterministic JSON, CSV, and bilingual Markdown exporters
├── bench.rs     # Reproducible self-benchmark (--bench)
└── ui/          # Ratatui interactive TUI (pure state machine + views + TestBackend tests)
```

```powershell
# Build release binary
cargo build --release

# Run cross-platform unit & TUI snapshot tests (no admin required)
cargo test
```

---

## Français

**`latence-pilote`** est un outil open-source moderne, portable et scriptable en Rust pur pour mesurer et diagnostiquer la latence noyau Windows (**DPC / ISR**), développé par **Latence Labs** (France).

### Points clés
- **Confiance & légèreté :** 100 % open-source (`MIT OR Apache-2.0`), un seul `.exe` portable (~1,6 Mo), sans installeur, aucune modification des réglages Windows (lecture seule stricte).
- **Statistiques complètes :** `p50 / p95 / p99 / p99.9 / max` par pilote et au global (histogrammes logarithmiques zéro-allocation dans `etw-dpc`), `% CPU`, distribution 1-2-5-10 et journal des 512 derniers pics avec numéro de cœur CPU.
- **Intégrité transparente :** expose `EventsLost`, `BuffersLost`, `BuffersWritten`, la résolution du timer OS (`NtQueryTimerResolution`) et sa propre empreinte CPU/RAM. Si ETW perd des événements, le verdict `OK` est remplacé par `PARTIEL`.
- **Mode CLI & CI :** `--duration`, `--json`, `--csv`, `--md`, `--bench`, `--sysinfo`, et `--fail-over-us` (code de sortie `2` en cas de dépassement).
- **Interface interactive sobre :** TUI `ratatui` pensée comme un instrument de mesure (4 vues, rafraîchissement 4 Hz ou 5 s en mode sobre `--quiet`, prise en charge native de l'AZERTY `& é " '`, bascule EN/FR en direct avec `l`).

Voir [BENCHMARKS.md](BENCHMARKS.md) pour le protocole complet et les résultats mesurés.

---

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
