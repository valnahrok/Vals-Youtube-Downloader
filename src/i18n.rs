use crate::settings::Language;

include!(concat!(env!("OUT_DIR"), "/i18n_generated.rs"));

/// Zero-allocation compile-time static locale table backed by `locales/*.json`.
#[inline]
pub const fn t(lang: Language) -> &'static Strings {
    strings(lang)
}

#[inline]
fn fmt1(template: &str, key: &str, value: &str) -> String {
    template.replace(key, value)
}

#[allow(clippy::literal_string_with_formatting_args)]
const PH_ERROR: &str = "{error}";
#[allow(clippy::literal_string_with_formatting_args)]
const PH_VERSION: &str = "{version}";
#[allow(clippy::literal_string_with_formatting_args)]
const PH_SIZE: &str = "{size}";

pub fn tr_fetch_error(lang: Language, err: &str) -> String {
    fmt1(t(lang).err_fetch_tpl, PH_ERROR, err)
}

pub fn tr_download_error(lang: Language, err: &str) -> String {
    fmt1(t(lang).err_download_tpl, PH_ERROR, err)
}

pub fn tr_update_finished(lang: Language, version: &str) -> String {
    fmt1(t(lang).ytdlp_finished_tpl, PH_VERSION, version)
}

pub fn tr_update_error(lang: Language, error: &str) -> String {
    fmt1(t(lang).ytdlp_error_tpl, PH_ERROR, error)
}

pub fn tr_app_update_available(lang: Language, version: &str) -> String {
    fmt1(t(lang).updater_available_tpl, PH_VERSION, version)
}

pub fn tr_app_update_ready_size(lang: Language, size_label: &str) -> String {
    fmt1(t(lang).updater_ready_size_tpl, PH_SIZE, size_label)
}

pub fn tr_app_update_failed(lang: Language, error: &str) -> String {
    fmt1(t(lang).updater_failed_tpl, PH_ERROR, error)
}

pub fn tr_app_update_up_to_date(lang: Language, version: &str) -> String {
    fmt1(t(lang).updater_up_to_date_tpl, PH_VERSION, version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn locale_json_files_have_matching_keys_and_at_most_five_patchnotes() {
        let en_raw = include_str!("../locales/en.json");
        let de_raw = include_str!("../locales/de.json");
        let en: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(en_raw).expect("valid en.json");
        let de: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(de_raw).expect("valid de.json");

        let en_keys: BTreeSet<&str> = en.keys().map(String::as_str).collect();
        let de_keys: BTreeSet<&str> = de.keys().map(String::as_str).collect();
        assert_eq!(en_keys, de_keys, "en.json and de.json keys must match 1:1");

        for (file_label, map) in [("en.json", &en), ("de.json", &de)] {
            for (k, v) in map {
                if k == "patchnotes" {
                    let arr = v.as_array().expect("patchnotes must be an array");
                    assert!(
                        !arr.is_empty() && arr.len() <= 5,
                        "{file_label}: patchnotes must contain 1..=5 entries (got {})",
                        arr.len()
                    );
                    continue;
                }
                let s = v.as_str().expect("string value in locale json");
                assert!(!s.trim().is_empty(), "empty value in {file_label} for {k}");
            }
        }

        let en_notes = patchnotes(Language::En);
        let de_notes = patchnotes(Language::De);
        assert_eq!(
            en_notes.len(),
            en["patchnotes"].as_array().unwrap().len(),
            "en patchnotes should not be silently truncated"
        );
        assert_eq!(en_notes.len(), de_notes.len());
        for (e, d) in en_notes.iter().zip(de_notes.iter()) {
            assert_eq!(e.tag, d.tag);
            assert_eq!(e.date, d.date);
            assert!(!e.items.is_empty() && !d.items.is_empty());
        }

        for lang in [Language::En, Language::De] {
            let s = t(lang);
            assert!(s.err_fetch_tpl.contains(PH_ERROR));
            assert!(s.err_download_tpl.contains(PH_ERROR));
            assert!(s.ytdlp_error_tpl.contains(PH_ERROR));
            assert!(s.updater_failed_tpl.contains(PH_ERROR));
            assert!(s.ytdlp_finished_tpl.contains(PH_VERSION));
            assert!(s.updater_available_tpl.contains(PH_VERSION));
            assert!(s.updater_up_to_date_tpl.contains(PH_VERSION));
            assert!(s.updater_ready_size_tpl.contains(PH_SIZE));
        }
    }

    #[test]
    fn i18n_formatters_interpolate_cleanly_for_both_languages() {
        assert_eq!(
            tr_app_update_available(Language::De, "1.2.0"),
            "Update v1.2.0 verfügbar"
        );
        assert_eq!(
            tr_app_update_available(Language::En, "1.2.0"),
            "Update v1.2.0 available"
        );
        assert_eq!(
            tr_app_update_up_to_date(Language::De, "1.1.0"),
            "Val's YouTube Downloader ist aktuell (v1.1.0)."
        );
        assert_eq!(
            tr_app_update_up_to_date(Language::En, "1.1.0"),
            "Val's YouTube Downloader is up to date (v1.1.0)."
        );
        assert!(tr_app_update_ready_size(Language::De, "7.5 MB").contains("7.5 MB"));
        assert!(tr_app_update_ready_size(Language::En, "7.5 MB").contains("7.5 MB"));
        assert!(tr_fetch_error(Language::En, "timeout").contains("timeout"));
        assert!(tr_download_error(Language::De, "aborted").contains("aborted"));
        assert!(tr_update_finished(Language::En, "2027.01.01").contains("2027.01.01"));
        assert!(tr_update_error(Language::De, "network").contains("network"));
        assert!(tr_app_update_failed(Language::En, "404").contains("404"));
    }
}
