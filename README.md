# Stash

Modern, hafif ve %100 yerel çalışan Windows masaüstü yapışkan not (sticky notes) uygulaması. **Rust + Tauri v2**, **React + TypeScript + Tailwind CSS**, **TipTap** ve **SQLite (WAL)** ile geliştirilmiştir.

## Özellikler

- **Modern Cam Arayüz:** Çerçevesiz pencereler, Windows 11 Acrylic/Mica desteği (`window-vibrancy`), 8 sade renk teması, ayarlanabilir opaklık ve yalnızca hover olunca beliren sessiz üst bar.
- **Pencere Kontrolleri:** Her Zaman Üstte (Pin), salt-okunur Kilit (`Ctrl+L`), başlık çubuğuna Daraltma (`Ctrl+M` veya başlığa çift tık), ekranın sol/sağ kenarına **Side Note (Edge Dock)** sabitleme, `Ctrl+Scroll` yazı boyutu zoom.
- **Zengin Editör & Smart Paste:** TipTap WYSIWYG editörü, iç içe tıklanabilir kontrol listeleri, syntax-highlighted kod blokları, `Ctrl+V` ekran görüntüsü/kod yapıştırma, tıklanabilir bağlantılar ve sürükle-bırak dosya/klasör kısayol çipleri.
- **Çoklu Sekmeli Notlar (Note Tabs):** Tek yapışkan not penceresi içinde 3 sayfaya kadar sekme.
- **Kalıcılık & Sistem Entegrasyonu:** Yerel SQLite veritabanı, çoklu monitör korumalı konum geri yükleme, sistem tepsisi menüsü, global `Ctrl+Shift+N` kısayolu, yerel Windows bildirimli hatırlatıcılar ve Windows ile otomatik başlatma (Autostart).
- **Merkezi Hub:** Aktif notlar, Arşiv, Çöp Kutusu, tüm sekmelerde anlık arama (`Ctrl+F`), Markdown/JSON dışa aktarma ve JSON yedeğinden geri yükleme.

## Geliştirme Komutları

```powershell
# Bağımlılıkları kur
npm install

# Frontend testlerini çalıştır (Vitest + React Testing Library)
npm test

# TypeScript + Vite üretim derlemesi
npm run build

# Rust backend testlerini çalıştır
cd src-tauri && cargo test

# Masaüstü uygulamasını geliştirme modunda başlat
npm run tauri dev

# Windows kurulum (.msi / .exe) derlemesi al
npm run tauri build
```

## GitHub Actions (CI & Windows Build)

`.github/workflows/ci-build.yml` her `main` push'unda, pull request'te ve manuel tetiklemede:
1. Frontend testlerini (`npm test`), TypeScript/Vite derlemesini (`npm run build`) ve Rust testlerini (`cargo test`) çalıştırır.
2. Testler geçerse Windows için `stash.exe`, NSIS (`*-setup.exe`) ve MSI (`*.msi`) paketlerini derleyip Actions sekmesine indirilebilir artifact olarak yükler.
3. `v*` etiketi pushlandığında (ör. `git tag v0.2.0 && git push origin v0.2.0`) otomatik GitHub Release oluşturur.
