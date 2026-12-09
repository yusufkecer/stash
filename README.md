<div align="center">

<img src="src-tauri/icons/128x128.png" width="84" height="84" alt="Stash Logo" />

# Stash

**Modern, ultra-lightweight, 100% offline Windows desktop sticky notes.**  
Built with **Rust + Tauri v2**, **React 19 + TypeScript + Tailwind CSS v4**, **TipTap v3**, and **SQLite (WAL)**.

<p>
  <a href="#-english"><strong>English</strong></a>
  &nbsp;·&nbsp;
  <a href="#-türkçe"><strong>Türkçe</strong></a>
</p>

<p>
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%2010%2F11-0078D4?style=flat-square" />
  <img alt="Offline" src="https://img.shields.io/badge/offline-100%25%20local-10B981?style=flat-square" />
  <img alt="Stack" src="https://img.shields.io/badge/stack-Tauri%20v2%20%2B%20Rust%20%2B%20React-F59E0B?style=flat-square" />
  <img alt="License" src="https://img.shields.io/badge/license-MIT-64748B?style=flat-square" />
</p>

</div>

---

## 🇬🇧 English

**Stash** is a fast, distraction-free sticky notes workspace designed for Windows desktops. It pairs native Windows Acrylic/Mica glass windows with a rich TipTap editor, multi-page note tabs, edge docking, global capture shortcuts, and zero cloud dependencies — all your notes live locally in SQLite.

### Key Features

#### Modern Glass Interface & Window Controls
- **Native Windows Vibrancy:** Frameless, shadow-framed glass windows powered by Windows Acrylic/Mica (`window-vibrancy`) with adjustable opacity and zero heavy CSS blur overhead.
- **Hover-Reveal Chrome:** Titlebar and formatting controls stay out of your way until you hover.
- **8 Curated Themes:** Amber, Sage, Sky, Lavender, Rose, Pearl, Graphite, and Midnight. New notes cycle colors automatically while the Notes Hub keeps its own independent theme.
- **Pin, Lock & Roll-Up:** Always on Top (Pin), Read-only Lock (`Ctrl+L`), and Collapse to Titlebar (`Ctrl+M` or double-click header).
- **Side Note (Edge Docking):** Dock any note — or all open notes at once across multi-monitor setups — as a slim vertical tab along the left or right screen edge; drag vertically to reposition or click to expand.
- **Smooth Font Scaling:** Zoom text per note (`Ctrl + Scroll` / `Ctrl + 0`) or across all notes in bulk from the Hub.

#### Rich WYSIWYG Editor & Smart Productivity
- **TipTap v3 Editor:** Headings (`H2`), Bold, Italic, Strikethrough, Inline Code, Text Color, Title Color, Multicolor Highlights, Bullet Lists, and Interactive Nested Checklists.
- **Checklist Progress & Clear Completed:** Automatic completion badge (`3/5`) with a hairline progress bar on notes and Hub cards, plus an undoable **Clear Completed** action that safely protects unchecked nested subtasks.
- **12-Language Syntax Highlighting:** Lightweight `lowlight` code blocks with instant automatic code detection on paste.
- **Smart Paste & Drag-and-Drop:** Paste screenshots (`Ctrl+V`) stored locally in `attachments/`, drop images, or drop files/folders to create clickable **File Chips**.
- **Multi-Page Note Tabs:** Keep up to **3 pages/tabs** inside a single sticky note with inline double-click renaming.
- **Tags & Autocomplete:** Organize notes with `#tags`, Turkish-aware case normalization, cross-note tag suggestions, and 1-click Hub tag filtering.
- **1-Click Copy & Corner Clear/Delete Menu:** Copy note content with visual feedback (even in read-only mode), or use the bottom-right corner menu to clear content (undoable with `Ctrl+Z`), clear completed tasks, or move to Trash.

#### Speed, Search & Automation
- **Quick Command Palette (`Ctrl + K`):** Spotlight-style keyboard launcher in both Notes and Hub to jump to any note, filter by `#tag`, create templates, switch language, or run quick window actions.
- **Ready-Made Templates:** Spin up *Daily Plan*, *Meeting Notes*, *Code / Snippet*, or *Quick Checklist* notes in one click.
- **Global Clipboard Capture (`Alt + Shift + V`):** Turn clipboard text, code snippets, or screenshots into a new sticky note from anywhere in Windows without interfering with `Ctrl+Shift+V` or `AltGr+V`.
- **In-Note Search (`Ctrl + F`):** Live cross-mark search with inline match highlighting, active match navigation (`Enter` / `Shift+Enter`), and match counter.
- **Reminders & Native Notifications:** Quick presets (15m, 1h, 3h, Tomorrow 09:00) or custom date/time with native Windows notifications.
- **Central Notes Hub:** Manage Active, Archive, and Trash sections, search across all titles/tabs/tags, apply bulk opacity/font/docking settings, toggle Windows Autostart, and switch UI language live (**EN / TR**).

#### Reliability, Local Storage & Security
- **100% Local & Offline:** Stored in `%APPDATA%\Stash\` (`stash.db` in SQLite WAL mode, `attachments/`, and `backups/`).
- **Automatic Daily Backups:** Quietly writes atomic daily JSON snapshots to `%APPDATA%\Stash\backups\` and retains the last 7 days, alongside manual Markdown/JSON export and non-destructive timestamp-aware JSON import.
- **Single-Instance & System Tray:** Prevents duplicate background processes; closing all windows keeps Stash ready in the Windows System Tray.
- **Defense-in-Depth Hardening:** Strips spoofed or entity-encoded `file-chip` HTML on paste, blocks UNC/mixed-slash network paths and NTFS ADS streams, validates external URL schemes (`http`/`https`/`mailto`), and enforces user confirmation in both UI and Rust for executable/shell file extensions.

### Keyboard Shortcuts

| Shortcut | Scope | Action |
| :--- | :--- | :--- |
| `Ctrl + Shift + N` | Global (Windows) | Create & open a new sticky note |
| `Alt + Shift + V` | Global (Windows) | Create a sticky note from clipboard (text, code, or screenshot) |
| `Ctrl + K` | Note & Hub | Open Quick Command Palette |
| `Ctrl + F` | Note & Hub | Find in active note / Focus Hub search |
| `Ctrl + N` | Note & Hub | Create a new sticky note |
| `Ctrl + L` | Note | Toggle Read-only Lock |
| `Ctrl + M` | Note | Collapse / Expand to titlebar |
| `Ctrl + Scroll` / `Ctrl + 0` | Note | Adjust / Reset font size |
| `Ctrl + B` / `I` | Note Editor | Bold / Italic |

### Development & Build

```powershell
# Install frontend dependencies
npm install

# Run frontend unit & integration tests (Vitest + React Testing Library)
npm test

# Type-check & build frontend bundles
npm run build

# Run Rust backend & SQLite unit tests
cd src-tauri && cargo test

# Launch desktop app in dev mode
npm run tauri dev

# Build the Windows setup (NSIS, *-setup.exe)
npm run tauri build
```

### CI & Releases (GitHub Actions)

[`.github/workflows/ci-build.yml`](.github/workflows/ci-build.yml) runs on every push to `main`, pull request, and manual dispatch:
1. Executes frontend tests (`npm test`), TypeScript/Vite build (`npm run build`), and Rust unit tests (`cargo test`).
2. Builds the NSIS setup (`Stash_<version>_x64-setup.exe`) on `windows-latest` and uploads it as a workflow artifact.
3. Publishes a GitHub Release with the setup when a `v*` tag is pushed. Bump the version in `package.json` (`tauri.conf.json` reads it from there) and in `src-tauri/Cargo.toml`; the tag must match it, e.g. version `0.3.0` → `git tag v0.3.0 && git push origin v0.3.0`.
4. To update, quit Stash from the tray icon, then run the new setup over the installed one: notes and settings stay, and the notes that were open come back. (A running Stash is closed by the setup, which can cut off the last moment of typing.) When moving from a standalone `stash.exe` to the setup, delete the old `stash.exe` afterwards, so sign-in autostart keeps pointing at the installed app.

---

## 🇹🇷 Türkçe

<details open>
<summary><strong>Türkçe Dokümantasyonu Göster / Gizle</strong></summary>

<br />

**Stash**, Windows masaüstü için geliştirilmiş hızlı, sade ve **%100 çevrimdışı (yerel)** çalışan modern yapışkan not uygulamasıdır. Yerel Windows Acrylic/Mica cam pencerelerini zengin TipTap editörü, çoklu sayfa sekmeleri, kenara sabitleme (Side Note) ve global yakalama kısayollarıyla birleştirir — hiçbir bulut servisine ihtiyaç duymaz.

### Öne Çıkan Özellikler

#### Modern Cam Arayüz & Pencere Kontrolleri
- **Yerel Windows Cam Efekti:** Ağır CSS blur yerine Windows 10/11 Acrylic/Mica (`window-vibrancy`) destekli, ayarlanabilir opaklıklı çerçevesiz pencereler.
- **Hover ile Beliren Sessiz Arayüz:** Üst başlık çubuğu ve alt formatlama barı yalnızca fareyle üzerine gelindiğinde görünür.
- **8 Özenli Renk Teması:** Kehribar, Adaçayı, Gökyüzü, Lavanta, Gül, İnci, Grafit ve Gece. Yeni notlar otomatik renk döngüsüyle açılırken, Not Yöneticisi (Hub) kendi bağımsız ana temasını korur.
- **Sabitle, Kilitle & Daralt:** Her Zaman Üstte (Pin), Salt-Okunur Kilit (`Ctrl+L`) ve başlık çubuğuna Daraltma (`Ctrl+M` veya başlığa çift tık).
- **Side Note (Kenara Sabitleme):** İstediğin notu — veya çoklu monitörde tüm açık notları kendi ekranlarında — sol/sağ kenara ince dikey sekme olarak sabitle; sürükleyerek dikey konumlandır, tıklayarak aç.
- **Akıcı Yazı Boyutu:** `Ctrl + Scroll` / `Ctrl + 0` ile tekil notta veya Hub üzerinden tüm notlarda toplu yazı boyutu ve opaklık ayarı.

#### Zengin Editör & Üretkenlik
- **TipTap v3 Editörü:** Başlık (`H2`), Kalın, İtalik, Üstü Çizili, Satır İçi Kod, Yazı Rengi, Başlık Rengi, Çoklu Vurgu Renkleri, Madde İşareti ve İç İçe Kontrol Listeleri.
- **Checklist İlerleme Rozeti & Tamamlananları Temizle:** Görev içeren notlarda ve Hub kartlarında `3/5` ilerleme rozeti + tamamlanmamış alt görevleri koruyarak biten maddeleri temizleyen (ve `Ctrl+Z` ile geri alınabilen) aksiyon.
- **12 Dilde Kod Vurgulama:** Hafif `lowlight` kod blokları ve yapıştırırken otomatik kod algılama.
- **Smart Paste & Dosya Çipleri:** `Ctrl+V` ile ekran görüntüsü yapıştırma (`attachments/` içine yerel kayıt) ve dosya/klasör sürükleyip bırakarak tıklanabilir dosya kısayol çipleri oluşturma.
- **Çoklu Sekmeli Notlar (Note Tabs):** Tek bir yapışkan not penceresi içinde **3 sayfaya kadar** sekme ve çift tıkla sekme adı düzenleme.
- **Etiketler (`#tags`) & Otomatik Öneri:** Türkçe karakter uyumlu (`İ`→`i`, `I`→`ı`) etiket ekleme, diğer notlardan otomatik tamamlama ve Hub'da tek tıkla etiket filtreleme.
- **Tek Tıkla Kopyala & Köşe Temizle/Sil Menüsü:** Kilitli modda dahi içeriği panoya kopyalama; sağ alt köşeden geri alınabilir **İçeriği Temizle**, **Tamamlananları Temizle** veya **Notu Sil**.

#### Hız, Arama & Otomasyon
- **Hızlı Komut Paleti (`Ctrl + K`):** Not içinde veya Hub'da anında not ara/aç, `#etiket` filtrele, hazır şablon oluştur, dil değiştir veya pencere aksiyonu çalıştır.
- **Hazır Not Şablonları:** Tek tıkla *Günlük Plan*, *Toplantı Notu*, *Kod / Snippet* veya *Hızlı Checklist* oluştur.
- **Global Pano Yakalama (`Alt + Shift + V`):** Windows'ta neredeysen panodaki metni, kodu veya ekran görüntüsünü tek kısayolla anında yeni yapışkan nota dönüştür (`Ctrl+Shift+V` veya `AltGr+V` kısayollarını bozmaz).
- **Not İçi Arama (`Ctrl + F`):** Stil/işaretler arası eşleşme bulma, canlı sarı/turuncu vurgulama, eşleşme sayacı (`1/4`) ve `Enter` / `Shift+Enter` ile geçiş.
- **Hatırlatıcılar & Yerel Bildirimler:** Hazır kısayollar (15 dk, 1 sa, 3 sa, Yarın 09:00) veya özel tarih/saat ile yerel Windows bildirimleri.
- **Merkezi Not Yöneticisi (Hub):** Aktif / Arşiv / Çöp sekmeleri, tüm sekme ve etiketlerde anlık arama, toplu görünüm/sabitleme ayarları, Windows ile otomatik başlatma ve canlı **TR / EN** dil değişimi.

#### Güvenilirlik, Yerel Depolama & Güvenlik
- **%100 Yerel Depolama:** Tüm veriler `%APPDATA%\Stash\` altında tutulur (`stash.db` SQLite WAL modu, `attachments/` ve `backups/`).
- **Otomatik Günlük Yerel Yedekleme:** Her gün sessizce `%APPDATA%\Stash\backups\` içine atomik JSON yedeği alır ve son 7 günü otomatik korur; buna ek olarak manuel Markdown/JSON dışa aktarma ve tarih-duyarlı güvenli JSON içe aktarma sunar.
- **Tekil Oturum (Single-Instance) & Sistem Tepsisi:** Çift uygulama açılmasını engeller; tüm pencereler kapatıldığında tepside sessizce hazır bekler.
- **Katmanlı Güvenlik:** Yapıştırılan HTML'deki sahte/entity-kodlanmış `file-chip` enjeksiyonlarını temizler, UNC/karışık slaş ağ yollarını ve NTFS ADS akışlarını engeller, bağlantı protokollerini (`http`/`https`/`mailto`) doğrular ve çalıştırılabilir dosya türlerinde hem arayüzde hem Rust tarafında kullanıcı onayı zorunlu kılar.

### Kısayollar

| Kısayol | Kapsam | İşlev |
| :--- | :--- | :--- |
| `Ctrl + Shift + N` | Global (Windows) | Yeni yapışkan not oluştur ve aç |
| `Alt + Shift + V` | Global (Windows) | Panodaki metin, kod veya ekran görüntüsünden not oluştur |
| `Ctrl + K` | Not & Hub | Hızlı Komut Paletini aç |
| `Ctrl + F` | Not & Hub | Not içinde ara / Hub aramasına odaklan |
| `Ctrl + N` | Not & Hub | Yeni not oluştur |
| `Ctrl + L` | Not | Salt-okunur kilidi aç / kapat |
| `Ctrl + M` | Not | Başlık çubuğuna daralt / genişlet |
| `Ctrl + Scroll` / `Ctrl + 0` | Not | Yazı boyutunu değiştir / sıfırla |
| `Ctrl + B` / `I` | Not Editörü | Kalın / İtalik |

### Geliştirme Komutları

```powershell
npm install              # Bağımlılıkları kur
npm test                 # Frontend testlerini çalıştır (Vitest)
npm run build            # TypeScript + Vite üretim derlemesi
cd src-tauri; cargo test # Rust backend & SQLite testleri
npm run tauri dev        # Geliştirme modunda başlat
npm run tauri build      # Windows kurulumunu (NSIS) derle
```

</details>

---

<div align="center">
  <sub>MIT License · Built for speed, privacy, and calm focus.</sub>
</div>
