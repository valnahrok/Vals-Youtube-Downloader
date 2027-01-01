(() => {
  const TRANSLATIONS = {
    en: {
      nav_features: "Features",
      nav_formats: "Formats",
      nav_themes: "Themes",
      nav_why: "Why VYTD?",
      nav_download: "Download",
      badge_vibecoded: "100% Vibecoded",
      badge_stack: "Fast & Lightweight App",
      badge_platform: "Windows 10/11 • Free & Ad-Free",
      hero_title:
        'YouTube Music &amp; Videos.<br /><span class="text-gradient">Saved in One Click.</span>',
      hero_subtitle:
        "Val's YouTube Downloader (VYTD) saves single YouTube videos and full playlists straight to your PC as music (MP3, OGG) or video (MP4) — complete with matching album cover art, song info, and zero ads.",
      cta_download: "Download for Windows",
      cta_github: "View on GitHub",
      cta_kofi: "Support on Ko-fi",
      hero_note:
        "No login required • 100% ad-free & private on your PC • Automatic updates included",
      chip_formats: "MP3, OGG & Full HD Video",
      chip_cover: "Album Cover & Song Info Included",
      chip_updates: "Free, Private & Ad-Free",
      feat_eyebrow: "FEATURES",
      feat_title: "Simple, fast, and ready to go",
      feat_desc:
        "Forget shady converter websites and pop-up ads — just paste a link and save your favorite songs and videos neatly to your computer.",
      f1_title: "Single Videos & Full Playlists",
      f1_desc:
        "Paste any YouTube link — or click Insert Link to grab it straight from your clipboard. Works for single songs as well as entire playlists, showing live speed and progress.",
      f2_title: "Multiple Downloads at Once",
      f2_desc:
        "Download up to 3 files at the same time, pause or resume whenever you want, play finished tracks right from the list, or open their folder in one click.",
      f3_title: "Automatic Cover Art & Song Info",
      f3_desc:
        "Automatically finds matching album artwork and fills in the song title, artist, and album — ready for your phone, car, or music player right away.",
      f4_title: "Ready Out of the Box",
      f4_desc:
        "No complicated setup or manual downloads: on first launch, the app automatically sets up everything it needs in the background and keeps it up to date.",
      f5_title: "1-Click Updates & Changelog",
      f5_desc:
        "Lets you know automatically when a new version arrives, shows what's new in plain language, updates quietly in the background, and saves past release notes in Options.",
      f6_title: "3 Themes & English / German",
      f6_desc:
        "Automatically matches your Windows language on first start and comes with three clean looks you can switch anytime: Indigo, Dark, and Light.",
      fmt_eyebrow: "FORMATS & QUALITY",
      fmt_title: "Great-sounding music or crisp HD video — your choice",
      fmt_desc:
        "Pick your favorite format and quality once in Options. Every download is saved cleanly and ready to play on any device.",
      fmt_p1:
        "<strong>MP3 (Music):</strong> Works everywhere — phones, cars, and every music player. Choose <code>128</code>, <code>192</code>, or <code>320 kbps</code> with album cover included.",
      fmt_p2:
        "<strong>OGG (Music):</strong> Saves storage space while keeping great sound — choose <code>Normal</code>, <code>High</code>, or <code>Very High</code> with cover art.",
      fmt_p3:
        "<strong>MP4 (Video):</strong> Perfect for watching offline on your PC, tablet, or TV in sharp <code>HD (720p)</code> or <code>Full HD (1080p)</code>.",
      fmt_p4:
        '<strong>Clean Song Names:</strong> Automatically removes messy extras like "(Official Music Video)" so your library stays neat and tidy.',
      mock_fmt_title: "Format & Quality Preview",
      mock_fmt_sub: "Click through the formats VYTD supports",
      sim_ready: "Done",
      spec_codec_lbl: "File Type",
      spec_tags_lbl: "Cover & Song Info",
      spec_size_lbl: "Approx. Size (4 min)",
      spec_best_lbl: "Best For",
      themes_eyebrow: "APPEARANCE",
      themes_title: "Three Clean Themes",
      themes_desc:
        "Switch between Indigo, Dark, and Light anytime in Options and see the new look immediately.",
      theme_indigo: "Indigo",
      theme_dark: "Dark",
      theme_light: "Light",
      mini_placeholder: "Insert Link...",
      mini_insert: "Insert Link",
      why_eyebrow: "WHY VYTD?",
      why_title: "Made for Everyday Use. 100% Vibecoded.",
      why_desc:
        "Built from scratch as a 100% AI-assisted vibecoding project so saving YouTube music and videos feels fast, clean, and effortless.",
      why_1_t: "100% Vibecoded",
      why_1_d: "Built end-to-end with AI assistance",
      why_2_t: "Small & Snappy",
      why_2_d: "Starts instantly and stays super light",
      why_3_t: "No Ads or Login",
      why_3_d: "No pop-ups, no account, 100% private",
      why_4_t: "Zero Setup Hassle",
      why_4_d: "Gets everything ready automatically",
      why_5_t: "Always Up to Date",
      why_5_d: "1-click updates with saved patch notes",
      why_6_t: "English & German",
      why_6_d: "Matches your Windows language automatically",
      final_title: "Ready for fast, clean YouTube downloads?",
      final_desc:
        "This started as a personal project and turned out so clean that everyone is welcome to use it. Free, private, and made for Windows 10/11.",
      footer_love: "Developed with ❤️ by Valnahrok",
      footer_releases: "Releases",
    },
    de: {
      nav_features: "Features",
      nav_formats: "Formate",
      nav_themes: "Themes",
      nav_why: "Warum VYTD?",
      nav_download: "Download",
      badge_vibecoded: "100% Vibecoded",
      badge_stack: "Schnelle & schlanke App",
      badge_platform: "Windows 10/11 • Kostenlos & Werbefrei",
      hero_title:
        'YouTube Musik &amp; Videos.<br /><span class="text-gradient">Gespeichert mit einem Klick.</span>',
      hero_subtitle:
        "Mit Val's YouTube Downloader (VYTD) speicherst du einzelne YouTube-Videos und ganze Playlisten direkt als Musik (MP3, OGG) oder Video (MP4) auf deinem PC — inklusive passendem Album-Cover, Titel & Interpret und ganz ohne Werbung.",
      cta_download: "Für Windows herunterladen",
      cta_github: "Auf GitHub ansehen",
      cta_kofi: "Auf Ko-fi unterstützen",
      hero_note:
        "Kein Login nötig • 100 % werbefrei & privat auf deinem PC • Automatische Updates inklusive",
      chip_formats: "MP3, OGG & Video bis Full HD",
      chip_cover: "Album-Cover & Songinfos automatisch",
      chip_updates: "Kostenlos, privat & ohne Werbung",
      feat_eyebrow: "FEATURES",
      feat_title: "Einfach, schnell und sofort startklar",
      feat_desc:
        "Vergiss dubiose Converter-Seiten und nervige Pop-ups — Link einfügen und deine Lieblingssongs oder Videos sauber auf dem PC speichern.",
      f1_title: "Einzelne Videos & ganze Playlisten",
      f1_desc:
        "Füge einfach einen YouTube-Link ein – oder übernimm ihn mit einem Klick aus der Zwischenablage. Funktioniert für einzelne Songs genauso wie für komplette Playlisten.",
      f2_title: "Mehrere Downloads gleichzeitig",
      f2_desc:
        "Lade bis zu 3 Dateien parallel herunter, pausiere oder starte jederzeit neu, spiele fertige Titel direkt in der Liste an oder öffne sofort den Speicherordner.",
      f3_title: "Automatische Album-Cover & Songinfos",
      f3_desc:
        "Sucht automatisch das passende Album-Cover und trägt Titel, Künstler und Album sauber ein — sofort bereit für Handy, Auto oder Musik-Player.",
      f4_title: "Sofort startklar – ohne Einrichtung",
      f4_desc:
        "Kein Basteln und kein Nachinstallieren: Beim ersten Start richtet die App alles, was sie braucht, ganz von allein im Hintergrund ein.",
      f5_title: "1-Klick-Updates & Neuerungen",
      f5_desc:
        "Meldet sich automatisch bei neuen Versionen, zeigt dir kurz was neu ist, aktualisiert sich still im Hintergrund und speichert alle bisherigen Patchnotes in den Optionen.",
      f6_title: "3 Designs & Deutsch / Englisch",
      f6_desc:
        "Startet automatisch in deiner Windows-Sprache und bietet drei übersichtliche Designs, zwischen denen du jederzeit wechseln kannst: Indigo, Dunkel und Hell.",
      fmt_eyebrow: "FORMATE & QUALITÄT",
      fmt_title: "Starker Klang oder scharfes HD-Video — ganz wie du willst",
      fmt_desc:
        "Wähle dein Wunschformat und deine Qualität einmalig in den Optionen. Jede Datei wird sauber gespeichert und läuft sofort auf allen Geräten.",
      fmt_p1:
        "<strong>MP3 (Musik):</strong> Läuft überall — auf Handy, im Auto und jedem Musik-Player. Wählbar in <code>128</code>, <code>192</code> oder <code>320 kbps</code> inkl. Album-Cover.",
      fmt_p2:
        "<strong>OGG (Musik):</strong> Spart Speicherplatz bei richtig gutem Klang — wählbar in <code>Normal</code>, <code>Hoch</code> oder <code>Sehr Hoch</code> inkl. Cover.",
      fmt_p3:
        "<strong>MP4 (Video):</strong> Perfekt zum Offline-Schauen auf PC, Tablet oder Fernseher in gestochen scharfem <code>HD (720p)</code> oder <code>Full HD (1080p)</code>.",
      fmt_p4:
        '<strong>Saubere Songnamen:</strong> Entfernt lästige Zusätze wie „(Official Music Video)“ automatisch, damit deine Musiksammlung ordentlich bleibt.',
      mock_fmt_title: "Format- & Qualitäts-Vorschau",
      mock_fmt_sub: "Klicke durch die Formate, die VYTD unterstützt",
      sim_ready: "Fertig",
      spec_codec_lbl: "Dateityp",
      spec_tags_lbl: "Cover & Songinfos",
      spec_size_lbl: "Größe (~4 Min.)",
      spec_best_lbl: "Ideal für",
      themes_eyebrow: "ERSCHEINUNGSBILD",
      themes_title: "Drei aufgeräumte Designs",
      themes_desc:
        "Wechsle in den Optionen jederzeit zwischen Indigo, Dunkel und Hell und sieh die Vorschau sofort live.",
      theme_indigo: "Indigo",
      theme_dark: "Dunkel",
      theme_light: "Hell",
      mini_placeholder: "Link einfügen...",
      mini_insert: "Link einfügen",
      why_eyebrow: "WARUM VYTD?",
      why_title: "Gemacht für den Alltag. 100% Vibecoded.",
      why_desc:
        "Von Grund auf als 100 % KI-gestütztes Vibecoding-Projekt entstanden, damit das Speichern von YouTube-Musik und -Videos einfach Spaß macht.",
      why_1_t: "100% Vibecoded",
      why_1_d: "Komplett mit KI-Unterstützung entwickelt",
      why_2_t: "Klein & blitzschnell",
      why_2_d: "Startet sofort und bremst deinen PC nicht aus",
      why_3_t: "Ohne Werbung & Login",
      why_3_d: "Keine Pop-ups, kein Account, 100 % privat",
      why_4_t: "Kein Einrichten nötig",
      why_4_d: "Alles wird beim Start automatisch bereitgestellt",
      why_5_t: "Immer aktuell",
      why_5_d: "1-Klick-Updates inkl. gespeicherter Patchnotes",
      why_6_t: "Deutsch & Englisch",
      why_6_d: "Erkennt deine Windows-Sprache automatisch",
      final_title: "Bereit für schnelle, saubere YouTube-Downloads?",
      final_desc:
        "Ursprünglich als eigenes Projekt gestartet und so rund geworden, dass jeder es ausprobieren kann. Kostenlos, privat und gemacht für Windows 10/11.",
      footer_love: "Entwickelt mit ❤️ von Valnahrok",
      footer_releases: "Releases",
    },
  };

  const FORMAT_PRESETS = {
    mp3: {
      badge: "MP3",
      gradient: "linear-gradient(135deg, #8b2cf5, #00d4ff)",
      track: "Midnight Drive — Retrowave & Synthwave Mix",
      channel: "Neon Pulse Radio",
      duration: "3:48",
      codec: { en: "MP3 Music File", de: "MP3 Musikdatei" },
      tags: { en: "Cover & Info Automatic", de: "Cover & Titel automatisch" },
      best: { en: "Phone, Car & Players", de: "Handy, Auto & Musik-Player" },
      qualities: [
        { id: "128k", label: { en: "128 kbps", de: "128 kbps" }, size: "3.5 MB", est: "~3.8 MB" },
        { id: "192k", label: { en: "192 kbps", de: "192 kbps" }, size: "5.2 MB", est: "~5.7 MB" },
        { id: "320k", label: { en: "320 kbps", de: "320 kbps" }, size: "8.7 MB", est: "~9.5 MB" },
      ],
      defaultIndex: 2,
    },
    ogg: {
      badge: "OGG",
      gradient: "linear-gradient(135deg, #f97316, #7c3aed)",
      track: "Late Night Lo-Fi Beats to Code & Relax To",
      channel: "Chillhop Studio",
      duration: "4:15",
      codec: { en: "OGG Music File", de: "OGG Musikdatei" },
      tags: { en: "Cover & Info Automatic", de: "Cover & Titel automatisch" },
      best: { en: "Space-Saving Music", de: "Platzsparende Musik" },
      qualities: [
        { id: "128k", label: { en: "Normal", de: "Normal" }, size: "3.8 MB", est: "~3.6 MB" },
        { id: "192k", label: { en: "High", de: "Hoch" }, size: "5.8 MB", est: "~5.4 MB" },
        { id: "320k", label: { en: "Very High", de: "Sehr Hoch" }, size: "9.4 MB", est: "~9.0 MB" },
      ],
      defaultIndex: 1,
    },
    mp4: {
      badge: "MP4",
      gradient: "linear-gradient(135deg, #06b6d4, #1e3a8a)",
      track: "Tokyo Night Rain — Cyberpunk Streets Ambience",
      channel: "Soundstage Visuals",
      duration: "4:02",
      codec: { en: "MP4 Video File", de: "MP4 Videodatei" },
      tags: { en: "Video + Sound Ready", de: "Video + Ton fertig" },
      best: { en: "Offline Watching in HD", de: "Offline schauen in HD" },
      qualities: [
        { id: "720p", label: { en: "HD (720p)", de: "HD (720p)" }, size: "28.4 MB", est: "~28 MB" },
        { id: "1080p", label: { en: "Full HD (1080p)", de: "Full HD (1080p)" }, size: "52.6 MB", est: "~52 MB" },
      ],
      defaultIndex: 1,
    },
  };

  let currentLang = navigator.language && navigator.language.toLowerCase().startsWith("de") ? "de" : "en";
  let currentFormat = "mp3";
  let currentQualityIdx = FORMAT_PRESETS.mp3.defaultIndex;

  const langBtn = document.getElementById("lang-toggle");
  const qualityPillsEl = document.getElementById("quality-pills");
  const simThumbArtEl = document.getElementById("sim-thumb-art");
  const simBadgeEl = document.getElementById("sim-badge");
  const simTrackEl = document.getElementById("sim-track");
  const simDetailsEl = document.getElementById("sim-details");
  const specCodecEl = document.getElementById("spec-codec");
  const specTagsEl = document.getElementById("spec-tags");
  const specSizeEl = document.getElementById("spec-size");
  const specBestEl = document.getElementById("spec-best");
  const miniWindowEl = document.getElementById("mini-theme-window");

  function renderFormatPreview() {
    const preset = FORMAT_PRESETS[currentFormat] || FORMAT_PRESETS.mp3;
    const q = preset.qualities[currentQualityIdx] || preset.qualities[0];

    if (qualityPillsEl) {
      qualityPillsEl.innerHTML = "";
      preset.qualities.forEach((item, idx) => {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "quality-pill" + (idx === currentQualityIdx ? " active" : "");
        btn.textContent = item.label[currentLang];
        btn.addEventListener("click", () => {
          currentQualityIdx = idx;
          renderFormatPreview();
        });
        qualityPillsEl.appendChild(btn);
      });
    }

    if (simThumbArtEl) simThumbArtEl.style.background = preset.gradient;
    if (simBadgeEl) simBadgeEl.textContent = preset.badge;
    if (simTrackEl) simTrackEl.textContent = preset.track;
    if (simDetailsEl) {
      simDetailsEl.textContent = `${preset.duration} · ${q.size} · ${preset.badge} · ${q.id} · ${preset.channel}`;
    }
    if (specCodecEl) specCodecEl.textContent = preset.codec[currentLang];
    if (specTagsEl) specTagsEl.textContent = preset.tags[currentLang];
    if (specSizeEl) specSizeEl.textContent = q.est;
    if (specBestEl) specBestEl.textContent = preset.best[currentLang];
  }

  function applyLanguage(lang) {
    currentLang = lang;
    document.documentElement.lang = lang;
    if (langBtn) langBtn.textContent = lang.toUpperCase();

    const dict = TRANSLATIONS[lang];
    document.querySelectorAll("[data-i18n]").forEach((el) => {
      const key = el.getAttribute("data-i18n");
      if (key && dict[key]) {
        el.innerHTML = dict[key];
      }
    });
    renderFormatPreview();
  }

  if (langBtn) {
    langBtn.addEventListener("click", () => {
      applyLanguage(currentLang === "en" ? "de" : "en");
    });
  }

  document.querySelectorAll(".seg-tab").forEach((tab) => {
    tab.addEventListener("click", () => {
      document.querySelectorAll(".seg-tab").forEach((t) => t.classList.remove("active"));
      tab.classList.add("active");
      currentFormat = tab.getAttribute("data-fmt") || "mp3";
      currentQualityIdx = FORMAT_PRESETS[currentFormat].defaultIndex;
      renderFormatPreview();
    });
  });

  document.querySelectorAll(".theme-card").forEach((card) => {
    card.addEventListener("click", () => {
      document.querySelectorAll(".theme-card").forEach((c) => c.classList.remove("active"));
      card.classList.add("active");
      const mode = card.getAttribute("data-theme-preview") || "indigo";
      if (miniWindowEl) {
        miniWindowEl.className = `mini-window is-${mode}`;
      }
    });
  });

  // Hydrate live version & direct installer download link from GitHub Releases API
  async function hydrateLatestRelease() {
    try {
      const res = await fetch(
        "https://api.github.com/repos/valnahrok/Vals-Youtube-Downloader/releases/latest",
        { headers: { Accept: "application/vnd.github+json" } }
      );
      if (!res.ok) return;
      const rel = await res.json();
      if (!rel || !rel.tag_name) return;

      const tag = rel.tag_name.startsWith("v") ? rel.tag_name : `v${rel.tag_name}`;
      document.querySelectorAll("[data-version-label], [data-version-meta]").forEach((el) => {
        el.textContent = tag;
      });

      const exeAsset = Array.isArray(rel.assets)
        ? rel.assets.find(
            (a) => typeof a.name === "string" && a.name.toLowerCase().endsWith(".exe")
          )
        : null;
      if (exeAsset && exeAsset.browser_download_url) {
        document.querySelectorAll("[data-download-link]").forEach((a) => {
          a.setAttribute("href", exeAsset.browser_download_url);
        });
      }
    } catch {
      // Static fallback links remain active
    }
  }

  // Smooth scroll reveal
  const observer = new IntersectionObserver(
    (entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) {
          entry.target.classList.add("is-visible");
          observer.unobserve(entry.target);
        }
      });
    },
    { threshold: 0.12 }
  );
  document.querySelectorAll(".reveal").forEach((el) => observer.observe(el));

  applyLanguage(currentLang);
  hydrateLatestRelease();
})();
