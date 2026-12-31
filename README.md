# Cyclist-rs 🚴

**English** | [Italiano](README.it.md)

Open-source  indoor cycling simulator written in Rust. Ride real-world routes with synchronized video, control your smart trainer (slope simulation and ERG mode) over Bluetooth LE (FTMS) and ANT+ (FE-C), train with structured workouts and export your rides to TCX.

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)

> Status: **Linux** tested · **Windows** experimental (not yet tested) · macOS not supported.

![Cyclist-rs – riding a route with video](docs/screenshots/ride.png)

| Start | Routes | Devices |
|---|---|---|
| ![Start](docs/screenshots/intro.png) | ![Routes](docs/screenshots/routes.png) | ![Devices](docs/screenshots/devices.png) |

---

## Features

- **Routes with video**: GPX (or FIT) track plus video, bundled into a single `.rcx` file. The video playback follows your speed along the track.
- **Smart trainers**
  - Bluetooth LE: FTMS trainers, heart rate straps (HRS), cadence sensors (CSC)
  - ANT+: FE-C trainers, heart rate straps, cadence and speed/cadence sensors (Garmin/Dynastream USB sticks)
- **Slope simulation** with an adjustable *reality factor* (100% = real slope).
- **Virtual trainer**: ride without a smart trainer, setting the power by hand.
- **Structured workouts**
  - Built-in library: Recovery, Endurance, Sweet Spot, Threshold, VO2max, Sprints, Over-Under, Pyramid
  - Workout editor: steady blocks, ramps, repeated intervals
  - Zwift `.zwo` import and export
  - **ERG mode**: the trainer holds the target power (based on your FTP)
  - Live panel: target and actual power, zone, time left, next block, intensity
  - Ride on a route with video or on a flat road with no video
- **Ride screen**: live stats table, minimap (OpenStreetMap), slope preview, elevation profile.
- **TCX export**, compatible with Strava, Garmin Connect, TrainingPeaks and others.
- **User profile**: name, FTP and weight.
- Italian and English user interface.

---

## Installation

### Linux (Debian, Ubuntu, Mint, KDE Neon…)

Download the `.deb` package from the [Releases](https://github.com/TecnoMas-Engineering/cyclist-rs-indoor-bike-simulator-/releases) page and install it:

```bash
sudo apt install ./cyclist-rs_*_amd64.deb
```

`apt` also installs everything the program needs: `ffmpeg`, `bluez`, the graphics libraries and (as a recommended package) `gpsbabel`.

The package also installs a **udev rule**, so the ANT+ stick works without root. After installing, unplug the stick and plug it back in.

Start **Cyclist-rs** from the applications menu, or from the terminal with `cyclist-rs`.

### Windows (experimental)

Download `Cyclist-rs-<version>-setup.exe` from the [Releases](https://github.com/TecnoMas-Engineering/cyclist-rs-indoor-bike-simulator-/releases) page and run it.

The installer already includes `ffmpeg`, `ffprobe` and `gpsbabel`, so you do not need to install anything else.

**ANT+ stick**: the program talks to the stick through libusb, which needs the **WinUSB** driver.
- During installation, plug the stick in and tick **"Install the WinUSB driver for the ANT+ stick"**. You can also do this later with [Zadig](https://zadig.akeo.ie/).
- ⚠️ WinUSB replaces the Garmin driver, so other programs that use the Garmin driver will no longer see the stick.

Bluetooth needs no extra driver.

---

## Usage

### 1. Devices

On the **Devices** screen, click a tile (Control, Heart rate, Cadence) to search for sensors.
- The **ANT+** and **BLE** switches at the bottom left turn each radio on or off.
- Chosen devices are remembered and reconnected at the next start.

### 2. Routes

On the **Routes** screen, click a route and choose:
- the **starting point** (km);
- the **reality factor**: how much of the real slope the trainer reproduces (100% = real slope).

Then press **Start**.

Badges on the route cards:

| Badge | Meaning |
|---|---|
| `FREE` | free route |
| `€` | paid route (with price, if available) |
| `video` | the route has a video |
| `rcx` | the route is an `.rcx` file |
| 💾 On disk / ☁ To download | the file is on your disk / available on the server (coming soon) |

### 3. Workouts

On the **Workouts** screen, pick a workout from the library or create your own with **+ New workout**.

In the detail window:
- choose a **route**, or **None** to ride on a flat road with no video;
- then press **Start**.

How power is controlled:
- **With a smart trainer**: ERG mode, the trainer sets the resistance to hold the target power.
- **Without a smart trainer**: the virtual trainer rides at the workout power.

Watt values are computed from the **FTP** in the user profile, so set it on the **User** screen first.

### Keys during a ride

| Key | Action |
|---|---|
| `P` / `Esc` | pause / pause menu |
| `M` | show or hide the minimap |
| `S` | show or hide the slope preview |
| `E` | show or hide the elevation profile |
| `H` | show or hide all overlays |
| `F` | full screen |
| `↑` / `↓` | virtual trainer: power ±10 W (`Shift`: ±50 W) |
| `↑` / `↓` | workout: intensity ±5% (`Shift`: ±1%) |
| `N` | workout: skip to the next block |

From the pause menu you can export the ride to **TCX**.

---

## Creating a route (`.rcx`)

1. On **Routes**, use the **"Create my routes"** card and choose **GPX** or **FIT**.
2. Select the track file, then the video (`mp4`, `mkv`, `webm`, `mov`, `avi`).
3. If the video covers only part of the track, set where it **starts** and **ends** (km).

FIT files are converted to GPX with `gpsbabel`.

### `.rcx` format

An `.rcx` file is a ZIP archive that contains:

| File | Content |
|---|---|
| `route.gpx` | track with elevation |
| `video.<ext>` | video (stored uncompressed inside the ZIP) |
| `meta.json` | metadata |

Example `meta.json`:

```json
{
  "format_version": 1,
  "name": "Passo Pordoi",
  "video_file": "video.mp4",
  "video_start_km": 0.0,
  "video_end_km": null,
  "free": true,
  "price": null
}
```

### Custom workouts

Your workouts are saved as JSON files, so you can back them up or share them. You can also exchange them with Zwift through `.zwo` files.

---

## Data folders

| | Linux | Windows |
|---|---|---|
| Configuration and profile | `~/.local/share/cyclist-rs/` | `%APPDATA%\cyclist-rs\` |
| Your routes | `~/.local/share/cyclist-rs/routes/` | `%APPDATA%\cyclist-rs\routes\` |
| Your workouts | `~/.local/share/cyclist-rs/workouts/` | `%APPDATA%\cyclist-rs\workouts\` |
| Bundled routes (read-only) | `/usr/share/cyclist-rs/routes/` | `<install folder>\routes\` |

On Linux, `XDG_DATA_HOME` is respected if set.

---

## Building from source

You need Rust (stable) installed with [rustup](https://rustup.rs).

### Linux

```bash
# build dependencies
sudo apt install build-essential pkg-config libdbus-1-dev libusb-1.0-0-dev libudev-dev
# runtime dependencies
sudo apt install ffmpeg gpsbabel bluez

git clone https://github.com/TecnoMas-Engineering/cyclist-rs-indoor-bike-simulator-.git
cd cyclist-rs-indoor-bike-simulator-
cargo run --release
```

To build the `.deb` package:

```bash
cargo install cargo-deb
cargo deb        # -> target/debian/cyclist-rs_<version>_amd64.deb
```

Any `.rcx` files placed in `packaging/routes/` are included in the package.

### Windows

1. Install Rust (MSVC toolchain) and **Build Tools for Visual Studio** with the C++ workload. The C++ tools are needed to compile libusb.
2. Build:

   ```powershell
   cargo build --release --target x86_64-pc-windows-msvc
   ```

3. To run the program, `ffmpeg.exe` and `ffprobe.exe` must be next to `cyclist-rs.exe` or in your `PATH`. `gpsbabel.exe` is only needed to import FIT files.

To build the installer with [Inno Setup 6](https://jrsoftware.org/isinfo.php), first fill in `packaging\windows\deps\`:

| File | Source |
|---|---|
| `ffmpeg.exe`, `ffprobe.exe` | an "essentials" build (gyan.dev or BtbN) |
| `gpsbabel\…` | the contents of the GPSBabel for Windows install folder |
| `wdi-simple.exe` | from the libwdi releases |

Then run:

```powershell
ISCC packaging\windows\cyclist-rs.iss   # -> target\installer\Cyclist-rs-<version>-setup.exe
```

See also [`LEGGIMI-pacchetti.md`](LEGGIMI-pacchetti.md) (Italian).

---

## Troubleshooting

- **ANT+ stick not found (Linux)**
  - Check that the package's udev rule is installed (`/usr/lib/udev/rules.d/99-cyclist-ant.rules`).
  - Then unplug the stick and plug it back in.
  - If you built from source, copy the rule from `packaging/linux/` and run `sudo udevadm control --reload-rules`.
- **ANT+ stick not found (Windows)**: install the WinUSB driver (see *Installation*).
- **Bluetooth not available (Linux)**: check that the service is running with `systemctl status bluetooth`.
- **The video does not start**: check that `ffmpeg` and `ffprobe` are installed (`ffmpeg -version`).
- **FIT import fails**: install `gpsbabel`.

---

## Supported hardware

| Type | Bluetooth LE | ANT+ |
|---|---|---|
| Smart trainer | FTMS (Indoor Bike Data + Control Point) | FE-C |
| Heart rate strap | Heart Rate Service | HRM |
| Cadence sensor | CSC | Bike Cadence, Speed & Cadence |
| USB stick | – | Garmin/Dynastream `0fcf:1008`, `0fcf:1009` |

---

## License

Cyclist-rs is free software: you can redistribute it and/or modify it under the terms of the **GNU General Public License** as published by the Free Software Foundation, either **version 3** of the License, or (at your option) any later version.

This program is distributed in the hope that it will be useful, but **WITHOUT ANY WARRANTY**; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the [LICENSE](LICENSE) file for details.

SPDX: `GPL-3.0-or-later` · Copyright © 2026 Riccardo Masiero – TecnoMas Engineering

The Windows installer also bundles third-party programs, each under its own license: FFmpeg (LGPL/GPL), GPSBabel (GPL-2.0) and libwdi (LGPL-3.0). Their source code is available from their official websites.

## Author

**Riccardo Masiero** – TecnoMas Engineering® – tecnomas.engineering@gmail.com
