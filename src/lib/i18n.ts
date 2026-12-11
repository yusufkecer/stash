import { useEffect, useState } from "react";

import { stashApi } from "./tauri";
import type { ThemeId } from "./types";

export type AppLocale = "tr" | "en";

const LOCALE_CACHE_KEY = "stash_ui_locale";

/**
 * Locale-independent case folding for search and tag matching:
 * folds `İ`, `I`, `ı`, and `i` all to `i` so English (`IDEAS` <-> `ideas`)
 * and Turkish (`Işık` <-> `ışık`, `İstanbul` <-> `istanbul`) match reliably.
 */
export function foldForMatch(input: string): string {
  return input.replace(/[İIı]/g, "i").toLowerCase();
}

function readCachedLocale(): AppLocale {
  try {
    return localStorage.getItem(LOCALE_CACHE_KEY) === "en" ? "en" : "tr";
  } catch {
    return "tr";
  }
}

function writeCachedLocale(locale: AppLocale): void {
  try {
    localStorage.setItem(LOCALE_CACHE_KEY, locale);
  } catch {
    // ignore
  }
}

export const THEME_NAMES: Record<AppLocale, Record<ThemeId, string>> = {
  tr: {
    amber: "Kehribar",
    sage: "Adaçayı",
    sky: "Gökyüzü",
    lavender: "Lavanta",
    rose: "Gül",
    pearl: "İnci",
    graphite: "Grafit",
    midnight: "Gece",
  },
  en: {
    amber: "Amber",
    sage: "Sage",
    sky: "Sky",
    lavender: "Lavender",
    rose: "Rose",
    pearl: "Pearl",
    graphite: "Graphite",
    midnight: "Midnight",
  },
};

export function getThemeLabel(id: ThemeId, locale: AppLocale): string {
  return THEME_NAMES[locale][id] ?? id;
}

export interface Messages {
  // Common
  untitledNote: string;
  untitledShort: string;
  readOnly: string;
  today: string;
  closeEsc: string;
  languageLabel: string;

  // Titlebar
  newNoteShortcut: string;
  openHub: string;
  pinOnTop: string;
  unpin: string;
  lockNote: string;
  unlockNote: string;
  setReminder: string;
  reminderActive: string;
  collapseNote: string;
  expandNote: string;
  appearanceMenu: string;
  closeNote: string;
  keepOpenOn: string;
  keepOpenOff: string;

  // Appearance Popover
  colorTheme: string;
  opacity: string;
  fontSize: string;
  decreaseFont: string;
  increaseFont: string;
  resetFont: string;
  edgeDockTitle: string;
  addPageTab: string;
  maxPagesReached: string;
  obscureNote: string;
  unobscureNote: string;
  revealContent: string;
  obscuredPreview: string;
  archive: string;
  trash: string;

  // Reminder Popover
  reminderTitle: string;
  in15Min: string;
  in1Hour: string;
  tomorrow9: string;
  save: string;
  clearReminder: string;
  removeReminderTooltip: string;

  // Side Note
  dockOpenNote: string;
  dockDetach: string;
  dockTuck: string;
  dockDropHint: (side: "left" | "right" | "top") => string;
  sideTabHint: string;
  dockHasReminder: string;
  toastBulkDockTop: (count: number) => string;

  // Tabs & Tags
  addPageTooltip: string;
  tabRenameHint: string;
  closeTabTooltip: string;
  addTagTooltip: string;
  tagInputPlaceholder: string;
  removeTagTooltip: (tag: string) => string;

  // Editor
  editorPlaceholder: string;
  titlePlaceholder: string;
  headingH2: string;
  checklist: string;
  bulletList: string;
  codeBlock: string;
  bold: string;
  italic: string;
  strike: string;
  inlineCode: string;
  copyableValue: string;
  secretValue: string;
  copyValue: string;
  revealValue: string;
  hideValue: string;
  titleColor: string;
  textColor: string;
  highlightColor: string;
  defaultColor: string;
  removeHighlight: string;
  copyContent: string;
  copied: string;
  copyShort: string;
  clearOrDeleteTooltip: string;
  clearCompletedTasks: (count: number) => string;
  clearContent: string;
  deleteNote: string;
  searchInNotePlaceholder: string;
  prevMatch: string;
  nextMatch: string;
  confirmExecutable: (path: string) => string;

  // Command Palette
  paletteAriaLabel: string;
  palettePlaceholder: string;
  paletteEmpty: string;
  groupActions: string;
  groupTemplates: string;
  groupNotes: string;
  actNewBlankNote: string;
  actClipboardNote: string;
  actOpenHub: string;
  actOpenBackups: string;
  last7Days: string;
  inArchive: string;
  actInNoteSearch: string;
  actLockNote: string;
  actUnlockNote: string;
  actPinNote: string;
  actUnpinNote: string;
  actDockRight: string;
  actAddTag: string;
  actSwitchLanguage: string;

  // Hub
  hubSubtitle: string;
  hubThemeTitle: string;
  hubThemeOnlyHint: string;
  hubMainColor: string;
  bulkNoteSettings: string;
  bulkOpacity: string;
  bulkFontSize: string;
  bulkDecreaseFont: string;
  bulkIncreaseFont: string;
  bulkDockAll: string;
  bulkUndock: string;
  minimize: string;
  close: string;
  hubSearchPlaceholder: string;
  sectionNotes: (n: number) => string;
  sectionArchive: (n: number) => string;
  sectionTrash: (n: number) => string;
  emptyTrash: string;
  confirmEmptyTrash: string;
  showAllNotes: string;
  hideAllNotes: string;
  newNoteBtn: string;
  templateMenuTooltip: string;
  templatesHeading: string;
  tagFilterAll: string;
  emptySearch: string;
  emptyArchive: string;
  emptyTrashText: string;
  emptyActive: string;
  emptyActiveHint: string;
  emptyNotePreview: string;
  tasksTooltip: (done: number, total: number) => string;
  tabsTooltip: (count: number) => string;
  unarchive: string;
  moveToTrash: string;
  restoreFromTrash: string;
  deletePermanently: string;
  confirmPermanentDelete: string;
  deleteShortConfirm: string;
  autostartLabel: string;
  backupsBtn: string;
  backupsTooltip: string;
  importBtn: string;
  importTooltip: string;
  exportPrefix: string;
  justNow: string;
  minAgo: (n: number) => string;
  hrAgo: (n: number) => string;
  dayAgo: (n: number) => string;

  // Toasts
  toastBulkFont: (count: number, pct: number) => string;
  toastBulkDockLeft: (count: number) => string;
  toastBulkDockRight: (count: number) => string;
  toastBulkUndock: (count: number) => string;
  toastAutostartOn: string;
  toastAutostartOff: string;
  toastAutostartErr: string;
  syncLabel: string;
  syncOff: string;
  syncRunning: string;
  syncFailed: string;
  syncDone: (ago: string) => string;
  syncTitle: string;
  syncIntro: string;
  syncUnavailable: string;
  syncSignIn: string;
  syncCodeHint: string;
  syncCopy: string;
  syncCopied: string;
  syncOpenPage: string;
  syncWaiting: string;
  syncCancel: string;
  syncExpired: string;
  syncDenied: string;
  syncAccount: (name: string) => string;
  syncPickRepo: string;
  syncNoRepos: string;
  syncConnect: string;
  syncNewRepo: string;
  syncCreate: string;
  syncPublicWarn: string;
  syncEnabled: string;
  syncDevice: string;
  syncInterval: string;
  syncMinutes: (n: number) => string;
  syncNow: string;
  syncLast: (ago: string) => string;
  syncNever: string;
  syncSummary: (up: number, down: number) => string;
  syncConflicts: (n: number) => string;
  syncSkipped: (n: number) => string;
  syncUnreadable: (n: number) => string;
  syncChangeRepo: string;
  syncSignOut: string;
  syncSignOutHint: string;
  toastSyncConnected: string;
  toastSyncErr: string;
  toastExported: (file: string) => string;
  toastExportErr: string;
  toastImported: (count: number) => string;
  toastImportUpToDate: string;
  toastImportErr: string;
  toastTrashEmptied: (count: number) => string;
  toastTemplateCreated: (name: string) => string;
  toastBackupsOpened: string;
  toastBackupsErr: string;
  backupNowTooltip: string;
  toastBackupDone: string;
  toastBackupNowErr: string;
}

const MESSAGES: Record<AppLocale, Messages> = {
  tr: {
    untitledNote: "Başlıksız Not",
    untitledShort: "Başlıksız",
    readOnly: "Salt okunur",
    today: "Bugün",
    closeEsc: "Kapat (Esc)",
    languageLabel: "Dil",

    newNoteShortcut: "Yeni Not (Ctrl+N)",
    openHub: "Not Yöneticisi (Hub)",
    pinOnTop: "Her Zaman Üstte Tut",
    unpin: "Üstte Sabitlemeyi Kaldır",
    lockNote: "Düzenlemeyi Kilitle (Ctrl+L)",
    unlockNote: "Kilidi Aç (Ctrl+L)",
    setReminder: "Hatırlatıcı Ayarla",
    reminderActive: "Hatırlatıcı Aktif",
    collapseNote: "Daralt (Ctrl+M)",
    expandNote: "Genişlet (Ctrl+M)",
    appearanceMenu: "Görünüm, Sekme, Kenara Sabitle & Arşiv",
    closeNote: "Notu Gizle (Hub'dan geri açılabilir)",
    keepOpenOn: "Hep açık: kapatılamaz (kapatılabilir yapmak için tıkla)",
    keepOpenOff: "Kapatılamaz yap (gizleme butonunu kaldırır)",

    colorTheme: "Renk Teması",
    opacity: "Opaklık",
    fontSize: "Yazı Boyutu",
    decreaseFont: "Küçült",
    increaseFont: "Büyüt",
    resetFont: "Sıfırla (%100)",
    edgeDockTitle: "Kenara Sabitle (Side Note)",
    addPageTab: "Sayfa Sekmesi Ekle",
    maxPagesReached: "En fazla 5 sayfa",
    obscureNote: "İçeriği gizle",
    unobscureNote: "Gizlemeyi kapat",
    revealContent: "Göster",
    obscuredPreview: "Gizli not",
    archive: "Arşivle",
    trash: "Çöp",

    reminderTitle: "Hatırlatıcı",
    in15Min: "15 dk sonra",
    in1Hour: "1 saat sonra",
    tomorrow9: "Yarın 09:00",
    save: "Kaydet",
    clearReminder: "Hatırlatıcıyı Kaldır",
    removeReminderTooltip: "Hatırlatıcıyı Kaldır",

    dockOpenNote: "Notu aç",
    dockDetach: "Kenardan ayır",
    dockTuck: "Kenara geri kapat (Esc)",
    dockDropHint: (side) =>
      side === "left"
        ? "Bırak: sol kenara sabitle"
        : side === "top"
          ? "Bırak: üst kenara sabitle"
          : "Bırak: sağ kenara sabitle",
    sideTabHint: "Tıkla: aç · Sürükle: kenar boyunca taşı · Sağ tık: menü",
    dockHasReminder: "Hatırlatıcı kurulu",
    toastBulkDockTop: (count) => `${count} açık not üst kenara sabitlendi`,

    addPageTooltip: "Yeni Sekme Ekle (En fazla 5)",
    tabRenameHint: "Yeniden adlandırmak için çift tıkla",
    closeTabTooltip: "Sekmeyi Kapat",
    addTagTooltip: "Etiket Ekle",
    tagInputPlaceholder: "etiket...",
    removeTagTooltip: (tag) => `#${tag} etiketini kaldır`,

    editorPlaceholder:
      "Notunu yaz, ekran görüntüsü yapıştır veya dosya sürükle...",
    titlePlaceholder: "Başlık...",
    headingH2: "Başlık (H2)",
    checklist: "Kontrol Listesi",
    bulletList: "Madde İşareti",
    codeBlock: "Kod Bloğu",
    bold: "Kalın (Ctrl+B)",
    italic: "İtalik (Ctrl+I)",
    strike: "Üstü Çizili",
    inlineCode: "Satır İçi Kod",
    copyableValue: "Kopyalanabilir Değer (Ctrl+Alt+C)",
    secretValue: "Gizli Değer (Ctrl+Alt+S)",
    copyValue: "Değeri Kopyala",
    revealValue: "Göster",
    hideValue: "Gizle",
    titleColor: "Başlık Rengi",
    textColor: "Yazı Rengi",
    highlightColor: "Vurgu Rengi",
    defaultColor: "Varsayılan Renk",
    removeHighlight: "Vurguyu Kaldır",
    copyContent: "İçeriği Kopyala",
    copied: "Kopyalandı!",
    copyShort: "Kopyala",
    clearOrDeleteTooltip: "İçeriği Temizle veya Notu Sil",
    clearCompletedTasks: (count) => `Tamamlananları Temizle (${count})`,
    clearContent: "İçeriği Temizle",
    deleteNote: "Notu Sil",
    searchInNotePlaceholder: "Not içinde ara...",
    prevMatch: "Önceki (Shift+Enter)",
    nextMatch: "Sonraki (Enter)",
    confirmExecutable: (path) =>
      `Bu çalıştırılabilir dosyayı açmak istediğinden emin misin?\n\n${path}`,

    paletteAriaLabel: "Hızlı Komut Paleti",
    palettePlaceholder: "Not, #etiket, şablon veya komut ara...",
    paletteEmpty: "Eşleşen sonuç bulunamadı",
    groupActions: "Aksiyonlar",
    groupTemplates: "Şablonlar",
    groupNotes: "Notlar",
    actNewBlankNote: "Yeni Boş Not Oluştur",
    actClipboardNote: "Panodan Not Oluştur",
    actOpenHub: "Not Yöneticisini (Hub) Aç",
    actOpenBackups: "Otomatik Yedekler Klasörünü Aç",
    last7Days: "Son 7 gün",
    inArchive: "Arşivde",
    actInNoteSearch: "Not İçinde Ara",
    actLockNote: "Notu Kilitle (Salt Okunur)",
    actUnlockNote: "Not Kilidini Aç",
    actPinNote: "Her Zaman Üstte Tut",
    actUnpinNote: "Üstte Tutmayı Kaldır",
    actDockRight: "Sağ Kenara Sabitle (Side Note)",
    actAddTag: "Bu Nota Etiket Ekle",
    actSwitchLanguage: "Switch Language to English (EN)",

    hubSubtitle: "Not Yöneticisi",
    hubThemeTitle: "Yönetici Ana Teması",
    hubThemeOnlyHint: "Yönetici Ana Teması (Sadece Hub)",
    hubMainColor: "Ana Tema",
    bulkNoteSettings: "Tüm Notlar — Toplu Ayarlar",
    bulkOpacity: "Toplu Opaklık",
    bulkFontSize: "Toplu Yazı Boyutu",
    bulkDecreaseFont: "Tüm Notları Küçült",
    bulkIncreaseFont: "Tüm Notları Büyüt",
    bulkDockAll: "Açık Notları Kenara Sabitle",
    bulkUndock: "Serbest",
    minimize: "Küçült",
    close: "Kapat",
    hubSearchPlaceholder: "Tüm not ve sekmelerde ara... (Ctrl+F)",
    sectionNotes: (n) => `Notlar (${n})`,
    sectionArchive: (n) => `Arşiv (${n})`,
    sectionTrash: (n) => `Çöp (${n})`,
    emptyTrash: "Çöpü Boşalt",
    confirmEmptyTrash: "Emin misin? Onayla",
    showAllNotes: "Gizlenen Notları Göster",
    hideAllNotes: "Tüm Notları Gizle",
    newNoteBtn: "Yeni Not",
    templateMenuTooltip: "Şablondan veya panodan yeni not oluştur",
    templatesHeading: "Hazır Şablonlar",
    tagFilterAll: "Tümü",
    emptySearch: "Aramanla eşleşen not bulunamadı",
    emptyArchive: "Arşivlenmiş not yok",
    emptyTrashText: "Çöp kutusu boş",
    emptyActive: "Henüz aktif not yok",
    emptyActiveHint:
      "Ctrl+N ile ya da tepsi simgesinden yeni bir yapışkan not açabilirsin.",
    emptyNotePreview: "Boş not...",
    tasksTooltip: (done, total) => `Görevler: ${done}/${total}`,
    tabsTooltip: (count) => `${count} sekme`,
    unarchive: "Arşivden Çıkar",
    moveToTrash: "Çöp Kutusuna Taşı",
    restoreFromTrash: "Geri Yükle",
    deletePermanently: "Kalıcı Olarak Sil",
    confirmPermanentDelete: "Kalıcı silmeyi onayla",
    deleteShortConfirm: "Sil?",
    autostartLabel: "Windows ile otomatik başlat",
    backupsBtn: "Yedekler",
    backupsTooltip: "Otomatik günlük yerel yedekler klasörünü aç (son 7 gün)",
    importBtn: "İçe Aktar",
    importTooltip: "JSON yedeğinden notları geri yükle",
    exportPrefix: "Dışa aktar:",
    justNow: "Az önce",
    minAgo: (n) => `${n} dk önce`,
    hrAgo: (n) => `${n} sa önce`,
    dayAgo: (n) => `${n} gün önce`,

    toastBulkFont: (count, pct) =>
      `${count} notun yazı boyutu %${pct} yapıldı`,
    toastBulkDockLeft: (count) => `${count} açık not sol kenara sabitlendi`,
    toastBulkDockRight: (count) => `${count} açık not sağ kenara sabitlendi`,
    toastBulkUndock: (count) => `${count} not serbest bırakıldı`,
    toastAutostartOn: "Windows açılışında otomatik başlatma açıldı",
    toastAutostartOff: "Otomatik başlatma kapatıldı",
    toastAutostartErr: "Autostart ayarı değiştirilemedi",
    syncLabel: "Senkron",
    syncOff: "Kapalı",
    syncRunning: "Eşitleniyor…",
    syncFailed: "Hata",
    syncDone: (ago) => `Eşitlendi · ${ago}`,
    syncTitle: "GitHub senkronu",
    syncIntro: "Notlarını private bir GitHub reposu üzerinden bilgisayarların arasında eşitler.",
    syncUnavailable: "Bu sürümde GitHub girişi ayarlanmamış.",
    syncSignIn: "GitHub ile giriş",
    syncCodeHint: "Bu kodu açılan GitHub sayfasına gir ve onayla:",
    syncCopy: "Kopyala",
    syncCopied: "Kopyalandı",
    syncOpenPage: "Sayfayı aç",
    syncWaiting: "Onay bekleniyor…",
    syncCancel: "Vazgeç",
    syncExpired: "Kodun süresi doldu, yeniden dene.",
    syncDenied: "Giriş reddedildi.",
    syncAccount: (name) => `GitHub: ${name}`,
    syncPickRepo: "Notların duracağı private repo:",
    syncNoRepos: "Repo bulunamadı",
    syncConnect: "Bağla",
    syncNewRepo: "ya da yeni private repo:",
    syncCreate: "Oluştur ve bağla",
    syncPublicWarn: "Bu repo herkese açık: notlar herkesçe okunabilir.",
    syncEnabled: "Senkron açık",
    syncDevice: "Bu bilgisayarın adı",
    syncInterval: "Sıklık",
    syncMinutes: (n) => `${n} dk`,
    syncNow: "Şimdi senkronize et",
    syncLast: (ago) => `Son senkron: ${ago}`,
    syncNever: "Henüz senkronlanmadı",
    syncSummary: (up, down) => `↑ ${up} gönderildi · ↓ ${down} alındı`,
    syncConflicts: (n) => `${n} çakışma: diğer sürüm "(çakışma)" notu olarak eklendi`,
    syncSkipped: (n) => `${n} görsel 20 MB'tan büyük olduğu için gönderilmedi`,
    syncUnreadable: (n) => `Repodaki ${n} not dosyası okunamadı; düzeltilene kadar atlanıyor`,
    syncChangeRepo: "Repoyu değiştir",
    syncSignOut: "Bağlantıyı kes",
    syncSignOutHint: "Repo ve notlar olduğu gibi kalır.",
    toastSyncConnected: "GitHub bağlandı",
    toastSyncErr: "Senkron ayarı değiştirilemedi",
    toastExported: (file) => `Dışa aktarıldı: ${file}`,
    toastExportErr: "Dışa aktarma başarısız oldu",
    toastImported: (count) => `${count} not başarıyla içe aktarıldı`,
    toastImportUpToDate: "Tüm notlar zaten güncel (değişiklik yapılmadı)",
    toastImportErr: "JSON dosyası içe aktarılamadı",
    toastTrashEmptied: (count) => `${count} not kalıcı olarak silindi`,
    toastTemplateCreated: (name) => `"${name}" şablonu oluşturuldu`,
    toastBackupsOpened: "Otomatik yedekler klasörü açıldı",
    toastBackupsErr: "Yedek klasörü açılamadı",
    backupNowTooltip: "Şimdi yedek al: bütün notların (çöp dahil) kalıcı bir yedeği",
    toastBackupDone: "Yedek alındı",
    toastBackupNowErr: "Yedek alınamadı",
  },
  en: {
    untitledNote: "Untitled Note",
    untitledShort: "Untitled",
    readOnly: "Read-only",
    today: "Today",
    closeEsc: "Close (Esc)",
    languageLabel: "Language",

    newNoteShortcut: "New Note (Ctrl+N)",
    openHub: "Notes Manager (Hub)",
    pinOnTop: "Always on Top",
    unpin: "Unpin from Top",
    lockNote: "Lock Read-only (Ctrl+L)",
    unlockNote: "Unlock Note (Ctrl+L)",
    setReminder: "Set Reminder",
    reminderActive: "Reminder Active",
    collapseNote: "Collapse to Header (Ctrl+M)",
    expandNote: "Expand Note (Ctrl+M)",
    appearanceMenu: "Appearance, Tabs, Edge Dock & Archive",
    closeNote: "Close Note (Keep in Tray)",
    keepOpenOn: "Always open: can't be closed (click to allow closing)",
    keepOpenOff: "Keep open (removes the close button)",

    colorTheme: "Color Theme",
    opacity: "Opacity",
    fontSize: "Font Size",
    decreaseFont: "Decrease",
    increaseFont: "Increase",
    resetFont: "Reset (100%)",
    edgeDockTitle: "Edge Dock (Side Note)",
    addPageTab: "Add Page Tab",
    maxPagesReached: "Max 5 pages",
    obscureNote: "Hide content",
    unobscureNote: "Stop hiding",
    revealContent: "Show",
    obscuredPreview: "Hidden note",
    archive: "Archive",
    trash: "Trash",

    reminderTitle: "Reminder",
    in15Min: "In 15 min",
    in1Hour: "In 1 hour",
    tomorrow9: "Tomorrow 09:00",
    save: "Save",
    clearReminder: "Clear Reminder",
    removeReminderTooltip: "Remove Reminder",

    dockOpenNote: "Open note",
    dockDetach: "Detach from edge",
    dockTuck: "Tuck back into edge (Esc)",
    dockDropHint: (side) =>
      side === "left"
        ? "Release to dock left"
        : side === "top"
          ? "Release to dock to the top"
          : "Release to dock right",
    sideTabHint: "Click: open · Drag: move along the edge · Right-click: menu",
    dockHasReminder: "Reminder set",
    toastBulkDockTop: (count) => `Docked ${count} open notes to the top edge`,

    addPageTooltip: "Add new page",
    tabRenameHint: "Double-click to rename",
    closeTabTooltip: "Close tab",
    addTagTooltip: "Add tag",
    tagInputPlaceholder: "tag...",
    removeTagTooltip: (tag) => `Remove #${tag}`,

    editorPlaceholder: "Write a note, paste a screenshot, or drop a file...",
    titlePlaceholder: "Title...",
    headingH2: "Heading (H2)",
    checklist: "Checklist",
    bulletList: "Bullet List",
    codeBlock: "Code Block",
    bold: "Bold (Ctrl+B)",
    italic: "Italic (Ctrl+I)",
    strike: "Strikethrough",
    inlineCode: "Inline Code",
    copyableValue: "Copyable Value (Ctrl+Alt+C)",
    secretValue: "Secret Value (Ctrl+Alt+S)",
    copyValue: "Copy Value",
    revealValue: "Show",
    hideValue: "Hide",
    titleColor: "Title Color",
    textColor: "Text Color",
    highlightColor: "Highlight Color",
    defaultColor: "Default Color",
    removeHighlight: "Remove Highlight",
    copyContent: "Copy Content",
    copied: "Copied!",
    copyShort: "Copy",
    clearOrDeleteTooltip: "Clear Content or Delete Note",
    clearCompletedTasks: (count) => `Clear Completed (${count})`,
    clearContent: "Clear Content",
    deleteNote: "Delete Note",
    searchInNotePlaceholder: "Find in note...",
    prevMatch: "Previous (Shift+Enter)",
    nextMatch: "Next (Enter)",
    confirmExecutable: (path) =>
      `Are you sure you want to open this executable file?\n\n${path}`,

    paletteAriaLabel: "Quick Command Palette",
    palettePlaceholder: "Search notes, #tags, templates, or commands...",
    paletteEmpty: "No matching results",
    groupActions: "Actions",
    groupTemplates: "Templates",
    groupNotes: "Notes",
    actNewBlankNote: "Create Blank Note",
    actClipboardNote: "Create Note from Clipboard",
    actOpenHub: "Open Notes Manager (Hub)",
    actOpenBackups: "Open Auto-Backups Folder",
    last7Days: "Last 7 days",
    inArchive: "Archived",
    actInNoteSearch: "Find in Note",
    actLockNote: "Lock Note (Read-only)",
    actUnlockNote: "Unlock Note",
    actPinNote: "Always on Top",
    actUnpinNote: "Unpin from Top",
    actDockRight: "Dock to Right Edge (Side Note)",
    actAddTag: "Add Tag to This Note",
    actSwitchLanguage: "Dili Türkçe Yap (TR)",

    hubSubtitle: "Notes Manager",
    hubThemeTitle: "Hub Main Theme",
    hubThemeOnlyHint: "Hub Theme (Hub Only)",
    hubMainColor: "Hub Theme",
    bulkNoteSettings: "All Notes — Bulk Settings",
    bulkOpacity: "Bulk Opacity",
    bulkFontSize: "Bulk Font Size",
    bulkDecreaseFont: "Decrease All Notes Font",
    bulkIncreaseFont: "Increase All Notes Font",
    bulkDockAll: "Edge Dock Open Notes",
    bulkUndock: "Undock",
    minimize: "Minimize",
    close: "Close",
    hubSearchPlaceholder: "Search all notes & tabs... (Ctrl+F)",
    sectionNotes: (n) => `Notes (${n})`,
    sectionArchive: (n) => `Archive (${n})`,
    sectionTrash: (n) => `Trash (${n})`,
    emptyTrash: "Empty Trash",
    confirmEmptyTrash: "Sure? Confirm",
    showAllNotes: "Show Hidden Notes",
    hideAllNotes: "Hide All Notes",
    newNoteBtn: "New Note",
    templateMenuTooltip: "Create from template or clipboard",
    templatesHeading: "Templates",
    tagFilterAll: "All",
    emptySearch: "No notes match your search",
    emptyArchive: "No archived notes",
    emptyTrashText: "Trash is empty",
    emptyActive: "No active notes yet",
    emptyActiveHint:
      "Press Ctrl+N or use the tray icon to open a fresh sticky note.",
    emptyNotePreview: "Empty note...",
    tasksTooltip: (done, total) => `Tasks: ${done}/${total}`,
    tabsTooltip: (count) => `${count} tabs`,
    unarchive: "Unarchive",
    moveToTrash: "Move to Trash",
    restoreFromTrash: "Restore",
    deletePermanently: "Delete Permanently",
    confirmPermanentDelete: "Confirm permanent delete",
    deleteShortConfirm: "Delete?",
    autostartLabel: "Start automatically with Windows",
    backupsBtn: "Backups",
    backupsTooltip: "Open automatic daily local backups folder (last 7 days)",
    importBtn: "Import",
    importTooltip: "Restore notes from JSON backup",
    exportPrefix: "Export:",
    justNow: "Just now",
    minAgo: (n) => `${n}m ago`,
    hrAgo: (n) => `${n}h ago`,
    dayAgo: (n) => `${n}d ago`,

    toastBulkFont: (count, pct) => `Set font size of ${count} notes to ${pct}%`,
    toastBulkDockLeft: (count) => `Docked ${count} open notes to left edge`,
    toastBulkDockRight: (count) => `Docked ${count} open notes to right edge`,
    toastBulkUndock: (count) => `Undocked ${count} notes`,
    toastAutostartOn: "Enabled launch at Windows startup",
    toastAutostartOff: "Disabled launch at startup",
    toastAutostartErr: "Failed to update autostart setting",
    syncLabel: "Sync",
    syncOff: "Off",
    syncRunning: "Syncing…",
    syncFailed: "Error",
    syncDone: (ago) => `Synced · ${ago}`,
    syncTitle: "GitHub sync",
    syncIntro: "Keeps your notes in step across computers through a private GitHub repo.",
    syncUnavailable: "GitHub sign-in is not set up in this build.",
    syncSignIn: "Sign in with GitHub",
    syncCodeHint: "Enter this code on the GitHub page that opened, then approve:",
    syncCopy: "Copy",
    syncCopied: "Copied",
    syncOpenPage: "Open page",
    syncWaiting: "Waiting for approval…",
    syncCancel: "Cancel",
    syncExpired: "The code expired, try again.",
    syncDenied: "Sign-in was declined.",
    syncAccount: (name) => `GitHub: ${name}`,
    syncPickRepo: "Private repo for the notes:",
    syncNoRepos: "No repos found",
    syncConnect: "Connect",
    syncNewRepo: "or a new private repo:",
    syncCreate: "Create and connect",
    syncPublicWarn: "This repo is public: anyone can read the notes.",
    syncEnabled: "Sync on",
    syncDevice: "This computer's name",
    syncInterval: "Every",
    syncMinutes: (n) => `${n} min`,
    syncNow: "Sync now",
    syncLast: (ago) => `Last sync: ${ago}`,
    syncNever: "Not synced yet",
    syncSummary: (up, down) => `↑ ${up} sent · ↓ ${down} received`,
    syncConflicts: (n) => `${n} conflict(s): the other version was added as a "(çakışma)" note`,
    syncSkipped: (n) => `${n} image(s) over 20 MB were not uploaded`,
    syncUnreadable: (n) => `${n} note file(s) in the repo could not be read; skipped until fixed`,
    syncChangeRepo: "Change repo",
    syncSignOut: "Disconnect",
    syncSignOutHint: "The repo and the notes stay as they are.",
    toastSyncConnected: "GitHub connected",
    toastSyncErr: "Couldn't change sync settings",
    toastExported: (file) => `Exported: ${file}`,
    toastExportErr: "Export failed",
    toastImported: (count) => `Imported ${count} notes`,
    toastImportUpToDate: "All notes are already up to date",
    toastImportErr: "Failed to import JSON backup",
    toastTrashEmptied: (count) => `Permanently deleted ${count} notes`,
    toastTemplateCreated: (name) => `Created "${name}" template`,
    toastBackupsOpened: "Opened automatic backups folder",
    toastBackupsErr: "Could not open backups folder",
    backupNowTooltip: "Back up now: a lasting backup of every note (trash included)",
    toastBackupDone: "Backup saved",
    toastBackupNowErr: "Could not save the backup",
  },
};

export function getMessages(locale: AppLocale): Messages {
  return MESSAGES[locale] ?? MESSAGES.tr;
}

export function useAppLocale(): {
  locale: AppLocale;
  t: Messages;
  setLocale: (next: AppLocale) => Promise<void>;
} {
  const [locale, setLocaleState] = useState<AppLocale>(() => readCachedLocale());

  useEffect(() => {
    document.documentElement.lang = locale;
    writeCachedLocale(locale);
  }, [locale]);

  useEffect(() => {
    let active = true;
    stashApi
      .getAppLocale()
      .then((loc) => {
        if (active) {
          writeCachedLocale(loc);
          setLocaleState(loc);
        }
      })
      .catch(() => {});

    let unlisten: (() => void) | undefined;
    stashApi
      .onLocaleChanged((loc) => {
        if (active) {
          writeCachedLocale(loc);
          setLocaleState(loc);
        }
      })
      .then((fn) => {
        if (!active) fn();
        else unlisten = fn;
      });

    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const setLocale = async (next: AppLocale) => {
    writeCachedLocale(next);
    setLocaleState(next);
    try {
      await stashApi.setAppLocale(next);
    } catch {
      // ignore
    }
  };

  return { locale, t: getMessages(locale), setLocale };
}
