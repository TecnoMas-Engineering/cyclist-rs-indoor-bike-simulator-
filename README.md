# Creare i pacchetti di Cyclist-rs

## File da mettere nel progetto

    Cargo.toml                         <- aggiungi in fondo il contenuto di Cargo-aggiunte.toml
    .cargo/config.toml
    src/main.rs  src/store.rs  src/video.rs
    assets/icon.png                    <- icona 256x256 (da creare)
    assets/icon.ico                    <- icona Windows (da creare)
    packaging/linux/99-cyclist-ant.rules
    packaging/linux/rustcyclist.desktop
    packaging/linux/postinst
    packaging/linux/postrm
    packaging/windows/rustcyclist.iss
    packaging/windows/deps/            <- programmi esterni per Windows (sotto)

## Linux (.deb)

    cargo install cargo-deb
    cargo deb
    # -> target/debian/rustcyclist_0.5.0-1_amd64.deb
    sudo apt install ./target/debian/rustcyclist_*.deb

`apt` installa da solo ffmpeg, bluez, le librerie e (consigliato) gpsbabel.
La regola udev da' accesso alla chiavetta ANT+ senza root: dopo l'installazione
scollega e ricollega la chiavetta.

## Windows (.exe di installazione)

1. Compila su Windows (consigliato):

       cargo build --release --target x86_64-pc-windows-msvc

   Serve "Build Tools for Visual Studio" (C++) per compilare libusb.

2. Prepara `packaging\windows\deps\`:

       deps\ffmpeg.exe, deps\ffprobe.exe    (build "essentials" di gyan.dev o BtbN)
       deps\gpsbabel\...                    (contenuto della cartella di installazione
                                             di GPSBabel per Windows: gpsbabel.exe + DLL Qt)
       deps\wdi-simple.exe                  (dalle release di libwdi)

3. Crea l'installer con Inno Setup 6:

       ISCC packaging\windows\rustcyclist.iss
       # -> target\installer\Cyclist-rs-0.5.0-setup.exe

Il programma cerca ffmpeg, ffprobe e gpsbabel accanto al proprio .exe
(o in una sottocartella con lo stesso nome), poi nel PATH.

### Chiavetta ANT+ su Windows
libusb richiede il driver WinUSB. Spunta l'opzione "Installa il driver WinUSB"
nell'installer con la chiavetta collegata, oppure usa Zadig.
Attenzione: sostituisce il driver Garmin, quindi altri programmi che usano il
driver Garmin non vedranno piu' la chiavetta.

### Note
- Dati e configurazione su Windows: %APPDATA%\cyclist-rs
- In release non si apre la console; in debug si', per vedere i messaggi.
