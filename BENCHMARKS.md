# Benchmarks & Methodology — `latence-pilote`

This document publishes reproducible measurements of `latence-pilote` `v0.1.0` (`etw-dpc` `v0.2.1`) following a lab-style protocol: hypotheses stated up front, exact commands, raw measured values, and explicit negative/nuanced results.

---

## 1. Test Environment

- **CPU:** Intel Core i9-10850K (10 physical cores / 20 logical threads)
- **OS:** Windows 11 Pro 26H2 (build 26300.9457)
- **HVCI (Memory Integrity):** Disabled (`NtQuerySystemInformation(103)`)
- **Binary:** `latence-pilote.exe` (`v0.1.0`, `x86_64-pc-windows-msvc`, `--release`, LTO thin, `panic = "unwind"`)
- **Binary size:** **1,633,280 bytes (1.56 MiB)** — single portable executable, no runtime DLLs beyond standard Windows system DLLs.
- **Measurement mode:** Headless `--bench` (no TUI redraw overhead, matching the reference-measurement rule).

---

## 2. Hypotheses

- **H1 (Footprint & self-overhead):** Headless `latence-pilote` stays below 1% of one logical core and under 8 MiB private RAM during continuous real-time ETW DPC/ISR capture.
- **H2 (Tail vs peak reliability):** Maximum latency alone (`max`) strongly overstates typical tail behavior compared to `p99` and `p99.9`, which distinguish isolated spikes from chronically slow drivers.
- **H3 (ETW buffer sizing & integrity):** Shrinking ETW buffers increases flush frequency and can expose silent `EventsLost` / `BuffersLost` unless queried via `ControlTraceW(EVENT_TRACE_CONTROL_QUERY)`.
- **H4 (Load sensitivity & comparison protocol):** Reproducible comparison across idle, disk I/O burst, and GPU/network workloads, including an open protocol for side-by-side comparison against LatencyMon.

---

## 3. Measured Results (`latence-pilote` v0.1.0)

### 3.1 Idle & Synthetic Disk I/O Burst + ETW Buffer Sweep

Commands executed:

```powershell
# Run 1: Idle baseline, default ETW buffers (64 KiB, min 8, max 64)
.\latence-pilote.exe --bench --duration 15 --buffer-kb 64 --min-buffers 8 --max-buffers 64

# Run 2: Continuous 4 MiB file write/read loop, default ETW buffers
.\latence-pilote.exe --bench --duration 12 --buffer-kb 64 --min-buffers 8 --max-buffers 64

# Run 3: Same 4 MiB file write/read loop, minimal requested ETW buffers (4 KiB, min 2, max 4)
.\latence-pilote.exe --bench --duration 12 --buffer-kb 4 --min-buffers 2 --max-buffers 4
```

| Metric | Run 1 — Idle (64 KiB) | Run 2 — Disk I/O (64 KiB) | Run 3 — Disk I/O (4 KiB) |
| :--- | ---: | ---: | ---: |
| Duration | 15.0 s | 12.0 s | 12.0 s |
| Total decoded events (DPC + ISR) | 152,687 | 42,089 | 81,818 |
| Event rate | 10,179.1 /s | 3,507.4 /s | 6,818.2 /s |
| **DPC p50** | **2.75 us** | **3.00 us** | **3.50 us** |
| **DPC p95** | **27.63 us** | **28.13 us** | **26.13 us** |
| **DPC p99** | **61.38 us** | **70.88 us** | **72.88 us** |
| **DPC p99.9** | **98.88 us** | **126.88 us** | **126.88 us** |
| **DPC max** | **469.50 us** | **401.70 us** | **496.60 us** |
| **ISR max** | 464.00 us | 304.70 us | 493.30 us |
| Ratio `max / p99` | **7.6×** | **5.7×** | **6.8×** |
| ETW `EventsLost` | 0 | 0 | 0 |
| ETW `BuffersLost` | 0 | 0 | 0 |
| ETW `BuffersWritten` | 353 | 240 | **883** |
| ETW `NumberOfBuffers` (actual OS pool) | 42 | 47 | **40** |
| **Tool CPU avg (% of 1 core)** | **0.40%** | **0.62%** | **0.75%** |
| Tool CPU peak (startup/flush sample) | 9.37% | 15.61% | 15.61% |
| **Tool Private RAM avg** | **4.62 MiB** | **4.52 MiB** | **2.49 MiB** |
| Tool Private RAM max | 4.80 MiB | 4.79 MiB | 3.10 MiB |
| Effective verdict | `ok` | `ok` | `ok` |

---

## 4. Analysis & Honest Findings

1. **H1 confirmed:** Average user-mode overhead stayed between **0.40% and 0.75% of a single logical core** (`~0.02–0.04%` of total 20-thread CPU capacity) and **2.49–4.62 MiB private RAM**, with a **1.56 MiB** portable binary.
   - *Caveat:* `SelfOverhead` measures the `latence-pilote` process via `GetProcessTimes` and `K32GetProcessMemoryInfo(PrivateUsage)`. It excludes kernel-side ETW session overhead and, in interactive TUI mode, terminal GPU rendering cost (mitigated by `--quiet` at 5 s refresh or headless `--json`).
2. **H2 strongly confirmed:** Across all three runs, `max` was **5.7× to 7.6× higher than `p99`** and **3.2× to 4.7× higher than `p99.9`**. Relying on `max` alone cannot separate a rare 450 us outlier from a driver consistently blocking for hundreds of microseconds.
3. **H3 nuanced (negative for loss under moderate load, positive for flush amplification):** Even when requesting `--buffer-kb 4 --min-buffers 2 --max-buffers 4`, Windows automatically clamped the System Logger buffer pool to **40 buffers** (`>= 2 × logical CPUs` on a 20-thread host), preventing `EventsLost` under this moderate I/O burst. However, shrinking buffers from 64 KiB to 4 KiB multiplied `BuffersWritten` by **3.7×** (`240 -> 883`) and raised user-mode CPU from `0.62%` to `0.75%`. On heavier interrupt storms (e.g. 8 kHz HID + high-PPS networking + saturating NVMe), exposing `EventsLost`/`BuffersLost` and downgrading `OK -> PARTIAL` ensures truncated traces are never reported as clean.

---

## 5. Reproducible Side-by-Side Protocol vs LatencyMon

LatencyMon was not installed on the test host during `v0.1.0` verification, so no unverified LatencyMon figures are reported here. To run a fair side-by-side comparison on any Windows 10/11 machine:

1. **Same duration (60 s), sequential runs (never simultaneously, to avoid sharing ETW System Logger overhead):**
   ```powershell
   # Headless reference run
   .\latence-pilote.exe --bench --duration 60 --out bench_headless.json

   # Interactive TUI overhead check (compare against headless)
   .\latence-pilote.exe --duration 60 --watch --quiet
   ```
2. **Three load states:**
   - **Idle:** desktop idle, browsers closed, 60 s.
   - **Disk + Network:** sustained file copy / `iperf3` transfer, 60 s.
   - **3D GPU:** windowed/fullscreen 3D workload, 60 s.
3. **Record identically for both tools:** binary/install footprint, private bytes (`PrivateUsage` / Task Manager Commit), average CPU %, observed `p99` / `p99.9` / `max` DPC & ISR, and ETW `EventsLost`.
