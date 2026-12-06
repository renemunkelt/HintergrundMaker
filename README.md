# HintergrundMaker

Minimalistisches Desktop-Tool für Windows und macOS (**Rust + Tauri v2**) für Event-Techniker, das helle Hintergrundbilder mit einer pixelgenauen schwarzen Abdunklungsebene versieht und sauber als `Main` (Original) und `Key` (abgedunkelt für weiße Liedtexte) verwaltet — inklusive direktem **Blackmagic ATEM Media-Pool-Upload**.

## Download

Fertige Builds gibt es unter **[Releases](https://github.com/SimonSimCity/HintergrundMaker/releases)**:

- **Windows:** `HintergrundMaker.exe`
- **macOS (Apple Silicon & Intel):** `HintergrundMaker-macOS.dmg` bzw. `.zip`

Builds entstehen automatisch per GitHub Actions (`.github/workflows/build.yml`) bei jedem Push auf `main`. Sobald die Version in `src-tauri/Cargo.toml` erhöht wird, erstellt der Workflow automatisch den Tag `v<Version>` und ein Release mit beiden Dateien.

## Erster Start: Sicherheitswarnung

Die Builds sind (noch) nicht mit einem Entwickler-Zertifikat signiert. Deshalb warnen macOS und Windows beim ersten Start einer heruntergeladenen Datei. Die App ist dadurch nicht unsicher — es fehlt nur der Herkunftsnachweis. Die Freigabe ist pro Rechner nur **einmal** nötig.

### macOS: „Apple konnte nicht überprüfen, ob „HintergrundMaker“ frei von Schadsoftware ist …“

1. App einmal öffnen und die Meldung mit **Fertig** schließen.
2. **Systemeinstellungen → Datenschutz & Sicherheit** öffnen und nach unten scrollen.
3. Bei „HintergrundMaker wurde blockiert …“ auf **Trotzdem öffnen** klicken und mit dem Passwort bzw. Touch ID bestätigen.

Ab macOS 15 (Sequoia) funktioniert der frühere Weg über *Rechtsklick → Öffnen* nicht mehr. Alternativ im Terminal:

```bash
xattr -dr com.apple.quarantine /Applications/HintergrundMaker.app
```

### Windows: „Der Computer wurde durch Windows geschützt“ (SmartScreen)

Auf **Weitere Informationen** klicken, dann **Trotzdem ausführen**.

## Windows: Direkt starten (Standalone-EXE)

Einfach **`HintergrundMaker.exe`** (~17 MB, inklusive der KI-Laufzeit für „Logos und Text entfernen“; das Modell selbst wird erst bei Bedarf geladen) doppelklicken — fertig.

- **Keine Installation nötig**, keine `.NET`-Runtime, keine VC++-Redistributable, keine Begleitdateien.
- Kann direkt auf beliebige Windows-10/11-Rechner kopiert und weitergegeben werden (nutzt die integrierte Windows-WebView2-Engine).
- Alle UI-Assets, Icons und Liedtext-Vorschau sind direkt in die `.exe` eingebettet.

## Funktionen

- **Side-by-Side Editor**: Links **Original (`Main`)**, rechts **Key (abgedunkelt)** mit realistischer weißer Liedtext-Vorschau (standardmäßig aktiv, jederzeit umschaltbar, wird nie exportiert).
- **Drag & Drop, Dateiauswahl & Zwischenablage (`Strg+V`)**: Unterstützt PNG, JPG, WebP, BMP, TIFF, GIF inkl. EXIF-Orientierung, ohne Quelldateien zu sperren.
- **Präziser Abdunklungs-Slider (`0–100 %`)**: Konfigurierbarer Standardwert, Schnell-Presets (`30 %`, `50 %`, `70 %`), Mausrad-Feinjustierung, Standard zurücksetzen/speichern.
- **Fullsize Live-Popup**: Eigenes Vorschaufenster mit Echtzeit-Synchronisation beim Schieben am Slider, Vollbild (`F11`/Doppelklick), Original-Vergleich (`Leertaste`), Liedtext-Toggle (`T`), „Immer im Vordergrund“ und Multi-Monitor-Wechsel.
- **Sauberer Export**: Optionaler Bildname oder automatische Nummerierung (`001`, `002`, …), 3 wählbare Ordnerstrukturen, verlustfreie 1:1-Kopie für `Main` bei Originalformat.
- **Bibliothek**: Übersicht aller exportierten Paare mit Suche, Sortierung, Klick-Wechsel zwischen `Key`/`Main`, **„Im Explorer“** (markiert Datei direkt), Live-Popup, erneutem Bearbeiten und minimalistischem Bestätigungsdialog beim Löschen.
- **Blackmagic ATEM Integration (UDP Port 9910)**:
  - **mDNS Auto-Discovery** (`_blackmagic._tcp.local.`) oder manuelle IP-Eingabe in den Einstellungen (`ATEM`-Tab) inkl. Verbindungstest.
  - Lädt `Main` und `Key` (Rec.709 10-bit YCbCr 4:2:2 + 12-bit Alpha, RLE-komprimiert) auf die nächsten **2 freien Slots** im Media Pool (überschreibt keine belegten Slots).
  - Option **„Direkt anwenden“**: Schaltet Media Player 1 auf `Main` und Media Player 2 auf `Key`.
- **Logos und Text entfernen (nur Key)**: Störende Logos, Schriftzüge oder Wasserzeichen im Editor mit einem Pinsel übermalen, eine lokale KI (LaMa) füllt die Stellen passend auf. `Main` bleibt immer das unveränderte Original. Siehe [Logos und Text entfernen](#logos-und-text-entfernen).
- **Heller & Dunkler Modus**: Minimalistisches Design mit 1-Klick-Theme-Wechsel (Standard: Hell).
- **Mehrsprachig (Deutsch · English · Norsk)**: Direkt in den Einstellungen umschaltbar und dauerhaft gespeichert — inklusive passendem Liedtext-Vorschaubild für jede Sprache.

## Logos und Text entfernen

Im Editor öffnet **Bereinigen** (in der unteren Leiste) eine große Bildansicht. Dort die störenden Stellen mit dem **Pinsel** übermalen (Größe per Regler oder `[` / `]`, Radierer `E`, Pinsel `B`, Rückgängig `Strg+Z` bzw. `⌘Z`) und auf **Entfernen** klicken. Die KI füllt die markierten Bereiche anhand der Umgebung auf.

- **Nur der Key wird bereinigt.** `Main` (Original) bleibt immer unverändert. Vorschau, Live-Fenster, Export und ATEM-Upload verwenden für den Key das bereinigte Bild.
- **Mehrfach nachbessern:** Nach dem Entfernen kann weiter gemalt und erneut entfernt werden. Mit **Original / Bereinigt** lässt sich vergleichen, **Zurücksetzen** stellt das Original wieder her.
- **Pixelgenau:** Nur die übermalten Pixel ändern sich (mit weichem Übergang am Rand). Alle anderen Pixel bleiben bitgenau erhalten, auch bei 4K-Bildern. Jeder markierte Bereich wird mit großzügigem Rand ausgeschnitten, auf 512 × 512 Pixel skaliert, von der KI gefüllt und wieder eingesetzt.
- Wer die Funktion nicht nutzt, merkt nichts davon: ohne Bereinigung verhält sich die App exakt wie vorher und lädt nichts herunter.

### Bilder bleiben auf dem Rechner

Die Bildverarbeitung läuft vollständig **lokal** (CPU, im Hintergrund, die Oberfläche bleibt bedienbar). Bilder und Masken verlassen den Rechner nie. Es gibt keine Telemetrie.

### KI-Modell: einmaliger Download

Das Modell ist nicht in der App enthalten. Beim ersten Klick auf **Entfernen** fragt die App, ob es einmalig heruntergeladen werden soll (ca. 37 MB, mit Fortschrittsanzeige). Ohne Internetverbindung erscheint eine verständliche Fehlermeldung, die App bleibt sonst voll nutzbar.

- Speicherort: `%APPDATA%\HintergrundMaker\models` (macOS: `~/Library/Application Support/HintergrundMaker/models`). Zum Entfernen einfach den Ordner löschen.
- Geladen wird ausschließlich die ONNX-Datei [`lama_int4_int8_r4.onnx`](https://huggingface.co/othytenk/lama-int4-int8/tree/b52ebb642126086fe3da1524a3b1d7629ae4c6a9), niemals ausführbarer Code (keine DLLs, dylibs, Skripte) und keine Pickle-Formate (`.pt`, `.ckpt`, `.pth`).
- Nur per **HTTPS von huggingface.co** (Weiterleitungen nur zu `*.huggingface.co` bzw. `*.hf.co`, dem Download-Server von Hugging Face), mit fest eingetragener Revision (Commit `b52ebb6…`) und **SHA-256-Prüfung** (`4e3b78a2…aaa1`). Der Download landet zuerst in einer temporären Datei und wird erst nach erfolgreicher Prüfung umbenannt. Stimmt die Prüfsumme nicht, wird die Datei gelöscht und nicht geladen. Auch vor jedem Laden wird die Prüfsumme erneut kontrolliert.
- Die KI läuft mit [tract](https://github.com/sonos/tract) (reines Rust, direkt in die App eingebaut). Es gibt keine zusätzliche Laufzeitbibliothek: Windows bleibt eine einzelne EXE ohne Begleitdateien, macOS eine Universal-App.

### Lizenzen und Quellen

- **LaMa** (Resolution-robust Large Mask Inpainting with Fourier Convolutions), R. Suvorov et al., WACV 2022, [advimman/lama](https://github.com/advimman/lama): **Apache License 2.0**.
- ONNX-Export [Carve/LaMa-ONNX](https://huggingface.co/Carve/LaMa-ONNX) und die verwendete int4/int8-Variante [othytenk/lama-int4-int8](https://huggingface.co/othytenk/lama-int4-int8): **Apache License 2.0**.
- Das Modell wurde auf dem Datensatz **Places2** trainiert: B. Zhou, A. Lapedriza, A. Khosla, A. Oliva, A. Torralba, „Places: A 10 Million Image Database for Scene Recognition“, IEEE TPAMI 2017, [places2.csail.mit.edu](http://places2.csail.mit.edu/), lizenziert unter **CC BY 4.0**.

## Selbst kompilieren (Rust)

Voraussetzungen: [Rust (`rustup`)](https://rustup.rs/) und MSVC C++ Build Tools.

```powershell
# Unit-Tests ausführen (Bildverarbeitung, Export, Bibliothek, ATEM YUV/RLE/mDNS, Bereinigen)
cargo test --manifest-path src-tauri\Cargo.toml

# Optional: KI-Modelltest (lädt das Modell einmalig herunter und bereinigt ein Testbild)
cargo test --profile modeltest --manifest-path src-tauri\Cargo.toml -- --ignored --nocapture inpaint

# Optimierte Standalone-EXE bauen
cargo build --release --manifest-path src-tauri\Cargo.toml
```

Die fertige Datei liegt unter `src-tauri\target\release\HintergrundMaker.exe`.

## macOS

Die App läuft auch unter macOS (Apple Silicon & Intel, ab macOS 11). Unterschiede zur Windows-Version:

- **Finder** statt Explorer („Im Finder anzeigen“ markiert die Datei direkt).
- Tastenkürzel mit **`⌘`** statt `Strg` (`⌘O`, `⌘S`, `⌘V`); Vollbild im Live-Popup mit **`⌃⌘F`** (oder Doppelklick).
- Beim ersten ATEM-Suchlauf fragt macOS nach Zugriff auf das **lokale Netzwerk** — bitte erlauben (nachträglich unter *Systemeinstellungen → Datenschutz & Sicherheit → Lokales Netzwerk*).

Voraussetzungen: [Rust (`rustup`)](https://rustup.rs/), Xcode Command Line Tools (`xcode-select --install`) und Node.js (für die Tauri-CLI via `npx`).

```bash
# Unit-Tests
cargo test --manifest-path src-tauri/Cargo.toml

# App-Bundle bauen (HintergrundMaker.app)
cd src-tauri && npx @tauri-apps/cli@2 build --bundles app
```

Das fertige Bundle liegt unter `src-tauri/target/release/bundle/macos/HintergrundMaker.app` und kann nach `/Programme` gezogen werden. Selbst gebaute Apps starten auf dem eigenen Mac ohne Warnung; wird das Bundle an andere Macs weitergegeben, siehe [Erster Start: Sicherheitswarnung](#erster-start-sicherheitswarnung).

> **Hinweis Linker-Fehler** (`tapi error: malformed file … unknown architecture arm64e.x1-macos`): Die Command Line Tools enthalten ein neueres Beta-SDK als der Linker unterstützt. Abhilfe: `export SDKROOT=$(xcrun --show-sdk-path --sdk macosx26.5)` bzw. das passende SDK unter `/Library/Developer/CommandLineTools/SDKs/` setzen.

## Einstellungen & Logs

- Benutzereinstellungen: `%APPDATA%\HintergrundMaker\settings.json` (macOS: `~/Library/Application Support/HintergrundMaker/settings.json`)
- KI-Modell für „Logos und Text entfernen“: `%APPDATA%\HintergrundMaker\models\` (macOS: `~/Library/Application Support/HintergrundMaker/models/`)
- Letztes ATEM-Protokoll (bei Bedarf zur Diagnose): `%APPDATA%\HintergrundMaker\atem_last.log` (macOS: `~/Library/Application Support/HintergrundMaker/atem_last.log`)
