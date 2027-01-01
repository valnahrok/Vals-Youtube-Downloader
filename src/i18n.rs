use crate::settings::Language;

pub fn tr(key: &str, lang: Language) -> &'static str {
    match lang {
        Language::De => match key {
            "title" => "Val's YouTube Downloader",
            "fetching" | "loading_details" => "Lade Details...",
            "starting_download" => "Starte Download...",
            "converting" => "Konvertiere...",
            "done" => "✓ Fertig",
            "error" => "Fehler",
            "lang_lbl" => "Sprache:",
            "format_lbl" => "Qualität (Format):",
            "save_lbl" => "Speicherort:",
            "theme_lbl" => "Farbschema:",
            "save_btn" => "Speichern",
            "cancel_btn" | "btn_cancel" => "Abbrechen",
            "invalid_url" => "Bitte gib einen gültigen YouTube-Link ein.",
            "browse" => "Durchsuchen",
            "folder_select_title" => "Speicherort wählen",
            "paste_btn" => "Link einfügen",
            "paste_placeholder" => "Link einfügen...",
            "queued" => "Wartend",
            "empty_state_lbl" => "Füge einen YouTube-Link oben ein, um den Download zu starten.",
            "btn_cancel_all" => "Alle abbrechen",
            "btn_start" => "Starten",
            "btn_start_all" => "Alle starten",
            "btn_clear_list" => "Liste löschen",
            "tab_general" => "Allgemein",
            "tab_themes" => "Themes",
            "tab_ytdlp" => "YT-DLP",
            "tab_update" => "Update",
            "tab_about" => "Info",
            "themes_desc" => {
                "Wähle das Erscheinungsbild der App. Änderungen werden sofort als Vorschau angezeigt."
            }
            "update_ytdlp_title" => "yt-dlp Aktualisierung",
            "ytdlp_desc" => {
                "yt-dlp wird zum Laden von YouTube-Videos und Playlists verwendet. Aktualisiere die Bibliothek, falls Downloads fehlschlagen."
            }
            "theme_light_card" => "Hell (Classic)",
            "theme_dark_card" => "Dunkel (Charcoal)",
            "theme_dark_blue_card" => "Dunkel-Blau (Indigo)",
            "update_btn" => "Aktualisieren",
            "check_btn" => "Prüfen",
            "installed_lbl" => "Installiert:",
            "update_checking" => "Prüfe auf Updates...",
            "update_up_to_date" => "Bibliothek ist aktuell.",
            "update_available" => "Update verfügbar!",
            "update_updating" => "Aktualisiere Bibliothek...",
            "about_build_by" => "Entwickelt mit ❤️ von Valnahrok",
            "about_support_btn" => "❤️ Unterstützen",
            "concurrent_lbl" => "Gleichzeitige Downloads:",
            "embed_cover_lbl" => "Cover-Art laden & einbetten (nur Audio):",
            "canceled" => "Abgebrochen",
            "paused" => "Pausiert",
            "safe" => "Sicher",
            "stable" => "Stabil",
            "high" => "Hoch",
            "very_high" => "Sehr Hoch",
            "toast_all_cancelled" => "Alle Downloads abgebrochen.",
            "toast_all_started" => "Download-Warteschlange gestartet.",
            "toast_file_open_failed" => "Datei konnte nicht geöffnet werden.",
            "toast_folder_open_failed" => "Ordner konnte nicht geöffnet werden.",
            "toast_settings_saved" => "Einstellungen gespeichert!",
            "startup_check_ytdlp" => "Prüfe yt-dlp Engine...",
            "startup_install_ytdlp" => "Installiere yt-dlp...",
            "startup_update_ytdlp" => "Update für yt-dlp verfügbar...",
            "startup_check_ffmpeg" => "Prüfe FFmpeg...",
            "startup_install_ffmpeg" => "Lade portables FFmpeg herunter...",
            "startup_extract_ffmpeg" => "Entpacke FFmpeg...",
            "startup_install_js" => "Lade JS-Runtime (Deno) für YouTube...",
            "startup_init" => "Initialisiere Programm...",
            "startup_done" => "Installation erfolgreich!",
            "app_update_downloading_short" => "Lade Installer herunter und prüfe Integrität...",
            "app_update_downloading_long" => {
                "Lade Update herunter und prüfe Integrität... Die App startet danach automatisch neu."
            }
            "app_update_ready" => "Bereit zur automatischen Installation",
            "app_update_release_notes" => "Release Notes",
            "app_update_whats_new" => "Neuerungen (Release Notes)",
            "app_update_no_notes" => {
                "Für dieses Release wurden keine detaillierten Release Notes hinterlegt."
            }
            "app_update_later" => "Später",
            "app_update_loading_btn" => "Lade...",
            "app_update_install_btn" => "Aktualisieren & neu starten",
            "app_update_installing_btn" => "Installiere...",
            "app_update_uac_cancelled" => "Update abgebrochen oder UAC-Freigabe verweigert.",
            "app_update_tab_title" => "App-Aktualisierung",
            "app_update_tab_desc" => {
                "Prüfe auf neue Versionen von Val's YouTube Downloader und sieh dir die gespeicherten Patchnotes an."
            }
            "app_update_check_btn" => "Nach Updates suchen",
            "app_update_checking" => "Prüfe auf App-Updates...",
            "app_update_patchnotes_title" => "Gespeicherte Patchnotes",
            "app_update_badge_current" => "Aktuell",
            "app_update_badge_new" => "Neu",
            _ => "",
        },
        Language::En => match key {
            "title" => "Val's YouTube Downloader",
            "fetching" => "Fetching details...",
            "starting_download" => "Starting download...",
            "converting" => "Converting...",
            "done" => "✓ Done",
            "error" => "Error",
            "lang_lbl" => "Language:",
            "format_lbl" => "Format (Quality):",
            "save_lbl" => "Save Location:",
            "theme_lbl" => "Theme:",
            "save_btn" => "Save",
            "cancel_btn" | "btn_cancel" => "Cancel",
            "invalid_url" => "Please enter a valid YouTube link.",
            "browse" => "Browse",
            "folder_select_title" => "Select Save Location",
            "paste_btn" => "Insert Link",
            "paste_placeholder" => "Insert Link...",
            "queued" => "Queued",
            "empty_state_lbl" => "Paste a YouTube link above to start downloading.",
            "btn_cancel_all" => "Cancel All",
            "btn_start" => "Start",
            "btn_start_all" => "Start All",
            "btn_clear_list" => "Clear List",
            "tab_general" => "General",
            "tab_themes" => "Themes",
            "tab_ytdlp" => "YT-DLP",
            "tab_update" | "update_btn" => "Update",
            "tab_about" => "About",
            "themes_desc" => "Choose the app's appearance. Changes are previewed immediately.",
            "update_ytdlp_title" => "yt-dlp Update",
            "ytdlp_desc" => {
                "yt-dlp is used to fetch YouTube videos and playlists. Update the library if downloads start failing."
            }
            "theme_light_card" => "Light (Classic)",
            "theme_dark_card" => "Dark (Charcoal)",
            "theme_dark_blue_card" => "Dark Blue (Indigo)",
            "check_btn" => "Check",
            "installed_lbl" => "Installed:",
            "update_checking" => "Checking for updates...",
            "update_up_to_date" => "Library is up to date.",
            "update_available" => "Update available!",
            "update_updating" => "Updating library...",
            "about_build_by" => "Developed with ❤️ by Valnahrok",
            "about_support_btn" => "❤️ Support",
            "concurrent_lbl" => "Concurrent downloads:",
            "embed_cover_lbl" => "Fetch & embed cover art (audio only):",
            "canceled" => "Canceled",
            "paused" => "Paused",
            "loading_details" => "Loading details...",
            "safe" => "Safe",
            "stable" => "Stable",
            "high" => "High",
            "very_high" => "Very High",
            "toast_all_cancelled" => "All downloads canceled.",
            "toast_all_started" => "Download queue started.",
            "toast_file_open_failed" => "File could not be opened.",
            "toast_folder_open_failed" => "Folder could not be opened.",
            "toast_settings_saved" => "Settings saved!",
            "startup_check_ytdlp" => "Checking yt-dlp engine...",
            "startup_install_ytdlp" => "Installing yt-dlp...",
            "startup_update_ytdlp" => "Update available for yt-dlp...",
            "startup_check_ffmpeg" => "Checking FFmpeg...",
            "startup_install_ffmpeg" => "Downloading portable FFmpeg...",
            "startup_extract_ffmpeg" => "Extracting FFmpeg...",
            "startup_install_js" => "Downloading JS runtime (Deno) for YouTube...",
            "startup_init" => "Initializing app...",
            "startup_done" => "Installation complete!",
            "app_update_downloading_short" => "Downloading installer and verifying integrity...",
            "app_update_downloading_long" => {
                "Downloading update and verifying integrity... The app will restart automatically afterwards."
            }
            "app_update_ready" => "Ready for automatic installation",
            "app_update_release_notes" => "Release Notes",
            "app_update_whats_new" => "What's New (Release Notes)",
            "app_update_no_notes" => "No detailed release notes were provided for this release.",
            "app_update_later" => "Later",
            "app_update_loading_btn" => "Downloading...",
            "app_update_install_btn" => "Update & Restart",
            "app_update_installing_btn" => "Installing...",
            "app_update_uac_cancelled" => "Update cancelled or administrator approval declined.",
            "app_update_tab_title" => "App Update",
            "app_update_tab_desc" => {
                "Check for new versions of Val's YouTube Downloader and view saved patch notes."
            }
            "app_update_check_btn" => "Check for Updates",
            "app_update_checking" => "Checking for app updates...",
            "app_update_patchnotes_title" => "Saved Patch Notes",
            "app_update_badge_current" => "Current",
            "app_update_badge_new" => "New",
            _ => "",
        },
    }
}

pub fn tr_fetch_error(lang: Language, err: &str) -> String {
    match lang {
        Language::De => format!("Details konnten nicht geladen werden: {err}"),
        Language::En => format!("Failed to fetch details: {err}"),
    }
}

pub fn tr_download_error(lang: Language, err: &str) -> String {
    match lang {
        Language::De => format!("Download-Fehler: {err}"),
        Language::En => format!("Download error: {err}"),
    }
}

pub fn tr_update_finished(lang: Language, version: &str) -> String {
    match lang {
        Language::De => format!("Erfolgreich aktualisiert!\nNeue Version: v{version}"),
        Language::En => format!("Successfully updated!\nNew version: v{version}"),
    }
}

pub fn tr_update_error(lang: Language, error: &str) -> String {
    match lang {
        Language::De => format!("Aktualisierung fehlgeschlagen!\nFehler: {error}"),
        Language::En => format!("Update failed!\nError: {error}"),
    }
}

pub fn tr_app_update_available(lang: Language, version: &str) -> String {
    match lang {
        Language::De => format!("Update v{version} verfügbar"),
        Language::En => format!("Update v{version} available"),
    }
}

pub fn tr_app_update_ready_size(lang: Language, size_label: &str) -> String {
    match lang {
        Language::De => format!("Bereit zur automatischen Installation ({size_label})"),
        Language::En => format!("Ready for automatic installation ({size_label})"),
    }
}

pub fn tr_app_update_failed(lang: Language, error: &str) -> String {
    match lang {
        Language::De => format!("Update fehlgeschlagen: {error}"),
        Language::En => format!("Update failed: {error}"),
    }
}

pub fn tr_app_update_up_to_date(lang: Language, version: &str) -> String {
    match lang {
        Language::De => format!("Val's YouTube Downloader ist aktuell (v{version})."),
        Language::En => format!("Val's YouTube Downloader is up to date (v{version})."),
    }
}
