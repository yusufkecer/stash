<div align="center">

<img src="src-tauri/icons/128x128.png" width="84" height="84" alt="Stash logo" />

# Stash

**Light, fully offline sticky notes for the Windows desktop.**

<p>
  <a href="https://github.com/yusufkecer/stash/releases/latest"><strong>Download</strong></a>
  &nbsp;·&nbsp;
  <a href="#english">English</a>
  &nbsp;·&nbsp;
  <a href="#türkçe">Türkçe</a>
</p>

<p>
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%2010%2F11-0078D4?style=flat-square" />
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

1. Download `Stash_<version>_x64-setup.exe` from the [latest release](https://github.com/yusufkecer/stash/releases/latest).
2. Run it. It installs for your user only and needs no administrator rights.
   Windows may show *"Windows protected your PC"* because the setup is not code-signed:
   choose **More info → Run anyway**.
3. Stash starts in the system tray. Open the Hub from the tray icon, or press `Ctrl + Shift + N` for a new note.

**Updating:** quit Stash from the tray icon, then run the new setup over the installed one.
Your notes and settings stay, and the notes that were open come back.
Coming from a standalone `stash.exe`? Delete the old exe after installing,
so *Start automatically with Windows* keeps pointing at the installed app.

### Features

**Notes**
- A rich editor: headings, bold, italic, strikethrough, inline code, text and highlight colors, lists and nested checklists.
- Code blocks with syntax highlighting for 12 languages, detected automatically when you paste code.
- Paste screenshots with `Ctrl + V`; drop files or folders in as clickable chips.
- Up to **5 pages** (tabs) in one note.
- `#tags` with suggestions from your other notes.
- Checklist progress (`3/5`) and a *Clear completed* action that can be undone.
- Reminders with Windows notifications.
- Search inside a note with `Ctrl + F`.
- Hide a note behind a blur with the eye button: show it when you need it, and it hides again when you click away. The Hub shows hidden notes without their text. This keeps a note off your screen; it does not encrypt it.

**Windows**
- 8 color themes, adjustable opacity and text size, native Windows glass.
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
- Start automatically with Windows, switch the language (English / Türkçe), back up, import and export.
- Starting Stash from its shortcut opens the Hub; signing in to Windows brings back the notes you left open.

**Speed**
- A command palette (`Ctrl + K`) to jump to any note, filter by tag, create from a template, or run window actions.
- Templates: daily plan, meeting notes, code snippet, quick checklist.
- Capture the clipboard (text, code or a screenshot) as a new note from anywhere with `Alt + Shift + V`.

### Keyboard shortcuts

| Shortcut | Where | What it does |
| :--- | :--- | :--- |
| `Ctrl + Shift + N` | Anywhere in Windows | New note |
| `Alt + Shift + V` | Anywhere in Windows | New note from the clipboard |
| `Ctrl + K` | Note, Hub | Command palette |
| `Ctrl + F` | Note, Hub | Search in the note / search the Hub |
| `Ctrl + N` | Note, Hub | New note |
| `Ctrl + L` | Note | Lock / unlock (read-only) |
| `Ctrl + M` | Note | Collapse / expand |
| `Esc` | Note beside an edge | Tuck it back into its tab |
| `Ctrl + Scroll` / `Ctrl + 0` | Note | Text size / reset |
| `Ctrl + B` / `Ctrl + I` | Editor | Bold / italic |

### Your data

| What | Where |
| :--- | :--- |
| Notes database (SQLite) | `%APPDATA%\Stash\stash.db` |
| Pasted images | `%APPDATA%\Stash\attachments\` |
| Backups (JSON): daily for the last 7 days, on request, before risky AI changes, and notes an AI assistant deleted for good | `%APPDATA%\Stash\backups\` |
| App (setup install folder) | `%LOCALAPPDATA%\Stash\` |

Notes never leave your computer. Export to Markdown or JSON, or import a JSON backup, from the Hub.
Uninstalling keeps your notes unless you tick *Delete application data*.

### AI assistants (MCP)

`stash.exe` is also a [Model Context Protocol](https://modelcontextprotocol.io) server. Started as `stash.exe mcp`,
it lets Claude Desktop, Claude Code and other MCP clients search, read, create, edit, delete and back up your notes.
There is nothing else to install: it talks over stdin/stdout and opens no network port. Changes show up at once
in an open Hub and in open notes, and it works while Stash is closed too.

**Claude Desktop:** open *Settings → Developer → Edit Config* (`%APPDATA%\Claude\claude_desktop_config.json`),
add Stash with your Windows user name in the path, then restart Claude Desktop:

```json
{
  "mcpServers": {
    "stash": {
      "command": "C:\\Users\\YOUR-NAME\\AppData\\Local\\Stash\\stash.exe",
      "args": ["mcp"]
    }
  }
}
```

**Claude Code:**

```powershell
claude mcp add --scope user stash -- "$env:LOCALAPPDATA\Stash\stash.exe" mcp
```

Other clients take the same command with the `mcp` argument. Running a portable `stash.exe`? Use its own path.

Tools: `search_notes`, `get_note`, `list_tags`, `create_note`, `update_note`, `append_to_note`, `add_tab`,
`set_reminder`, `archive_note`, `trash_note`, `restore_note`, `delete_permanently`, `bulk_update_notes`,
`create_backup`, `list_backups`, `restore_backup`. Note content goes in and comes out as Markdown; underline,
text and highlight colors, pictures and file links stay as they were when an assistant rewrites a note.

What keeps your notes safe:
- Deleting goes through the trash: `delete_permanently` only removes notes already in the trash.
  It, `restore_backup` and `bulk_update_notes` are marked destructive, so clients ask you first.
- Right before a bulk change or a restore, a backup is taken (`stash-safety-*.json`, the last 20 are kept).
  A note deleted for good is first saved on its own (`stash-deleted-*.json`), and those are never pruned.
  Backups you ask for (`stash-manual-*.json`) are never pruned. Restoring never overwrites a note edited since the backup.
  Pasted pictures stay as long as a backup still shows them, so a restored note gets them back too.
- A note you are typing in is not changed under you: the assistant is told to try again in a moment.
  If Stash runs as administrator and the AI app does not (or the other way round), they cannot talk,
  so the assistant's changes to existing notes are refused; run both the same way.
- Hidden notes are found by title and tags only, and their text is not shared unless you ask for it.
  Locked notes keep their text, and notes in the trash must be restored before they are changed.
- An assistant cannot make the app load pictures from the web or add shortcuts to files on your computer:
  only pictures and file links a note already has come back when it rewrites the note.

### Development

Requirements: Node.js 22, Rust (stable) and the [Tauri 2 prerequisites](https://tauri.app/start/prerequisites/) for Windows.

```powershell
npm install
npm run tauri dev        # run the app
npm test                 # frontend tests (Vitest)
cd src-tauri; cargo test # backend tests (Rust + SQLite)
npm run tauri build      # build the setup into src-tauri\target\release\bundle\nsis
```

`npm run dev` alone serves the windows in a browser with sample data (`/hub.html`, `/note.html?id=…`).

**Releases.** [GitHub Actions](.github/workflows/ci-build.yml) tests and builds the setup on every push.
To publish a release, set the same version in `package.json` and `src-tauri/Cargo.toml`,
then push a matching tag: `git tag v0.3.0`, `git push origin v0.3.0`.
The workflow refuses a tag that does not match the version.

**Screenshots** come from [`docs/screenshots/scene.html`](docs/screenshots/scene.html), which lays the app's pages out with sample notes.

---

## Türkçe

Stash masaüstüne küçük, çerçevesiz notlar koyar: yapılacaklar listesi, kod, ekran görüntüsü, dosya bağlantıları.
Notlar istediğin yerde durabilir, başlığına kadar daralabilir ya da ekran kenarında ince bir sekmeye dönüşebilir.
Her şey kendi bilgisayarında saklanır; hesap da bulut da yok.

### Kurulum

1. [Son sürümden](https://github.com/yusufkecer/stash/releases/latest) `Stash_<sürüm>_x64-setup.exe` dosyasını indir.
2. Çalıştır. Sadece senin kullanıcın için kurulur, yönetici izni istemez.
   Kurulum kod imzalı olmadığı için Windows *"Windows bilgisayarınızı korudu"* diyebilir:
   **Ek bilgi → Yine de çalıştır**'ı seç.
3. Stash sistem tepsisinde açılır. Hub'ı tepsi simgesinden aç ya da yeni not için `Ctrl + Shift + N`'ye bas.

**Güncelleme:** Stash'i tepsi simgesinden kapat, sonra yeni kurulumu kurulu olanın üstüne çalıştır.
Notların ve ayarların kalır, açık bıraktığın notlar geri gelir.
Daha önce tek başına `stash.exe` mi kullanıyordun? Kurduktan sonra eski exe'yi sil;
böylece *Windows ile otomatik başlat* kurulu uygulamayı göstermeye devam eder.

### Özellikler

**Notlar**
- Zengin editör: başlık, kalın, italik, üstü çizili, satır içi kod, yazı ve vurgu renkleri, listeler ve iç içe yapılacaklar.
- 12 dilde renklendirilen kod blokları; kod yapıştırınca dil kendiliğinden algılanır.
- `Ctrl + V` ile ekran görüntüsü yapıştırma; dosya ve klasörleri tıklanabilir çip olarak bırakma.
- Bir notta **5 sayfaya** (sekme) kadar.
- Diğer notlardan öneri getiren `#etiketler`.
- Yapılacaklar ilerlemesi (`3/5`) ve geri alınabilen *Tamamlananları temizle*.
- Windows bildirimiyle hatırlatıcılar.
- `Ctrl + F` ile not içinde arama.
- Göz düğmesiyle notu bulanıklığın arkasına gizleme: gerektiğinde gösterilir, başka yere tıklayınca yeniden gizlenir. Hub gizli notları metinleri olmadan gösterir. Bu notu ekrandan uzak tutar; şifrelemez.

**Pencereler**
- 8 renk teması, ayarlanabilir opaklık ve yazı boyutu, Windows'un kendi cam efekti.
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
- Windows ile otomatik başlatma, dil değiştirme (English / Türkçe), yedekleme, içe ve dışa aktarma.
- Stash'i kısayolundan başlatınca Hub açılır; Windows'a giriş yapınca açık bıraktığın notlar geri gelir.

**Hız**
- Komut paleti (`Ctrl + K`): herhangi bir nota git, etikete göre süz, şablondan not oluştur, pencere işlemleri yap.
- Şablonlar: günlük plan, toplantı notu, kod parçası, hızlı liste.
- Her yerden `Alt + Shift + V` ile panodaki metni, kodu veya ekran görüntüsünü yeni nota dönüştür.

### Kısayollar

| Kısayol | Nerede | Ne yapar |
| :--- | :--- | :--- |
| `Ctrl + Shift + N` | Windows'un her yerinde | Yeni not |
| `Alt + Shift + V` | Windows'un her yerinde | Panodan yeni not |
| `Ctrl + K` | Not, Hub | Komut paleti |
| `Ctrl + F` | Not, Hub | Not içinde ara / Hub'da ara |
| `Ctrl + N` | Not, Hub | Yeni not |
| `Ctrl + L` | Not | Kilitle / kilidi aç (salt okunur) |
| `Ctrl + M` | Not | Daralt / genişlet |
| `Esc` | Kenarın yanındaki not | Sekmesine geri kapat |
| `Ctrl + Scroll` / `Ctrl + 0` | Not | Yazı boyutu / sıfırla |
| `Ctrl + B` / `Ctrl + I` | Editör | Kalın / italik |

### Verilerin

| Ne | Nerede |
| :--- | :--- |
| Not veritabanı (SQLite) | `%APPDATA%\Stash\stash.db` |
| Yapıştırılan görseller | `%APPDATA%\Stash\attachments\` |
| Yedekler (JSON): son 7 günün günlükleri, istek üzerine alınanlar, riskli yapay zekâ değişikliklerinden öncekiler ve bir yapay zekâ asistanının kalıcı olarak sildiği notlar | `%APPDATA%\Stash\backups\` |
| Uygulama (kurulum klasörü) | `%LOCALAPPDATA%\Stash\` |

Notların bilgisayarından hiç çıkmaz. Hub'dan Markdown veya JSON olarak dışa aktarabilir, JSON yedeği içe aktarabilirsin.
Kaldırırken *Uygulama verilerini sil*'i işaretlemezsen notların kalır.

### Yapay zekâ asistanları (MCP)

`stash.exe` aynı zamanda bir [Model Context Protocol](https://modelcontextprotocol.io) sunucusudur. `stash.exe mcp` olarak başlatılınca
Claude Desktop, Claude Code ve diğer MCP istemcileri notlarını arayabilir, okuyabilir, oluşturabilir, düzenleyebilir, silebilir ve yedekleyebilir.
Ayrıca kurulacak bir şey yok: stdin/stdout üzerinden konuşur, ağ portu açmaz. Değişiklikler açık Hub'da ve açık notlarda
hemen görünür; Stash kapalıyken de çalışır.

**Claude Desktop:** *Settings → Developer → Edit Config*'i aç (`%APPDATA%\Claude\claude_desktop_config.json`),
yoluna kendi Windows kullanıcı adını yazarak Stash'i ekle, sonra Claude Desktop'u yeniden başlat:

```json
{
  "mcpServers": {
    "stash": {
      "command": "C:\\Users\\KULLANICI-ADIN\\AppData\\Local\\Stash\\stash.exe",
      "args": ["mcp"]
    }
  }
}
```

**Claude Code:**

```powershell
claude mcp add --scope user stash -- "$env:LOCALAPPDATA\Stash\stash.exe" mcp
```

Diğer istemciler de aynı komutu `mcp` argümanıyla kullanır. Tek başına bir `stash.exe` mi kullanıyorsun? Onun yolunu yaz.

Araçlar: `search_notes`, `get_note`, `list_tags`, `create_note`, `update_note`, `append_to_note`, `add_tab`,
`set_reminder`, `archive_note`, `trash_note`, `restore_note`, `delete_permanently`, `bulk_update_notes`,
`create_backup`, `list_backups`, `restore_backup`. Not içeriği Markdown olarak girer ve çıkar; asistan bir notu yeniden
yazarken altı çizili yazılar, yazı ve vurgu renkleri, görseller ve dosya bağlantıları olduğu gibi kalır.

Notlarını koruyan kurallar:
- Silme çöpten geçer: `delete_permanently` yalnızca zaten çöpte olan notları siler.
  O, `restore_backup` ve `bulk_update_notes` yıkıcı olarak işaretlidir; istemciler önce sana sorar.
- Toplu değişiklik ya da geri yüklemeden hemen önce yedek alınır (`stash-safety-*.json`, son 20'si tutulur).
  Kalıcı olarak silinen not önce tek başına kaydedilir (`stash-deleted-*.json`); bunlar hiç silinmez.
  İstediğin yedekler (`stash-manual-*.json`) hiç silinmez. Geri yükleme, yedekten sonra düzenlenmiş bir notun üstüne yazmaz.
  Yapıştırılan görseller bir yedek onları gösterdiği sürece silinmez; geri yüklenen not görselleriyle birlikte gelir.
- Yazmakta olduğun not altından değiştirilmez: asistana biraz sonra yeniden denemesi söylenir.
  Stash yönetici olarak çalışıp yapay zekâ uygulaması çalışmıyorsa (ya da tersi) ikisi konuşamaz;
  bu durumda asistanın mevcut notlardaki değişiklikleri reddedilir. İkisini de aynı şekilde çalıştır.
- Gizli notlar yalnızca başlık ve etiketle bulunur; sen istemedikçe metinleri paylaşılmaz.
  Kilitli notların metni değişmez; çöpteki notlar değiştirilmeden önce geri yüklenmelidir.
- Asistan uygulamaya internetten görsel yükletemez, bilgisayarındaki dosyalara kısayol ekleyemez:
  bir notu yeniden yazarken yalnızca notta zaten olan görseller ve dosya bağlantıları geri gelir.

### Geliştirme

Gerekenler: Node.js 22, Rust (stable) ve Windows için [Tauri 2 ön koşulları](https://tauri.app/start/prerequisites/).

```powershell
npm install
npm run tauri dev        # uygulamayı çalıştır
npm test                 # ön uç testleri (Vitest)
cd src-tauri; cargo test # arka uç testleri (Rust + SQLite)
npm run tauri build      # kurulumu src-tauri\target\release\bundle\nsis içine derle
```

Sadece `npm run dev`, pencereleri tarayıcıda örnek verilerle açar (`/hub.html`, `/note.html?id=…`).

**Sürüm çıkarma.** [GitHub Actions](.github/workflows/ci-build.yml) her gönderimde testleri çalıştırıp kurulumu derler.
Sürüm yayımlamak için `package.json` ve `src-tauri/Cargo.toml` içinde aynı sürümü yaz,
sonra eşleşen etiketi gönder: `git tag v0.3.0`, `git push origin v0.3.0`.
Etiket sürümle uyuşmazsa iş akışı durur.

---

<div align="center">
  <sub>MIT License</sub>
</div>
