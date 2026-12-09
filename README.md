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
| Backups (JSON): daily for the last 7 days, on request, and before risky AI changes | `%APPDATA%\Stash\backups\` |
| App (setup install folder) | `%LOCALAPPDATA%\Stash\` |

Notes stay on your computer unless you turn on GitHub sync. Export to Markdown or JSON, or import a JSON backup, from the Hub.
The backup button next to **Backups** in the Hub's bottom bar takes a full backup at once (`stash-manual-…`, kept until you delete it).
Uninstalling keeps your notes unless you tick *Delete application data*.

### GitHub sync

Keeps your notes in step across computers through a private GitHub repo. In the Hub, click **Sync** in the bottom bar:

1. **Sign in with GitHub**: Stash shows a code and opens github.com/login/device. Enter the code and approve.
2. Pick one of your private repos, or create a new one (`stash-notes`).
3. Sync runs on its own: shortly after start, on the interval you pick (1–60 minutes), and a little after you change a note. **Sync now** runs it at once, and the switch in the panel turns it off and on.

Opening, closing, folding, moving or docking a note does not count as a change: only edits to what syncs send anything.

- **What syncs**: each note's text, tabs, title, colors, tags, reminder, lock, hidden state, archive and trash. Window places, sizes and edge docking stay per computer.
- **Images**: up to 20 MB each.
- **Merging**: edits to different notes, tabs or settings merge on their own. If the same tab was changed on two computers before they synced, the other version is kept as a separate note marked *(çakışma)*, so no writing is lost.
- **Deletions**: a note deleted for good on one computer is deleted on the others.
- **Sync backups**: before a sync deletes a note here or replaces it with a merged version, that note is saved to a small backup (`stash-sync-…` in the backups folder, the last 30 kept). Notes that only take the other computer's edits are not backed up: their previous version is in the repo's history.
- **In the repo**: `notes/*.json` (what syncs) and a readable Markdown copy in `read/`. Edits to the Markdown copy are not synced back.
- **Privacy**: notes are not encrypted; anyone with access to the repo can read them. Keep the repo private.
- **Sign-in token**: kept in Windows Credential Manager. **Disconnect** removes it; the repo and the notes stay.

To build Stash with sign-in, create a GitHub OAuth App (*Settings → Developer settings → OAuth Apps*), tick **Enable Device Flow**, and build with its Client ID in `STASH_GITHUB_CLIENT_ID` (CI reads it from the repository variable of that name).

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
`create_backup`, `list_backups`, `restore_backup`. Note content goes in and comes out as Markdown.

What keeps your notes safe:
- Deleting goes through the trash: `delete_permanently` only removes notes already in the trash.
  It, `restore_backup` and `bulk_update_notes` are marked destructive, so clients ask you first.
- Right before a permanent delete, a bulk change or a restore, a backup is taken (`stash-safety-*.json`, the last 20 are kept).
  Backups you ask for (`stash-manual-*.json`) are never pruned. Restoring never overwrites a note edited since the backup.
- A note you are typing in is not changed under you: the assistant is told to try again in a moment.
- Hidden notes are found by title and tags only, and their text is not shared unless you ask for it.
  Locked notes keep their text.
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
| Yedekler (JSON): son 7 günün günlükleri, istek üzerine alınanlar ve riskli yapay zekâ değişikliklerinden öncekiler | `%APPDATA%\Stash\backups\` |
| Uygulama (kurulum klasörü) | `%LOCALAPPDATA%\Stash\` |

GitHub senkronunu açmadıkça notların bilgisayarından çıkmaz. Hub'dan Markdown veya JSON olarak dışa aktarabilir, JSON yedeği içe aktarabilirsin.
Hub'ın alt çubuğunda **Yedekler**'in yanındaki yedek düğmesi hemen tam bir yedek alır (`stash-manual-…`, sen silene kadar kalır).
Kaldırırken *Uygulama verilerini sil*'i işaretlemezsen notların kalır.

### GitHub senkronu

Notlarını private bir GitHub reposu üzerinden bilgisayarların arasında eşitler. Hub'da alt çubuktaki **Senkron**'a tıkla:

1. **GitHub ile giriş**: Stash bir kod gösterir ve github.com/login/device sayfasını açar. Kodu gir ve onayla.
2. Private repolarından birini seç ya da yenisini oluştur (`stash-notes`).
3. Senkron kendiliğinden çalışır: açılıştan kısa süre sonra, seçtiğin aralıkta (1–60 dakika) ve bir notu değiştirdikten biraz sonra. **Şimdi senkronize et** hemen çalıştırır; paneldeki anahtar senkronu kapatıp açar.

Bir notu açmak, kapatmak, daraltmak, taşımak ya da kenara yerleştirmek değişiklik sayılmaz: yalnızca eşitlenen şeylerdeki değişiklikler gönderilir.

- **Neler eşitlenir**: her notun yazısı, sekmeleri, başlığı, renkleri, etiketleri, hatırlatıcısı, kilidi, gizliliği, arşivi ve çöpü. Pencere yeri, boyutu ve kenara sabitleme her bilgisayarda ayrı kalır.
- **Görseller**: her biri 20 MB'a kadar.
- **Birleştirme**: farklı notlarda, sekmelerde ya da ayarlarda yapılan değişiklikler kendiliğinden birleşir. Aynı sekme iki bilgisayarda senkrondan önce değiştirildiyse diğer sürüm *(çakışma)* işaretli ayrı bir not olarak tutulur; hiçbir yazı kaybolmaz.
- **Silme**: bir bilgisayarda kalıcı silinen not diğerlerinde de silinir.
- **Senkron yedekleri**: senkron burada bir notu silmeden ya da birleştirilmiş sürümüyle değiştirmeden önce o not küçük bir yedeğe kaydedilir (yedekler klasöründe `stash-sync-…`, son 30'u tutulur). Yalnızca diğer bilgisayardaki düzenlemeyi alan notlar yedeklenmez: önceki sürümleri repo geçmişinde durur.
- **Repoda**: `notes/*.json` (eşitlenen) ve `read/` içinde okunur bir Markdown kopyası. Markdown kopyasında yapılan değişiklikler geri gelmez.
- **Gizlilik**: notlar şifrelenmez; repoya erişimi olan herkes okuyabilir. Repoyu private tut.
- **Giriş anahtarı**: Windows Kimlik Bilgisi Yöneticisi'nde saklanır. **Bağlantıyı kes** onu siler; repo ve notlar kalır.

Stash'i girişle derlemek için bir GitHub OAuth App oluştur (*Settings → Developer settings → OAuth Apps*), **Enable Device Flow**'u işaretle ve Client ID'sini `STASH_GITHUB_CLIENT_ID` ile vererek derle (CI onu aynı adlı repo değişkeninden okur).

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
`create_backup`, `list_backups`, `restore_backup`. Not içeriği Markdown olarak girer ve çıkar.

Notlarını koruyan kurallar:
- Silme çöpten geçer: `delete_permanently` yalnızca zaten çöpte olan notları siler.
  O, `restore_backup` ve `bulk_update_notes` yıkıcı olarak işaretlidir; istemciler önce sana sorar.
- Kalıcı silme, toplu değişiklik ya da geri yüklemeden hemen önce yedek alınır (`stash-safety-*.json`, son 20'si tutulur).
  İstediğin yedekler (`stash-manual-*.json`) hiç silinmez. Geri yükleme, yedekten sonra düzenlenmiş bir notun üstüne yazmaz.
- Yazmakta olduğun not altından değiştirilmez: asistana biraz sonra yeniden denemesi söylenir.
- Gizli notlar yalnızca başlık ve etiketle bulunur; sen istemedikçe metinleri paylaşılmaz.
  Kilitli notların metni değişmez.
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
