# Cyclist-rs 🚴

[English](README.md) | **Italiano**

Simulatore di ciclismo indoor open source scritto in Rust. Pedala su percorsi reali con il video sincronizzato, controlla il rullo interattivo (simulazione della pendenza e modalità ERG) via Bluetooth LE (FTMS) e ANT+ (FE-C), allenati con allenamenti strutturati ed esporta le uscite in TCX.

[![Licenza: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)

> Stato: **Linux** provato · **Windows** sperimentale (non ancora provato) · macOS non supportato.

![Cyclist-rs – pedalata su un percorso con video](docs/screenshots/ride.png)

| Avvio | Percorsi | Dispositivi |
|---|---|---|
| ![Avvio](docs/screenshots/intro.png) | ![Percorsi](docs/screenshots/routes.png) | ![Dispositivi](docs/screenshots/devices.png) |

---

## Funzionalità

- **Percorsi con video**: traccia GPX (o FIT) più video, uniti in un solo file `.rcx`. Il video scorre alla velocità con cui avanzi lungo la traccia.
- **Rulli interattivi**
  - Bluetooth LE: rulli FTMS, fasce cardio (HRS), sensori di cadenza (CSC)
  - ANT+: rulli FE-C, fasce cardio, sensori di cadenza e velocità/cadenza (chiavette USB Garmin/Dynastream)
- **Simulazione della pendenza** con *fattore realtà* regolabile (100% = pendenza reale).
- **Rullo virtuale**: si pedala anche senza rullo interattivo, impostando la potenza a mano.
- **Allenamenti strutturati**
  - Libreria inclusa: Recovery, Endurance, Sweet Spot, Threshold, VO2max, Sprint, Over-Under, Pyramid
  - Editor degli allenamenti: blocchi costanti, rampe, ripetute
  - Import ed export dei file Zwift `.zwo`
  - **Modalità ERG**: il rullo tiene la potenza obiettivo (calcolata sull'FTP)
  - Pannello durante la pedalata: potenza obiettivo e reale, zona, tempo rimanente, blocco successivo, intensità
  - Allenamento su un percorso con video oppure in pianura senza video
- **Schermata di pedalata**: tabella dei dati in tempo reale, minimappa (OpenStreetMap), anteprima della pendenza, profilo altimetrico.
- **Esportazione TCX**, compatibile con Strava, Garmin Connect, TrainingPeaks e altri.
- **Profilo utente**: nome, FTP e peso.
- Interfaccia in italiano e in inglese.

---

## Installazione

### Linux (Debian, Ubuntu, Mint, KDE Neon…)

Scarica il pacchetto `.deb` dalla pagina [Releases](https://github.com/TecnoMas-Engineering/cyclist-rs-indoor-bike-simulator-/releases) e installalo:

```bash
sudo apt install ./cyclist-rs_*_amd64.deb
```

`apt` installa anche tutto quello che serve al programma: `ffmpeg`, `bluez`, le librerie grafiche e (come pacchetto consigliato) `gpsbabel`.

Il pacchetto installa anche una **regola udev**, così la chiavetta ANT+ funziona senza root. Dopo l'installazione scollega la chiavetta e ricollegala.

Avvia **Cyclist-rs** dal menu delle applicazioni, oppure dal terminale con `cyclist-rs`.

### Windows (sperimentale)

Scarica `Cyclist-rs-<versione>-setup.exe` dalla pagina [Releases](https://github.com/TecnoMas-Engineering/cyclist-rs-indoor-bike-simulator-/releases) ed eseguilo.

L'installer contiene già `ffmpeg`, `ffprobe` e `gpsbabel`, quindi non devi installare nient'altro.

**Chiavetta ANT+**: il programma comunica con la chiavetta tramite libusb, che ha bisogno del driver **WinUSB**.
- Durante l'installazione collega la chiavetta e spunta **"Installa il driver WinUSB per la chiavetta ANT+"**. Puoi farlo anche più tardi con [Zadig](https://zadig.akeo.ie/).
- ⚠️ WinUSB sostituisce il driver Garmin: gli altri programmi che usano il driver Garmin non vedranno più la chiavetta.

Il Bluetooth non ha bisogno di driver aggiuntivi.

---

## Utilizzo

### 1. Dispositivi

Nella schermata **Dispositivi** clicca su un riquadro (Controllo, Cardio, Cadenza) per cercare i sensori.
- Gli interruttori **ANT+** e **BLE** in basso a sinistra attivano o disattivano ciascuna radio.
- I dispositivi scelti vengono ricordati e ricollegati all'avvio successivo.

### 2. Percorsi

Nella schermata **Percorsi** clicca su un percorso e scegli:
- il **punto di partenza** (km);
- il **fattore realtà**: quanta parte della pendenza reale riproduce il rullo (100% = pendenza reale).

Poi premi **Start**.

Etichette sui riquadri dei percorsi:

| Etichetta | Significato |
|---|---|
| `FREE` | percorso gratuito |
| `€` | percorso a pagamento (con il prezzo, se indicato) |
| `video` | il percorso ha un video |
| `rcx` | il percorso è un file `.rcx` |
| 💾 Su disco / ☁ Da scaricare | il file è sul tuo disco / è disponibile sul server (in arrivo) |

### 3. Allenamenti

Nella schermata **Allenamenti** scegli un allenamento dalla libreria oppure creane uno con **+ Nuovo workout**.

Nella finestra di dettaglio:
- scegli un **percorso**, oppure **Nessuno** per pedalare in pianura senza video;
- poi premi **Start**.

Come viene controllata la potenza:
- **Con il rullo interattivo**: modalità ERG, il rullo regola la resistenza per tenere la potenza obiettivo.
- **Senza rullo interattivo**: il rullo virtuale pedala alla potenza dell'allenamento.

I watt sono calcolati sull'**FTP** del profilo utente, quindi impostalo prima nella schermata **User**.

### Tasti durante la pedalata

| Tasto | Azione |
|---|---|
| `P` / `Esc` | pausa / menu di pausa |
| `M` | mostra o nasconde la minimappa |
| `S` | mostra o nasconde l'anteprima della pendenza |
| `E` | mostra o nasconde il profilo altimetrico |
| `H` | mostra o nasconde tutte le sovrapposizioni |
| `F` | schermo intero |
| `↑` / `↓` | rullo virtuale: potenza ±10 W (`Maiusc`: ±50 W) |
| `↑` / `↓` | allenamento: intensità ±5% (`Maiusc`: ±1%) |
| `N` | allenamento: passa al blocco successivo |

Dal menu di pausa puoi esportare la pedalata in **TCX**.

---

## Creare un percorso (`.rcx`)

1. In **Percorsi** usa la scheda **"Crea i miei percorsi"** e scegli **GPX** o **FIT**.
2. Seleziona il file della traccia, poi il video (`mp4`, `mkv`, `webm`, `mov`, `avi`).
3. Se il video copre solo una parte della traccia, indica dove **inizia** e dove **finisce** (km).

I file FIT vengono convertiti in GPX con `gpsbabel`.

### Formato `.rcx`

Un file `.rcx` è un archivio ZIP che contiene:

| File | Contenuto |
|---|---|
| `route.gpx` | traccia con quota |
| `video.<ext>` | video (salvato senza compressione nello ZIP) |
| `meta.json` | metadati |

Esempio di `meta.json`:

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

### Allenamenti personali

I tuoi allenamenti vengono salvati come file JSON, quindi puoi copiarli come backup o condividerli. Puoi anche scambiarli con Zwift tramite i file `.zwo`.

---

## Cartelle dei dati

| | Linux | Windows |
|---|---|---|
| Configurazione e profilo | `~/.local/share/cyclist-rs/` | `%APPDATA%\cyclist-rs\` |
| I tuoi percorsi | `~/.local/share/cyclist-rs/routes/` | `%APPDATA%\cyclist-rs\routes\` |
| I tuoi allenamenti | `~/.local/share/cyclist-rs/workouts/` | `%APPDATA%\cyclist-rs\workouts\` |
| Percorsi inclusi (sola lettura) | `/usr/share/cyclist-rs/routes/` | `<cartella di installazione>\routes\` |

Su Linux, se è impostata, viene usata la variabile `XDG_DATA_HOME`.

---

## Compilare dai sorgenti

Ti serve Rust (stable), installato con [rustup](https://rustup.rs).

### Linux

```bash
# dipendenze per la compilazione
sudo apt install build-essential pkg-config libdbus-1-dev libusb-1.0-0-dev libudev-dev
# dipendenze per l'esecuzione
sudo apt install ffmpeg gpsbabel bluez

git clone https://github.com/TecnoMas-Engineering/cyclist-rs-indoor-bike-simulator-.git
cd cyclist-rs-indoor-bike-simulator-
cargo run --release
```

Per creare il pacchetto `.deb`:

```bash
cargo install cargo-deb
cargo deb        # -> target/debian/cyclist-rs_<versione>_amd64.deb
```

I file `.rcx` messi in `packaging/routes/` vengono inclusi nel pacchetto.

### Windows

1. Installa Rust (toolchain MSVC) e **Build Tools for Visual Studio** con il carico di lavoro C++. Gli strumenti C++ servono a compilare libusb.
2. Compila:

   ```powershell
   cargo build --release --target x86_64-pc-windows-msvc
   ```

3. Per avviare il programma, `ffmpeg.exe` e `ffprobe.exe` devono stare accanto a `cyclist-rs.exe` oppure nel `PATH`. `gpsbabel.exe` serve solo per importare i file FIT.

Per creare l'installer con [Inno Setup 6](https://jrsoftware.org/isinfo.php), prepara prima la cartella `packaging\windows\deps\`:

| File | Da dove |
|---|---|
| `ffmpeg.exe`, `ffprobe.exe` | una build "essentials" (gyan.dev o BtbN) |
| `gpsbabel\…` | il contenuto della cartella di installazione di GPSBabel per Windows |
| `wdi-simple.exe` | dalle release di libwdi |

Poi esegui:

```powershell
ISCC packaging\windows\cyclist-rs.iss   # -> target\installer\Cyclist-rs-<versione>-setup.exe
```

Vedi anche [`LEGGIMI-pacchetti.md`](LEGGIMI-pacchetti.md).

---

## Risoluzione dei problemi

- **Chiavetta ANT+ non trovata (Linux)**
  - Controlla che la regola udev del pacchetto sia installata (`/usr/lib/udev/rules.d/99-cyclist-ant.rules`).
  - Poi scollega la chiavetta e ricollegala.
  - Se hai compilato dai sorgenti, copia la regola da `packaging/linux/` ed esegui `sudo udevadm control --reload-rules`.
- **Chiavetta ANT+ non trovata (Windows)**: installa il driver WinUSB (vedi *Installazione*).
- **Bluetooth non disponibile (Linux)**: controlla che il servizio sia attivo con `systemctl status bluetooth`.
- **Il video non parte**: controlla che `ffmpeg` e `ffprobe` siano installati (`ffmpeg -version`).
- **L'import dei FIT non funziona**: installa `gpsbabel`.

---

## Hardware supportato

| Tipo | Bluetooth LE | ANT+ |
|---|---|---|
| Rullo interattivo | FTMS (Indoor Bike Data + Control Point) | FE-C |
| Fascia cardio | Heart Rate Service | HRM |
| Sensore di cadenza | CSC | Bike Cadence, Speed & Cadence |
| Chiavetta USB | – | Garmin/Dynastream `0fcf:1008`, `0fcf:1009` |

---

## Licenza

Cyclist-rs è software libero: puoi ridistribuirlo e/o modificarlo secondo i termini della **GNU General Public License** pubblicata dalla Free Software Foundation, nella **versione 3** della licenza o (a tua scelta) in una qualsiasi versione successiva.

Il programma è distribuito nella speranza che sia utile, ma **SENZA ALCUNA GARANZIA**, nemmeno la garanzia implicita di COMMERCIABILITÀ o di IDONEITÀ PER UN PARTICOLARE SCOPO. Il testo completo della licenza (in inglese, l'unico con valore legale) è nel file [LICENSE](LICENSE).

SPDX: `GPL-3.0-or-later` · Copyright © 2026 Riccardo Masiero – TecnoMas Engineering

L'installer per Windows include anche programmi di terze parti, ciascuno con la propria licenza: FFmpeg (LGPL/GPL), GPSBabel (GPL-2.0) e libwdi (LGPL-3.0). Il loro codice sorgente è disponibile sui siti ufficiali.

## Autore

**Riccardo Masiero** – TecnoMas Engineering® – tecnomas.engineering@gmail.com
