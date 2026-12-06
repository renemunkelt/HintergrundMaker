(() => {
  const LYRICS_OVERLAYS = {
    de: "assets/lyrics-overlay-de.png",
    en: "assets/lyrics-overlay-en.png",
    no: "assets/lyrics-overlay-no.png"
  };

  const LOCALES = {
    de: "de",
    en: "en",
    no: "nb"
  };

  const TRANSLATIONS = {
    de: {
      // Topbar & Tabs
      "tab.editor": "Editor",
      "tab.library": "Bibliothek",
      "tab.libraryCount": "Bibliothek  {count}",
      "theme.toDark": "Dunkler Modus",
      "theme.toLight": "Heller Modus",
      "topbar.openFolder": "Ausgabeordner im Explorer öffnen",
      "topbar.settings": "Einstellungen",

      // Dropzone & Drag
      "drop.title": "Bild hierher ziehen",
      "drop.chooseFile": "Datei auswählen",
      "drop.hint": "PNG · JPG · WebP · BMP · Strg+V",
      "drop.release": "Loslassen zum Öffnen",
      "clipboard.fileName": "Zwischenablage.png",

      // Editor Stage & Dock
      "stage.original": "ORIGINAL",
      "stage.key": "KEY",
      "stage.lyrics": "Liedtext",
      "stage.lyricsTitle": "Liedtext-Vorschau ein-/ausblenden (wird nicht exportiert)",
      "dock.image": "Bild",
      "dock.imageTitle": "Anderes Bild auswählen (Strg+O)",
      "dock.darkness": "Abdunklung",
      "dock.resetDefault": "Auf Standard zurücksetzen ({val} %)",
      "dock.saveDefault": "Aktuellen Wert als Standard speichern",
      "dock.livePopup": "Live-Popup",
      "dock.livePopupTitle": "Key-Vorschau live in voller Größe öffnen",
      "dock.export": "Exportieren",
      "dock.exporting": "Exportiere…",
      "dock.exportTitle": "Main und Key exportieren (Strg+S)",

      // Library
      "lib.title": "Bibliothek",
      "lib.searchPlaceholder": "Suchen…",
      "lib.sortNewest": "Neueste zuerst",
      "lib.sortNameAsc": "Name (A–Z)",
      "lib.sortNameDesc": "Name (Z–A)",
      "lib.refreshTitle": "Aktualisieren",
      "lib.openExplorer": "Im Explorer öffnen",
      "lib.emptyTitle": "Keine Hintergründe vorhanden",
      "lib.goToEditor": "Zum Editor",
      "lib.thumbToggleTitle": "Klicken: Key / Main wechseln",
      "lib.explorerBtn": "Im Explorer",
      "lib.explorerBtnTitle": "Im Windows Explorer anzeigen",
      "lib.popupBtnTitle": "Fullsize ansehen",
      "lib.editBtnTitle": "Im Editor öffnen",
      "lib.deleteBtnTitle": "Löschen",
      "lib.deleteConfirmTitle": "Hintergrund löschen",
      "lib.deleteConfirmMsg": "„{name}“ (Main & Key) wird dauerhaft aus dem Ausgabeordner entfernt.",
      "lib.deleteConfirmOk": "Löschen",
      "lib.deletedToast": "„{name}“ gelöscht",
      "lib.deleteFailed": "Löschen fehlgeschlagen.",

      // Export Modal
      "export.title": "Exportieren",
      "export.namePlaceholder": "Name (optional)",
      "export.atemUpload": "Auf ATEM hochladen",
      "export.atemNotConfigured": "nicht eingerichtet",
      "export.atemApply": "Direkt anwenden (MP 1 Main · MP 2 Key)",
      "export.atemHintApply": "Freie Slots im Medienpool · MP 1 = Main · MP 2 = Key",
      "export.atemHintPool": "Legt Main und Key auf die nächsten freien Slots im Medienpool",
      "export.atemNoIp": "Keine ATEM IP in den Einstellungen hinterlegt.",
      "export.conflict": "Existiert bereits — wird überschrieben.",
      "export.autoNumber": "Ohne Name (#{num})",
      "export.cancel": "Abbrechen",
      "export.confirm": "Exportieren",
      "export.failed": "Export fehlgeschlagen.",
      "export.savedToast": "„{name}“ gespeichert",
      "export.savedAtemPool": "„{name}“ gespeichert · ATEM Slot {main} & {key}",
      "export.savedAtemApplied": "„{name}“ gespeichert · ATEM Slot {main} & {key} (MP 1/2 aktiv)",
      "export.savedAtemError": "Lokal gespeichert · ATEM: {error}",
      "export.errorGeneric": "Fehler",

      // Settings Modal
      "settings.title": "Einstellungen",
      "settings.tabGeneral": "Allgemein",
      "settings.tabAtem": "ATEM",
      "settings.appearance": "Erscheinungsbild",
      "settings.themeLight": "Hell",
      "settings.themeDark": "Dunkel",
      "settings.language": "Sprache",
      "settings.defaultDarkness": "Standard-Abdunklung",
      "settings.showLyricsDefault": "Liedtext standardmäßig auf Key-Vorschau anzeigen",
      "settings.outputFolder": "Ausgabeordner",
      "settings.pathPlaceholder": "Pfad",
      "settings.browse": "Wählen…",
      "settings.folderStructure": "Ordnerstruktur",
      "settings.structSubfolder": "Unterordner pro Bild",
      "settings.structFlat": "Flach im Ordner",
      "settings.structSeparate": "Getrennt (Main / Key)",
      "settings.format": "Format",
      "settings.formatKeep": "Originalformat",
      "settings.formatPng": "PNG",
      "settings.formatJpg": "JPG (95 %)",
      "settings.numbering": "Nummerierung (ohne Namen)",
      "settings.prefix": "Präfix (optional)",
      "settings.prefixPlaceholder": "Kein Präfix",
      "settings.digits": "Stellen",
      "settings.digits1": "1 (1, 2)",
      "settings.digits2": "2 (01, 02)",
      "settings.digits3": "3 (001, 002)",
      "settings.digits4": "4 (0001)",
      "settings.atemConnection": "ATEM Verbindung",
      "settings.atemIpLabel": "IP-Adresse",
      "settings.atemTest": "Verbindung testen",
      "settings.atemTesting": "Verbinde…",
      "settings.atemEnterIp": "Bitte zuerst eine IP-Adresse angeben.",
      "settings.atemStatusOk": "{name} · {mode} · {free}/{total} Slots frei",
      "settings.atemScanTitle": "Im Netzwerk suchen",
      "settings.atemScanBtn": "Suchen",
      "settings.atemScanningBtn": "Suche…",
      "settings.atemScanIdle": "Findet Blackmagic ATEM Switcher automatisch per mDNS im lokalen Netzwerk.",
      "settings.atemScanRunning": "Suche im lokalen Netzwerk (mDNS)…",
      "settings.atemScanNone": "Kein ATEM automatisch gefunden. IP-Adresse oben manuell eintragen.",
      "settings.atemScanOne": "1 ATEM gefunden — zum Übernehmen anklicken:",
      "settings.atemScanMany": "{count} ATEM-Geräte gefunden — zum Übernehmen anklicken:",
      "settings.atemScanPicked": "{name} ({ip}) übernommen.",
      "settings.atemScanError": "Suche fehlgeschlagen: {error}",
      "settings.atemDefaultsTitle": "Export-Standard",
      "settings.atemUploadDefault": "Beim Export standardmäßig auf ATEM hochladen",
      "settings.atemApplyDefault": "Direkt anwenden (MP 1 → Main · MP 2 → Key)",
      "settings.reset": "Zurücksetzen",
      "settings.cancel": "Abbrechen",
      "settings.save": "Speichern",
      "settings.savedToast": "Einstellungen gespeichert",
      "settings.resetToast": "Standardwerte wiederhergestellt",
      "settings.defaultUpdatedToast": "Standard auf {val} % gesetzt",

      // Confirm & Toast
      "confirm.title": "Bestätigen",
      "confirm.cancel": "Abbrechen",
      "toast.explorer": "Explorer",

      // Logos und Text entfernen (Bereinigen)
      "dock.clean": "Bereinigen",
      "dock.cleanTitle": "Logos und Text für den Key entfernen",
      "stage.cleaned": "Bereinigt",
      "stage.cleanedTitle": "Der Key basiert auf dem bereinigten Bild",
      "clean.title": "LOGOS UND TEXT ENTFERNEN",
      "clean.hint": "Logos oder Schrift großzügig übermalen, dann „Entfernen“. Gilt nur für den Key, Main bleibt das Original.",
      "clean.done": "Fertig",
      "clean.doneTitle": "Zurück zum Editor (Esc)",
      "clean.brush": "Pinsel",
      "clean.brushTitle": "Pinsel (B)",
      "clean.eraser": "Radierer",
      "clean.eraserTitle": "Radierer (E)",
      "clean.size": "Größe",
      "clean.sizeTitle": "Pinselgröße ([ und ])",
      "clean.undo": "Rückgängig (Strg+Z)",
      "clean.clear": "Alles löschen",
      "clean.clearTitle": "Alle Markierungen löschen",
      "clean.viewOriginal": "Original",
      "clean.viewCleaned": "Bereinigt",
      "clean.compareTitle": "Original und bereinigtes Bild vergleichen",
      "clean.reset": "Zurücksetzen",
      "clean.resetTitle": "Alle Bereinigungen verwerfen und das Original wiederherstellen",
      "clean.apply": "Entfernen",
      "clean.applyTitle": "Markierte Stellen mit KI füllen (Enter)",
      "clean.resetConfirmTitle": "Bereinigung zurücksetzen",
      "clean.resetConfirmMsg": "Alle entfernten Stellen werden wiederhergestellt. Der Key basiert dann wieder auf dem Original.",
      "clean.resetConfirmOk": "Zurücksetzen",
      "clean.resetToast": "Original wiederhergestellt",
      "clean.appliedToast": "Entfernt · Key basiert auf dem bereinigten Bild",
      "clean.downloadTitle": "KI-Modell herunterladen",
      "clean.downloadMsg": "Für diese Funktion wird einmalig das KI-Modell LaMa ({size} MB) von huggingface.co geladen und auf diesem Rechner gespeichert. Deine Bilder werden nur lokal verarbeitet und nie hochgeladen.",
      "clean.downloadOk": "Herunterladen",
      "clean.progressDownload": "KI-Modell wird heruntergeladen…",
      "clean.progressDownloadSub": "{done} von {total} MB",
      "clean.progressLoad": "KI-Modell wird vorbereitet…",
      "clean.progressLoadSub": "Einmal pro Sitzung, dauert einige Sekunden",
      "clean.progressRun": "Markierte Stellen werden entfernt…",
      "clean.progressRunSub": "Bereich {current} von {total}",
      "inpaint.err.offline": "Keine Verbindung zu huggingface.co. Bitte Internetverbindung prüfen und erneut versuchen.",
      "inpaint.err.http": "Download fehlgeschlagen (HTTP {detail}). Bitte später erneut versuchen.",
      "inpaint.err.download": "Download fehlgeschlagen: {detail}",
      "inpaint.err.checksum": "Die Prüfsumme des KI-Modells stimmt nicht. Die Datei wurde gelöscht. Bitte erneut versuchen.",
      "inpaint.err.io": "Das KI-Modell konnte nicht gespeichert werden: {detail}",
      "inpaint.err.modelMissing": "Das KI-Modell ist nicht vorhanden. Bitte erneut auf „Entfernen“ klicken.",
      "inpaint.err.modelLoad": "Das KI-Modell konnte nicht geladen werden: {detail}",
      "inpaint.err.model": "Fehler bei der Bildverarbeitung: {detail}",
      "inpaint.err.mask": "Die Markierung konnte nicht gelesen werden: {detail}",
      "inpaint.err.emptyMask": "Nichts markiert. Bitte zuerst Logos oder Schrift übermalen.",
      "inpaint.err.busy": "Die KI arbeitet noch. Bitte kurz warten.",
      "inpaint.err.noImage": "Kein Bild geladen.",
      "inpaint.err.imageChanged": "Das Bild wurde inzwischen gewechselt. Bitte erneut markieren.",

      // Live Popup
      "popup.docTitle": "Live-Vorschau — HintergrundMaker",
      "popup.live": "LIVE",
      "popup.preview": "Vorschau",
      "popup.original": "Original",
      "popup.originalTitle": "Gedrückt halten für Original (Leertaste)",
      "popup.lyrics": "Liedtext",
      "popup.lyricsTitle": "Liedtext umschalten (T)",
      "popup.monitor": "Bildschirm",
      "popup.monitorTitle": "Auf nächsten Bildschirm verschieben",
      "popup.fullscreen": "Vollbild",
      "popup.window": "Fenster",
      "popup.fullscreenTitle": "Vollbild umschalten (F11 / Doppelklick)",
      "popup.topmost": "Oben",
      "popup.topmostTitle": "Immer im Vordergrund",
      "popup.closeTitle": "Schließen (Esc)",

      // Progress translation map
      "progress.exporting": "Exportiere…",
      "progress.atemConnecting": "Verbinde mit ATEM…",
      "progress.atemEncoding": "Kodiere für ATEM…",
      "progress.atemUploadingMain": "Lade Main hoch…",
      "progress.atemUploadingKey": "Lade Key hoch…",
      "progress.atemApplying": "Aktiviere MP 1/2…"
    },

    en: {
      // Topbar & Tabs
      "tab.editor": "Editor",
      "tab.library": "Library",
      "tab.libraryCount": "Library  {count}",
      "theme.toDark": "Dark Mode",
      "theme.toLight": "Light Mode",
      "topbar.openFolder": "Open output folder in Explorer",
      "topbar.settings": "Settings",

      // Dropzone & Drag
      "drop.title": "Drop an image here",
      "drop.chooseFile": "Choose file",
      "drop.hint": "PNG · JPG · WebP · BMP · Ctrl+V",
      "drop.release": "Release to open",
      "clipboard.fileName": "Clipboard.png",

      // Editor Stage & Dock
      "stage.original": "ORIGINAL",
      "stage.key": "KEY",
      "stage.lyrics": "Lyrics",
      "stage.lyricsTitle": "Toggle lyrics preview overlay (never exported)",
      "dock.image": "Image",
      "dock.imageTitle": "Choose another image (Ctrl+O)",
      "dock.darkness": "Darkness",
      "dock.resetDefault": "Reset to default ({val} %)",
      "dock.saveDefault": "Save current value as default",
      "dock.livePopup": "Live Popup",
      "dock.livePopupTitle": "Open full-size live Key preview",
      "dock.export": "Export",
      "dock.exporting": "Exporting…",
      "dock.exportTitle": "Export Main and Key (Ctrl+S)",

      // Library
      "lib.title": "Library",
      "lib.searchPlaceholder": "Search…",
      "lib.sortNewest": "Newest first",
      "lib.sortNameAsc": "Name (A–Z)",
      "lib.sortNameDesc": "Name (Z–A)",
      "lib.refreshTitle": "Refresh",
      "lib.openExplorer": "Open in Explorer",
      "lib.emptyTitle": "No backgrounds yet",
      "lib.goToEditor": "Go to Editor",
      "lib.thumbToggleTitle": "Click to toggle Key / Main",
      "lib.explorerBtn": "Explorer",
      "lib.explorerBtnTitle": "Reveal in Windows Explorer",
      "lib.popupBtnTitle": "View full size",
      "lib.editBtnTitle": "Open in Editor",
      "lib.deleteBtnTitle": "Delete",
      "lib.deleteConfirmTitle": "Delete background",
      "lib.deleteConfirmMsg": "“{name}” (Main & Key) will be permanently deleted from the output folder.",
      "lib.deleteConfirmOk": "Delete",
      "lib.deletedToast": "Deleted “{name}”",
      "lib.deleteFailed": "Failed to delete.",

      // Export Modal
      "export.title": "Export",
      "export.namePlaceholder": "Name (optional)",
      "export.atemUpload": "Upload to ATEM",
      "export.atemNotConfigured": "not configured",
      "export.atemApply": "Apply directly (MP 1 Main · MP 2 Key)",
      "export.atemHintApply": "Free Media Pool slots · MP 1 = Main · MP 2 = Key",
      "export.atemHintPool": "Uploads Main and Key to the next free Media Pool slots",
      "export.atemNoIp": "No ATEM IP configured in Settings.",
      "export.conflict": "Already exists — will be overwritten.",
      "export.autoNumber": "No name (#{num})",
      "export.cancel": "Cancel",
      "export.confirm": "Export",
      "export.failed": "Export failed.",
      "export.savedToast": "Saved “{name}”",
      "export.savedAtemPool": "Saved “{name}” · ATEM Slot {main} & {key}",
      "export.savedAtemApplied": "Saved “{name}” · ATEM Slot {main} & {key} (MP 1/2 active)",
      "export.savedAtemError": "Saved locally · ATEM: {error}",
      "export.errorGeneric": "Error",

      // Settings Modal
      "settings.title": "Settings",
      "settings.tabGeneral": "General",
      "settings.tabAtem": "ATEM",
      "settings.appearance": "Appearance",
      "settings.themeLight": "Light",
      "settings.themeDark": "Dark",
      "settings.language": "Language",
      "settings.defaultDarkness": "Default Darkness",
      "settings.showLyricsDefault": "Show lyrics overlay on Key preview by default",
      "settings.outputFolder": "Output Folder",
      "settings.pathPlaceholder": "Path",
      "settings.browse": "Browse…",
      "settings.folderStructure": "Folder Structure",
      "settings.structSubfolder": "Subfolder per image",
      "settings.structFlat": "Flat in folder",
      "settings.structSeparate": "Separate (Main / Key)",
      "settings.format": "Format",
      "settings.formatKeep": "Original format",
      "settings.formatPng": "PNG",
      "settings.formatJpg": "JPG (95%)",
      "settings.numbering": "Auto-Numbering (no name)",
      "settings.prefix": "Prefix (optional)",
      "settings.prefixPlaceholder": "No prefix",
      "settings.digits": "Digits",
      "settings.digits1": "1 (1, 2)",
      "settings.digits2": "2 (01, 02)",
      "settings.digits3": "3 (001, 002)",
      "settings.digits4": "4 (0001)",
      "settings.atemConnection": "ATEM Connection",
      "settings.atemIpLabel": "IP Address",
      "settings.atemTest": "Test connection",
      "settings.atemTesting": "Connecting…",
      "settings.atemEnterIp": "Please enter an IP address first.",
      "settings.atemStatusOk": "{name} · {mode} · {free}/{total} slots free",
      "settings.atemScanTitle": "Discover on network",
      "settings.atemScanBtn": "Scan",
      "settings.atemScanningBtn": "Scanning…",
      "settings.atemScanIdle": "Automatically finds Blackmagic ATEM switchers via mDNS on the local network.",
      "settings.atemScanRunning": "Scanning local network (mDNS)…",
      "settings.atemScanNone": "No ATEM found automatically. Enter the IP address manually above.",
      "settings.atemScanOne": "1 ATEM found — click to apply:",
      "settings.atemScanMany": "{count} ATEM devices found — click to apply:",
      "settings.atemScanPicked": "{name} ({ip}) selected.",
      "settings.atemScanError": "Discovery failed: {error}",
      "settings.atemDefaultsTitle": "Export Defaults",
      "settings.atemUploadDefault": "Upload to ATEM by default on export",
      "settings.atemApplyDefault": "Apply directly (MP 1 → Main · MP 2 → Key)",
      "settings.reset": "Reset",
      "settings.cancel": "Cancel",
      "settings.save": "Save",
      "settings.savedToast": "Settings saved",
      "settings.resetToast": "Defaults restored",
      "settings.defaultUpdatedToast": "Default set to {val} %",

      // Confirm & Toast
      "confirm.title": "Confirm",
      "confirm.cancel": "Cancel",
      "toast.explorer": "Explorer",

      // Logos und Text entfernen (Bereinigen)
      "dock.clean": "Clean up",
      "dock.cleanTitle": "Remove logos and text for the Key",
      "stage.cleaned": "Cleaned",
      "stage.cleanedTitle": "The Key is based on the cleaned image",
      "clean.title": "REMOVE LOGOS AND TEXT",
      "clean.hint": "Paint generously over logos or text, then click “Remove”. Only affects the Key, Main stays the original.",
      "clean.done": "Done",
      "clean.doneTitle": "Back to the editor (Esc)",
      "clean.brush": "Brush",
      "clean.brushTitle": "Brush (B)",
      "clean.eraser": "Eraser",
      "clean.eraserTitle": "Eraser (E)",
      "clean.size": "Size",
      "clean.sizeTitle": "Brush size ([ and ])",
      "clean.undo": "Undo (Ctrl+Z)",
      "clean.clear": "Clear all",
      "clean.clearTitle": "Clear all markings",
      "clean.viewOriginal": "Original",
      "clean.viewCleaned": "Cleaned",
      "clean.compareTitle": "Compare original and cleaned image",
      "clean.reset": "Reset",
      "clean.resetTitle": "Discard all clean-ups and restore the original",
      "clean.apply": "Remove",
      "clean.applyTitle": "Fill marked areas with AI (Enter)",
      "clean.resetConfirmTitle": "Reset clean-up",
      "clean.resetConfirmMsg": "All removed areas will be restored. The Key will be based on the original again.",
      "clean.resetConfirmOk": "Reset",
      "clean.resetToast": "Original restored",
      "clean.appliedToast": "Removed · Key is based on the cleaned image",
      "clean.downloadTitle": "Download AI model",
      "clean.downloadMsg": "This feature downloads the LaMa AI model ({size} MB) once from huggingface.co and stores it on this computer. Your images are processed locally only and never uploaded.",
      "clean.downloadOk": "Download",
      "clean.progressDownload": "Downloading AI model…",
      "clean.progressDownloadSub": "{done} of {total} MB",
      "clean.progressLoad": "Preparing AI model…",
      "clean.progressLoadSub": "Once per session, takes a few seconds",
      "clean.progressRun": "Removing marked areas…",
      "clean.progressRunSub": "Area {current} of {total}",
      "inpaint.err.offline": "No connection to huggingface.co. Please check your internet connection and try again.",
      "inpaint.err.http": "Download failed (HTTP {detail}). Please try again later.",
      "inpaint.err.download": "Download failed: {detail}",
      "inpaint.err.checksum": "The AI model checksum does not match. The file was deleted. Please try again.",
      "inpaint.err.io": "The AI model could not be saved: {detail}",
      "inpaint.err.modelMissing": "The AI model is missing. Please click “Remove” again.",
      "inpaint.err.modelLoad": "The AI model could not be loaded: {detail}",
      "inpaint.err.model": "Image processing failed: {detail}",
      "inpaint.err.mask": "The marking could not be read: {detail}",
      "inpaint.err.emptyMask": "Nothing marked. Paint over logos or text first.",
      "inpaint.err.busy": "The AI is still working. Please wait a moment.",
      "inpaint.err.noImage": "No image loaded.",
      "inpaint.err.imageChanged": "The image was changed in the meantime. Please mark again.",

      // Live Popup
      "popup.docTitle": "Live Preview — HintergrundMaker",
      "popup.live": "LIVE",
      "popup.preview": "Preview",
      "popup.original": "Original",
      "popup.originalTitle": "Hold for Original (Space)",
      "popup.lyrics": "Lyrics",
      "popup.lyricsTitle": "Toggle lyrics (T)",
      "popup.monitor": "Monitor",
      "popup.monitorTitle": "Move to next monitor",
      "popup.fullscreen": "Fullscreen",
      "popup.window": "Window",
      "popup.fullscreenTitle": "Toggle fullscreen (F11 / Double-click)",
      "popup.topmost": "On Top",
      "popup.topmostTitle": "Always on top",
      "popup.closeTitle": "Close (Esc)",

      // Progress translation map
      "progress.exporting": "Exporting…",
      "progress.atemConnecting": "Connecting to ATEM…",
      "progress.atemEncoding": "Encoding for ATEM…",
      "progress.atemUploadingMain": "Uploading Main…",
      "progress.atemUploadingKey": "Uploading Key…",
      "progress.atemApplying": "Applying MP 1/2…"
    },

    no: {
      // Topbar & Tabs
      "tab.editor": "Redigering",
      "tab.library": "Bibliotek",
      "tab.libraryCount": "Bibliotek  {count}",
      "theme.toDark": "Mørk modus",
      "theme.toLight": "Lys modus",
      "topbar.openFolder": "Åpne utdatamappe i Utforsker",
      "topbar.settings": "Innstillinger",

      // Dropzone & Drag
      "drop.title": "Dra et bilde hit",
      "drop.chooseFile": "Velg fil",
      "drop.hint": "PNG · JPG · WebP · BMP · Ctrl+V",
      "drop.release": "Slipp for å åpne",
      "clipboard.fileName": "Utklippstavle.png",

      // Editor Stage & Dock
      "stage.original": "ORIGINAL",
      "stage.key": "KEY",
      "stage.lyrics": "Sangtekst",
      "stage.lyricsTitle": "Vis/skjul sangtekst-forhåndsvisning (eksporteres ikke)",
      "dock.image": "Bilde",
      "dock.imageTitle": "Velg et annet bilde (Ctrl+O)",
      "dock.darkness": "Mørkning",
      "dock.resetDefault": "Tilbakestill til standard ({val} %)",
      "dock.saveDefault": "Lagre nåværende verdi som standard",
      "dock.livePopup": "Live-vindu",
      "dock.livePopupTitle": "Åpne Key-forhåndsvisning i full størrelse",
      "dock.export": "Eksporter",
      "dock.exporting": "Eksporterer…",
      "dock.exportTitle": "Eksporter Main og Key (Ctrl+S)",

      // Library
      "lib.title": "Bibliotek",
      "lib.searchPlaceholder": "Søk…",
      "lib.sortNewest": "Nyeste først",
      "lib.sortNameAsc": "Navn (A–Å)",
      "lib.sortNameDesc": "Navn (Å–A)",
      "lib.refreshTitle": "Oppdater",
      "lib.openExplorer": "Åpne i Utforsker",
      "lib.emptyTitle": "Ingen bakgrunner ennå",
      "lib.goToEditor": "Til redigering",
      "lib.thumbToggleTitle": "Klikk: bytt Key / Main",
      "lib.explorerBtn": "Utforsker",
      "lib.explorerBtnTitle": "Vis i Windows Utforsker",
      "lib.popupBtnTitle": "Vis i full størrelse",
      "lib.editBtnTitle": "Åpne i redigering",
      "lib.deleteBtnTitle": "Slett",
      "lib.deleteConfirmTitle": "Slett bakgrunn",
      "lib.deleteConfirmMsg": "«{name}» (Main & Key) blir permanent slettet fra utdatamappen.",
      "lib.deleteConfirmOk": "Slett",
      "lib.deletedToast": "«{name}» slettet",
      "lib.deleteFailed": "Kunne ikke slette.",

      // Export Modal
      "export.title": "Eksporter",
      "export.namePlaceholder": "Navn (valgfritt)",
      "export.atemUpload": "Last opp til ATEM",
      "export.atemNotConfigured": "ikke satt opp",
      "export.atemApply": "Bruk direkte (MP 1 Main · MP 2 Key)",
      "export.atemHintApply": "Ledige plasser i mediepoolen · MP 1 = Main · MP 2 = Key",
      "export.atemHintPool": "Legger Main og Key på neste ledige plasser i mediepoolen",
      "export.atemNoIp": "Ingen ATEM-IP angitt i innstillingene.",
      "export.conflict": "Finnes allerede — blir overskrevet.",
      "export.autoNumber": "Uten navn (#{num})",
      "export.cancel": "Avbryt",
      "export.confirm": "Eksporter",
      "export.failed": "Eksport mislyktes.",
      "export.savedToast": "«{name}» lagret",
      "export.savedAtemPool": "«{name}» lagret · ATEM plass {main} & {key}",
      "export.savedAtemApplied": "«{name}» lagret · ATEM plass {main} & {key} (MP 1/2 aktiv)",
      "export.savedAtemError": "Lagret lokalt · ATEM: {error}",
      "export.errorGeneric": "Feil",

      // Settings Modal
      "settings.title": "Innstillinger",
      "settings.tabGeneral": "Generelt",
      "settings.tabAtem": "ATEM",
      "settings.appearance": "Utseende",
      "settings.themeLight": "Lys",
      "settings.themeDark": "Mørk",
      "settings.language": "Språk",
      "settings.defaultDarkness": "Standard mørkning",
      "settings.showLyricsDefault": "Vis sangtekst på Key-forhåndsvisning som standard",
      "settings.outputFolder": "Utdatamappe",
      "settings.pathPlaceholder": "Sti",
      "settings.browse": "Velg…",
      "settings.folderStructure": "Mappestruktur",
      "settings.structSubfolder": "Undermappe per bilde",
      "settings.structFlat": "Flatt i mappen",
      "settings.structSeparate": "Adskilt (Main / Key)",
      "settings.format": "Format",
      "settings.formatKeep": "Originalformat",
      "settings.formatPng": "PNG",
      "settings.formatJpg": "JPG (95 %)",
      "settings.numbering": "Nummerering (uten navn)",
      "settings.prefix": "Prefiks (valgfritt)",
      "settings.prefixPlaceholder": "Ingen prefiks",
      "settings.digits": "Sifre",
      "settings.digits1": "1 (1, 2)",
      "settings.digits2": "2 (01, 02)",
      "settings.digits3": "3 (001, 002)",
      "settings.digits4": "4 (0001)",
      "settings.atemConnection": "ATEM-tilkobling",
      "settings.atemIpLabel": "IP-adresse",
      "settings.atemTest": "Test tilkobling",
      "settings.atemTesting": "Kobler til…",
      "settings.atemEnterIp": "Skriv inn en IP-adresse først.",
      "settings.atemStatusOk": "{name} · {mode} · {free}/{total} plasser ledige",
      "settings.atemScanTitle": "Søk i nettverk",
      "settings.atemScanBtn": "Søk",
      "settings.atemScanningBtn": "Søker…",
      "settings.atemScanIdle": "Finner Blackmagic ATEM-svitsjere automatisk via mDNS i lokalnettet.",
      "settings.atemScanRunning": "Søker i lokalnettet (mDNS)…",
      "settings.atemScanNone": "Ingen ATEM funnet automatisk. Skriv inn IP-adressen manuelt over.",
      "settings.atemScanOne": "1 ATEM funnet — klikk for å velge:",
      "settings.atemScanMany": "{count} ATEM-enheter funnet — klikk for å velge:",
      "settings.atemScanPicked": "{name} ({ip}) valgt.",
      "settings.atemScanError": "Søk mislyktes: {error}",
      "settings.atemDefaultsTitle": "Eksportstandard",
      "settings.atemUploadDefault": "Last opp til ATEM som standard ved eksport",
      "settings.atemApplyDefault": "Bruk direkte (MP 1 → Main · MP 2 → Key)",
      "settings.reset": "Tilbakestill",
      "settings.cancel": "Avbryt",
      "settings.save": "Lagre",
      "settings.savedToast": "Innstillinger lagret",
      "settings.resetToast": "Standardverdier gjenopprettet",
      "settings.defaultUpdatedToast": "Standard satt til {val} %",

      // Confirm & Toast
      "confirm.title": "Bekreft",
      "confirm.cancel": "Avbryt",
      "toast.explorer": "Utforsker",

      // Logos und Text entfernen (Bereinigen)
      "dock.clean": "Rens",
      "dock.cleanTitle": "Fjern logoer og tekst fra Key",
      "stage.cleaned": "Renset",
      "stage.cleanedTitle": "Key er basert på det rensede bildet",
      "clean.title": "FJERN LOGOER OG TEKST",
      "clean.hint": "Mal godt over logoer eller tekst, og klikk «Fjern». Gjelder bare Key, Main forblir originalen.",
      "clean.done": "Ferdig",
      "clean.doneTitle": "Tilbake til redigering (Esc)",
      "clean.brush": "Pensel",
      "clean.brushTitle": "Pensel (B)",
      "clean.eraser": "Viskelær",
      "clean.eraserTitle": "Viskelær (E)",
      "clean.size": "Størrelse",
      "clean.sizeTitle": "Penselstørrelse ([ og ])",
      "clean.undo": "Angre (Ctrl+Z)",
      "clean.clear": "Slett alt",
      "clean.clearTitle": "Slett alle markeringer",
      "clean.viewOriginal": "Original",
      "clean.viewCleaned": "Renset",
      "clean.compareTitle": "Sammenlign originalen og det rensede bildet",
      "clean.reset": "Tilbakestill",
      "clean.resetTitle": "Forkast all rensing og gjenopprett originalen",
      "clean.apply": "Fjern",
      "clean.applyTitle": "Fyll markerte områder med KI (Enter)",
      "clean.resetConfirmTitle": "Tilbakestill rensing",
      "clean.resetConfirmMsg": "Alle fjernede områder gjenopprettes. Key blir igjen basert på originalen.",
      "clean.resetConfirmOk": "Tilbakestill",
      "clean.resetToast": "Originalen er gjenopprettet",
      "clean.appliedToast": "Fjernet · Key er basert på det rensede bildet",
      "clean.downloadTitle": "Last ned KI-modell",
      "clean.downloadMsg": "Denne funksjonen laster én gang ned KI-modellen LaMa ({size} MB) fra huggingface.co og lagrer den på denne maskinen. Bildene dine behandles bare lokalt og lastes aldri opp.",
      "clean.downloadOk": "Last ned",
      "clean.progressDownload": "Laster ned KI-modell…",
      "clean.progressDownloadSub": "{done} av {total} MB",
      "clean.progressLoad": "Klargjør KI-modell…",
      "clean.progressLoadSub": "Én gang per økt, tar noen sekunder",
      "clean.progressRun": "Fjerner markerte områder…",
      "clean.progressRunSub": "Område {current} av {total}",
      "inpaint.err.offline": "Ingen forbindelse til huggingface.co. Sjekk internettforbindelsen og prøv igjen.",
      "inpaint.err.http": "Nedlastingen mislyktes (HTTP {detail}). Prøv igjen senere.",
      "inpaint.err.download": "Nedlastingen mislyktes: {detail}",
      "inpaint.err.checksum": "Sjekksummen til KI-modellen stemmer ikke. Filen er slettet. Prøv igjen.",
      "inpaint.err.io": "KI-modellen kunne ikke lagres: {detail}",
      "inpaint.err.modelMissing": "KI-modellen mangler. Klikk «Fjern» igjen.",
      "inpaint.err.modelLoad": "KI-modellen kunne ikke lastes: {detail}",
      "inpaint.err.model": "Feil under bildebehandlingen: {detail}",
      "inpaint.err.mask": "Markeringen kunne ikke leses: {detail}",
      "inpaint.err.emptyMask": "Ingenting er markert. Mal først over logoer eller tekst.",
      "inpaint.err.busy": "KI-en jobber fortsatt. Vent litt.",
      "inpaint.err.noImage": "Ingen bilde er lastet inn.",
      "inpaint.err.imageChanged": "Bildet er byttet i mellomtiden. Marker på nytt.",

      // Live Popup
      "popup.docTitle": "Forhåndsvisning — HintergrundMaker",
      "popup.live": "LIVE",
      "popup.preview": "Forhåndsvisning",
      "popup.original": "Original",
      "popup.originalTitle": "Hold inne for Original (Mellomrom)",
      "popup.lyrics": "Sangtekst",
      "popup.lyricsTitle": "Vis/skjul sangtekst (T)",
      "popup.monitor": "Skjerm",
      "popup.monitorTitle": "Flytt til neste skjerm",
      "popup.fullscreen": "Fullskjerm",
      "popup.window": "Vindu",
      "popup.fullscreenTitle": "Bytt fullskjerm (F11 / Dobbeltklikk)",
      "popup.topmost": "Øverst",
      "popup.topmostTitle": "Alltid øverst",
      "popup.closeTitle": "Lukk (Esc)",

      // Progress translation map
      "progress.exporting": "Eksporterer…",
      "progress.atemConnecting": "Kobler til ATEM…",
      "progress.atemEncoding": "Koder for ATEM…",
      "progress.atemUploadingMain": "Laster opp Main…",
      "progress.atemUploadingKey": "Laster opp Key…",
      "progress.atemApplying": "Aktiverer MP 1/2…"
    }
  };

  const IS_MAC = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent || "");

  // Plattformspezifische Begriffe: unter macOS Finder statt Explorer, ⌘ statt Strg/Ctrl, ⌃⌘F statt F11.
  const MAC_REPLACEMENTS = [
    [/Windows Explorer|Windows Utforsker/g, "Finder"],
    [/Explorer|Utforsker/g, "Finder"],
    [/(Strg|Ctrl)\+/g, "⌘"],
    [/F11/g, "⌃⌘F"]
  ];

  function platformize(str) {
    if (!IS_MAC || typeof str !== "string") return str;
    for (const [re, sub] of MAC_REPLACEMENTS) str = str.replace(re, sub);
    return str;
  }

  function normalizeLang(lang) {
    return lang && TRANSLATIONS[lang] ? lang : "de";
  }

  function t(lang, key, vars = null) {
    const code = normalizeLang(lang);
    let str = platformize(TRANSLATIONS[code][key] ?? TRANSLATIONS.de[key] ?? key);
    if (vars) {
      for (const [k, v] of Object.entries(vars)) {
        str = str.replaceAll(`{${k}}`, String(v));
      }
    }
    return str;
  }

  function getLyricsOverlaySrc(lang) {
    const code = normalizeLang(lang);
    return LYRICS_OVERLAYS[code] || LYRICS_OVERLAYS.de;
  }

  function getLocale(lang) {
    return LOCALES[normalizeLang(lang)] || "de";
  }

  function translateProgress(lang, raw) {
    if (!raw) return t(lang, "progress.exporting");
    const lower = String(raw).toLowerCase();
    if (lower.includes("verbinde")) return t(lang, "progress.atemConnecting");
    if (lower.includes("kodiere") || lower.includes("konvertiere") || lower.includes("bereite")) return t(lang, "progress.atemEncoding");
    if (lower.includes("main")) return t(lang, "progress.atemUploadingMain");
    if (lower.includes("key")) return t(lang, "progress.atemUploadingKey");
    if (lower.includes("media player") || lower.includes("mp")) return t(lang, "progress.atemApplying");
    if (lower.includes("export")) return t(lang, "progress.exporting");
    return raw;
  }

  function applyDom(lang) {
    const code = normalizeLang(lang);
    document.documentElement.lang = getLocale(code);

    document.querySelectorAll("[data-i18n]").forEach((el) => {
      el.textContent = t(code, el.dataset.i18n);
    });
    document.querySelectorAll("[data-i18n-title]").forEach((el) => {
      el.title = t(code, el.dataset.i18nTitle);
    });
    document.querySelectorAll("[data-i18n-placeholder]").forEach((el) => {
      el.placeholder = t(code, el.dataset.i18nPlaceholder);
    });

    const overlaySrc = getLyricsOverlaySrc(code);
    document.querySelectorAll(".lyrics-overlay").forEach((img) => {
      if (img.getAttribute("src") !== overlaySrc) {
        img.setAttribute("src", overlaySrc);
      }
    });
  }

  window.HGM_I18N = {
    IS_MAC,
    LYRICS_OVERLAYS,
    normalizeLang,
    t,
    getLyricsOverlaySrc,
    getLocale,
    translateProgress,
    applyDom
  };
})();
