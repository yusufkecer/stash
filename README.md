<div align="center">

<img src="src-tauri/icons/128x128.png" width="84" height="84" alt="Stash logo" />

# Stash

**Light, fully offline sticky notes for Windows and macOS.**

<p>
  <a href="https://github.com/yusufkecer/stash/releases/latest"><strong>Download</strong></a>
  &nbsp;·&nbsp;
  <a href="#english">English</a>
  &nbsp;·&nbsp;
  <a href="#türkçe">Türkçe</a>
</p>

<p>
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%2010%2F11%20%7C%20macOS%2011%2B-0078D4?style=flat-square" />
  <img alt="Offline" src="https://img.shields.io/badge/data-100%25%20local-10B981?style=flat-square" />
  <img alt="Stack" src="https://img.shields.io/badge/Tauri%202%20%C2%B7%20Rust%20%C2%B7%20React-F59E0B?style=flat-square" />
  <img alt="License" src="https://img.shields.io/badge/license-MIT-64748B?style=flat-square" />
</p>

<img src="docs/screenshots/desktop.png" alt="Stash notes on the desktop: a checklist, a note with pages, a code snippet, a collapsed note and a note opened beside the right screen edge" width="100%" />

</div>

---

## English

Stash puts small, frameless notes on your desktop: checklists, code, screenshots, links to files.
Notes can sit anywhere, shrink to a title, or tuck into a slim tab on the edge of the screen.
Everything is stored on your own computer; there is no account and no cloud.

### Install

#### Windows

1. Download `Stash_<version>_x64-setup.exe` from the [latest release](https://github.com/yusufkecer/stash/releases/latest).
2. Run it. It installs for your user only and needs no administrator rights.
   Windows may show *"Windows protected your PC"* because the setup is not code-signed:
   choose **More info → Run anyway**.
3. Stash starts in the system tray. Open the Hub from the tray icon, or press `Ctrl + Shift + N` for a new note.

#### macOS (Apple Silicon & Intel Universal)

Requires **macOS 11 (Big Sur)** or later.

1. Download `Stash_<version>_universal.dmg` from the [latest release](https://github.com/yusufkecer/stash/releases/latest).
2. Open the DMG and drag **Stash** into **Applications**.
3. **First launch (unsigned build):** Because the app is not code-signed or notarized with an Apple Developer certificate, macOS Gatekeeper may block the first launch. Either:
   - Open **System Settings → Privacy & Security** (macOS 13+) or **System Preferences → Security & Privacy** (macOS 11–12), scroll down, and click **Open Anyway**, or
   - Remove the quarantine flag in Terminal:
     ```bash
     xattr -cr /Applications/Stash.app
     ```
4. Stash runs in the menu bar. Open the Hub from the menu bar icon, or press `⌃⌥N` (`Ctrl + Option + N`) for a new note.

**Updating:**
- **Windows:** quit Stash from the tray icon, then run the new setup over the installed one. Your notes and settings stay, and the notes that were open come back. Coming from a standalone `stash.exe`? Delete the old exe after installing, so *Start automatically with Windows* keeps pointing at the installed app.
- **macOS:** quit Stash from the menu bar, then open the new DMG and replace **Stash** in **Applications**. Your notes and settings are preserved.

### Features

**Notes**
- A rich editor: headings, bold, italic, strikethrough, inline code, text and highlight colors, lists and nested checklists.
- Code blocks with syntax highlighting for 12 languages, detected automatically when you paste code.
- Paste screenshots with `Ctrl + V` (`⌘V` on macOS); drop files or folders in as clickable chips.
- Up to **5 pages** (tabs) in one note.
- `#tags` with suggestions from your other notes.
- Checklist progress (`3/5`) and a *Clear completed* action that can be undone.
- Reminders with native desktop notifications.
- Search inside a note with `Ctrl + F` (`⌘F` on macOS).
- Hide a note behind a blur with the eye button: show it when you need it, and it hides again when you click away. The Hub shows hidden notes without their text. This keeps a note off your screen; it does not encrypt it.

**Windows**
- 8 color themes, adjustable opacity and text size, native translucent glass (Windows Mica/Acrylic and macOS vibrancy).
- Controls stay hidden until you point at the note.
- Pin a note on top, lock it read-only, or collapse it to a slim title pill.
- Resize a note from any border or corner.

**Edge docking**
- Dock a note to the left, right or top edge of the screen. It becomes a slim tab there.
- Click the tab to open the note beside the edge; several notes can be open side by side on one edge.
- Notes opened beside an edge can be resized, and keep that size.
- Dock every open note at once from the Hub, across all your monitors.

**The Hub**

<img src="docs/screenshots/hub.png" alt="The Stash Hub listing notes with tags, checklist progress and page counts" width="100%" />

- All notes in one place, with Active, Archive and Trash.
- Search across every title, page and tag; filter by tag in one click.
- Change opacity, text size or docking for all notes at once.
- Start automatically at login, switch the language (English / Türkçe), back up, import and export.
- Starting Stash from its shortcut or Dock icon opens the Hub; signing in brings back the notes you left open.

**Speed**
- A command palette (`Ctrl + K` / `⌘K`) to jump to any note, filter by tag, create from a template, or run window actions.
- Templates: daily plan, meeting notes, code snippet, quick checklist.
- Capture the clipboard (text, code or a screenshot) as a new note from anywhere with `Alt + Shift + V` (`⌃⌥V` on macOS).

### Keyboard shortcuts

| Windows | macOS | Where | What it does |
| :--- | :--- | :--- | :--- |
| `Ctrl + Shift + N` | `⌃⌥N` | Anywhere | New note |
| `Alt + Shift + V` | `⌃⌥V` | Anywhere | New note from the clipboard |
| `Ctrl + K` | `⌘K` | Note, Hub | Command palette |
| `Ctrl + F` | `⌘F` | Note, Hub | Search in the note / search the Hub |
| `Ctrl + N` | `⌘N` | Note, Hub | New note |
| `Ctrl + L` | `⌘L` | Note | Lock / unlock (read-only) |
| `Ctrl + M` | `⌘⇧M` | Note | Collapse / expand |
| `Esc` | `Esc` | Note beside an edge | Tuck it back into its tab |
| `Ctrl + Scroll` / `Ctrl + +` / `Ctrl + -` / `Ctrl + 0` | `⌘ + Scroll` / `⌘+` / `⌘-` / `⌘0` / Trackpad pinch | Note | Text size / reset |
| `Ctrl + B` / `Ctrl + I` | `⌘B` / `⌘I` | Editor | Bold / italic |

### Your data

| What | Windows | macOS |
| :--- | :--- | :--- |
| Notes database (SQLite) | `%APPDATA%\Stash\stash.db` | `~/Library/Application Support/Stash/stash.db` |
| Pasted images | `%APPDATA%\Stash\attachments\` | `~/Library/Application Support/Stash/attachments/` |
| Daily backups (last 7 days, JSON) | `%APPDATA%\Stash\backups\` | `~/Library/Application Support/Stash/backups/` |
| App install location | `%LOCALAPPDATA%\Stash\` | `/Applications/Stash.app` |

Notes never leave your computer. Export to Markdown or JSON, or import a JSON backup, from the Hub.
Uninstalling on Windows keeps your notes unless you tick *Delete application data*. On macOS, removing `Stash.app` keeps `~/Library/Application Support/Stash` intact.

### Development

Requirements: Node.js 22, Rust (stable), and the [Tauri 2 prerequisites](https://tauri.app/start/prerequisites/) for your platform. On macOS, install the Xcode Command Line Tools (`xcode-select --install`).

```bash
npm install
npm run tauri dev                               # run the app
npm test                                        # frontend tests (Vitest)
cargo test --manifest-path src-tauri/Cargo.toml # backend tests (Rust + SQLite)
npm run tauri build                             # build installer for the current OS (NSIS on Windows, DMG on macOS)
```

To build a universal macOS DMG (Apple Silicon + Intel) on macOS:

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run tauri build -- --target universal-apple-darwin
```

`npm run dev` alone serves the windows in a browser with sample data (`/hub.html`, `/note.html?id=…`).

**Releases.** [GitHub Actions](.github/workflows/ci-build.yml) runs tests on Windows and macOS and builds both the Windows NSIS setup and the universal macOS DMG on every push.
To publish a release, set the same version in `package.json` and `src-tauri/Cargo.toml`,
then push a matching tag: `git tag v0.3.2`, `git push origin v0.3.2`.
The workflow refuses a tag that does not match the version.

**Screenshots** come from [`docs/screenshots/scene.html`](docs/screenshots/scene.html), which lays the app's pages out with sample notes.

---

## Türkçe

Stash masaüstüne küçük, çerçevesiz notlar koyar: yapılacaklar listesi, kod, ekran görüntüsü, dosya bağlantıları.
Notlar istediğin yerde durabilir, başlığına kadar daralabilir ya da ekran kenarında ince bir sekmeye dönüşebilir.
Her şey kendi bilgisayarında saklanır; hesap da bulut da yok.

### Kurulum

#### Windows

1. [Son sürümden](https://github.com/yusufkecer/stash/releases/latest) `Stash_<sürüm>_x64-setup.exe` dosyasını indir.
2. Çalıştır. Sadece senin kullanıcın için kurulur, yönetici izni istemez.
   Kurulum kod imzalı olmadığı için Windows *"Windows bilgisayarınızı korudu"* diyebilir:
   **Ek bilgi → Yine de çalıştır**'ı seç.
3. Stash sistem tepsisinde açılır. Hub'ı tepsi simgesinden aç ya da yeni not için `Ctrl + Shift + N`'ye bas.

#### macOS (Apple Silicon ve Intel Universal)

**macOS 11 (Big Sur)** veya üzeri gerekir.

1. [Son sürümden](https://github.com/yusufkecer/stash/releases/latest) `Stash_<sürüm>_universal.dmg` dosyasını indir.
2. DMG dosyasını aç ve **Stash** uygulamasını **Uygulamalar** (*Applications*) klasörüne sürükle.
3. **İlk açılış (imzasız sürüm):** Uygulama Apple Developer sertifikasıyla kod imzalı olmadığı için macOS Gatekeeper ilk açılışı engelleyebilir. Şu iki yoldan birini kullan:
   - **Sistem Ayarları → Gizlilik ve Güvenlik** (macOS 13+) veya **Sistem Tercihleri → Güvenlik ve Gizlilik** (macOS 11–12) bölümüne git, aşağı kaydır ve **Yine de Aç** (*Open Anyway*) seçeneğine tıkla, ya da
   - Terminal'de karantina bayrağını kaldır:
     ```bash
     xattr -cr /Applications/Stash.app
     ```
4. Stash menü çubuğunda çalışır. Hub'ı menü çubuğu simgesinden aç ya da yeni not için `⌃⌥N` (`Ctrl + Option + N`) tuşlarına bas.

**Güncelleme:**
- **Windows:** Stash'i tepsi simgesinden kapat, sonra yeni kurulumu kurulu olanın üstüne çalıştır. Notların ve ayarların kalır, açık bıraktığın notlar geri gelir. Daha önce tek başına `stash.exe` mi kullanıyordun? Kurduktan sonra eski exe'yi sil; böylece *Windows ile otomatik başlat* kurulu uygulamayı göstermeye devam eder.
- **macOS:** Stash'i menü çubuğundan kapat, yeni DMG'yi aç ve **Uygulamalar** içindeki **Stash** uygulamasını değiştir. Notların ve ayarların korunur.

### Özellikler

**Notlar**
- Zengin editör: başlık, kalın, italik, üstü çizili, satır içi kod, yazı ve vurgu renkleri, listeler ve iç içe yapılacaklar.
- 12 dilde renklendirilen kod blokları; kod yapıştırınca dil kendiliğinden algılanır.
- `Ctrl + V` (macOS'ta `⌘V`) ile ekran görüntüsü yapıştırma; dosya ve klasörleri tıklanabilir çip olarak bırakma.
- Bir notta **5 sayfaya** (sekme) kadar.
- Diğer notlardan öneri getiren `#etiketler`.
- Yapılacaklar ilerlemesi (`3/5`) ve geri alınabilen *Tamamlananları temizle*.
- Yerel masaüstü bildirimleriyle hatırlatıcılar.
- `Ctrl + F` (macOS'ta `⌘F`) ile not içinde arama.
- Göz düğmesiyle notu bulanıklığın arkasına gizleme: gerektiğinde gösterilir, başka yere tıklayınca yeniden gizlenir. Hub gizli notları metinleri olmadan gösterir. Bu notu ekrandan uzak tutar; şifrelemez.

**Pencereler**
- 8 renk teması, ayarlanabilir opaklık ve yazı boyutu, yerel cam efekti (Windows'ta Mica/Acrylic, macOS'ta vibrancy).
- Kontroller, fareyle nota gelene kadar gizli kalır.
- Notu üstte sabitle, salt okunur kilitle ya da ince bir başlık hapına daralt.
- Notu herhangi bir kenarından veya köşesinden boyutlandır.

**Kenara yapıştırma**
- Notu ekranın sol, sağ veya üst kenarına yapıştır; orada ince bir sekmeye dönüşür.
- Sekmeye tıklayınca not kenarın yanında açılır; bir kenarda birkaç not yan yana açık durabilir.
- Kenarın yanında açılan not boyutlandırılabilir ve o boyutu hatırlar.
- Hub'dan tüm açık notları, tüm monitörlerde tek seferde kenara yapıştır.

**Hub**
- Tüm notlar tek yerde: Aktif, Arşiv ve Çöp.
- Tüm başlık, sayfa ve etiketlerde arama; tek tıkla etikete göre süzme.
- Tüm notların opaklığını, yazı boyutunu veya kenar durumunu tek seferde değiştirme.
- Oturum açılışında otomatik başlatma, dil değiştirme (English / Türkçe), yedekleme, içe ve dışa aktarma.
- Stash'i kısayolundan veya Dock simgesinden başlatınca Hub açılır; oturum açınca açık bıraktığın notlar geri gelir.

**Hız**
- Komut paleti (`Ctrl + K` / `⌘K`): herhangi bir nota git, etikete göre süz, şablondan not oluştur, pencere işlemleri yap.
- Şablonlar: günlük plan, toplantı notu, kod parçası, hızlı liste.
- Her yerden `Alt + Shift + V` (macOS'ta `⌃⌥V`) ile panodaki metni, kodu veya ekran görüntüsünü yeni nota dönüştür.

### Kısayollar

| Windows | macOS | Nerede | Ne yapar |
| :--- | :--- | :--- | :--- |
| `Ctrl + Shift + N` | `⌃⌥N` | Her yerde | Yeni not |
| `Alt + Shift + V` | `⌃⌥V` | Her yerde | Panodan yeni not |
| `Ctrl + K` | `⌘K` | Not, Hub | Komut paleti |
| `Ctrl + F` | `⌘F` | Not, Hub | Not içinde ara / Hub'da ara |
| `Ctrl + N` | `⌘N` | Not, Hub | Yeni not |
| `Ctrl + L` | `⌘L` | Not | Kilitle / kilidi aç (salt okunur) |
| `Ctrl + M` | `⌘⇧M` | Not | Daralt / genişlet |
| `Esc` | `Esc` | Kenarın yanındaki not | Sekmesine geri kapat |
| `Ctrl + Scroll` / `Ctrl + +` / `Ctrl + -` / `Ctrl + 0` | `⌘ + Scroll` / `⌘+` / `⌘-` / `⌘0` / İzleme dörtgeni kıstırma | Not | Yazı boyutu / sıfırla |
| `Ctrl + B` / `Ctrl + I` | `⌘B` / `⌘I` | Editör | Kalın / italik |

### Verilerin

| Ne | Windows | macOS |
| :--- | :--- | :--- |
| Not veritabanı (SQLite) | `%APPDATA%\Stash\stash.db` | `~/Library/Application Support/Stash/stash.db` |
| Yapıştırılan görseller | `%APPDATA%\Stash\attachments\` | `~/Library/Application Support/Stash/attachments/` |
| Günlük yedekler (son 7 gün, JSON) | `%APPDATA%\Stash\backups\` | `~/Library/Application Support/Stash/backups/` |
| Uygulama kurulum konumu | `%LOCALAPPDATA%\Stash\` | `/Applications/Stash.app` |

Notların bilgisayarından hiç çıkmaz. Hub'dan Markdown veya JSON olarak dışa aktarabilir, JSON yedeği içe aktarabilirsin.
Windows'ta kaldırırken *Uygulama verilerini sil*'i işaretlemezsen notların kalır. macOS'ta `Stash.app` silindiğinde `~/Library/Application Support/Stash` klasörü korunur.

### Geliştirme

Gerekenler: Node.js 22, Rust (stable) ve işletim sistemin için [Tauri 2 ön koşulları](https://tauri.app/start/prerequisites/). macOS'ta Xcode Command Line Tools kurulu olmalıdır (`xcode-select --install`).

```bash
npm install
npm run tauri dev                               # uygulamayı çalıştır
npm test                                        # ön uç testleri (Vitest)
cargo test --manifest-path src-tauri/Cargo.toml # arka uç testleri (Rust + SQLite)
npm run tauri build                             # geçerli işletim sistemi için kurulumu derle (Windows: NSIS, macOS: DMG)
```

macOS'ta Apple Silicon ve Intel için evrensel (Universal) DMG derlemek için:

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run tauri build -- --target universal-apple-darwin
```

Sadece `npm run dev`, pencereleri tarayıcıda örnek verilerle açar (`/hub.html`, `/note.html?id=…`).

**Sürüm çıkarma.** [GitHub Actions](.github/workflows/ci-build.yml) her gönderimde Windows ve macOS'ta testleri çalıştırıp hem Windows NSIS kurulumunu hem de evrensel macOS DMG paketini derler.
Sürüm yayımlamak için `package.json` ve `src-tauri/Cargo.toml` içinde aynı sürümü yaz,
sonra eşleşen etiketi gönder: `git tag v0.3.2`, `git push origin v0.3.2`.
Etiket sürümle uyuşmazsa iş akışı durur.

---

<div align="center">
  <sub>MIT License</sub>
</div>
