import { SECRET_MASK } from "./copyable";
import type { AppLocale } from "./i18n";
import type { CreateNoteInput, ThemeId } from "./types";

export interface NoteTemplate {
  id: string;
  name: string;
  description: string;
  color: ThemeId;
  tags: string[];
  build: () => CreateNoteInput;
}

function todayDateLabel(locale: AppLocale): string {
  return new Date().toLocaleDateString(locale === "en" ? "en-US" : "tr-TR", {
    day: "numeric",
    month: "long",
  });
}

function copyable(text: string, secret = false): string {
  return `<span data-type="copyable"${secret ? ' data-secret="true"' : ""}>${text}</span>`;
}

function taskItem(text: string, checked = false): string {
  return `<li data-type="taskItem" data-checked="${checked ? "true" : "false"}"><label><input type="checkbox"${checked ? ' checked="checked"' : ""}><span></span></label><div><p>${text}</p></div></li>`;
}

export function getNoteTemplates(locale: AppLocale = "tr"): NoteTemplate[] {
  if (locale === "en") {
    return [
      {
        id: "daily-plan",
        name: "Daily Plan",
        description: "Priorities, to-dos, and quick daily notes",
        color: "amber",
        tags: ["daily"],
        build: () => ({
          title: `Daily Plan — ${todayDateLabel("en")}`,
          color: "amber",
          tags: ["daily"],
          content:
            "<h2>Priorities</h2>" +
            `<ul data-type="taskList">${taskItem("Top priority task")}${taskItem("Second priority")}${taskItem("Follow-up item")}</ul>` +
            "<h2>Notes</h2><p></p>",
          plain_text:
            "Priorities\nTop priority task\nSecond priority\nFollow-up item\nNotes",
        }),
      },
      {
        id: "meeting-notes",
        name: "Meeting Notes",
        description: "Attendees, agenda, and action items",
        color: "sky",
        tags: ["meeting"],
        build: () => ({
          title: `Meeting — ${todayDateLabel("en")}`,
          color: "sky",
          tags: ["meeting"],
          content:
            "<p><strong>Attendees:</strong> </p>" +
            "<h2>Agenda</h2><ul><li><p>Topic 1</p></li><li><p>Topic 2</p></li></ul>" +
            `<h2>Action Items</h2><ul data-type="taskList">${taskItem("Decision / follow-up")}</ul>`,
          plain_text:
            "Attendees:\nAgenda\nTopic 1\nTopic 2\nAction Items\nDecision / follow-up",
        }),
      },
      {
        id: "code-snippet",
        name: "Code / Snippet",
        description: "Syntax-highlighted code block with summary",
        color: "graphite",
        tags: ["code"],
        build: () => ({
          title: "Code Snippet",
          color: "graphite",
          tags: ["code"],
          content:
            "<p>Purpose:</p>" +
            '<pre><code class="language-typescript">// Paste your code here\n</code></pre>',
          plain_text: "Purpose:\n// Paste your code here",
        }),
      },
      {
        id: "quick-checklist",
        name: "Quick Checklist",
        description: "Clean, focused task list",
        color: "sage",
        tags: ["list"],
        build: () => ({
          title: "Checklist",
          color: "sage",
          tags: ["list"],
          content: `<ul data-type="taskList">${taskItem("Item 1")}${taskItem("Item 2")}${taskItem("Item 3")}</ul>`,
          plain_text: "Item 1\nItem 2\nItem 3",
        }),
      },
      {
        id: "account-details",
        name: "Account Details",
        description: "A user name and a password, each copied with one click",
        color: "lavender",
        tags: ["account"],
        build: () => ({
          title: "Account",
          color: "lavender",
          tags: ["account"],
          content:
            "<p><strong>Site:</strong> </p>" +
            `<p><strong>User name:</strong> ${copyable("user name")}</p>` +
            `<p><strong>Password:</strong> ${copyable("password", true)}</p>`,
          plain_text: `Site:\nUser name: user name\nPassword: ${SECRET_MASK}`,
        }),
      },
    ];
  }

  return [
    {
      id: "daily-plan",
      name: "Günlük Plan",
      description: "Öncelikler, yapılacaklar ve gün sonu notu",
      color: "amber",
      tags: ["günlük"],
      build: () => ({
        title: `Günlük Plan — ${todayDateLabel("tr")}`,
        color: "amber",
        tags: ["günlük"],
        content:
          "<h2>Öncelikler</h2>" +
          `<ul data-type="taskList">${taskItem("En önemli görev")}${taskItem("İkinci öncelik")}${taskItem("Takip edilecek iş")}</ul>` +
          "<h2>Notlar</h2><p></p>",
        plain_text:
          "Öncelikler\nEn önemli görev\nİkinci öncelik\nTakip edilecek iş\nNotlar",
      }),
    },
    {
      id: "meeting-notes",
      name: "Toplantı Notu",
      description: "Katılımcılar, gündem ve aksiyon maddeleri",
      color: "sky",
      tags: ["toplantı"],
      build: () => ({
        title: `Toplantı — ${todayDateLabel("tr")}`,
        color: "sky",
        tags: ["toplantı"],
        content:
          "<p><strong>Katılımcılar:</strong> </p>" +
          "<h2>Gündem</h2><ul><li><p>Konu 1</p></li><li><p>Konu 2</p></li></ul>" +
          `<h2>Aksiyonlar</h2><ul data-type="taskList">${taskItem("Karar / takip maddesi")}</ul>`,
        plain_text:
          "Katılımcılar:\nGündem\nKonu 1\nKonu 2\nAksiyonlar\nKarar / takip maddesi",
      }),
    },
    {
      id: "code-snippet",
      name: "Kod / Snippet",
      description: "Kod bloğu ve kısa açıklama",
      color: "graphite",
      tags: ["kod"],
      build: () => ({
        title: "Kod Parçası",
        color: "graphite",
        tags: ["kod"],
        content:
          "<p>Ne işe yarar:</p>" +
          '<pre><code class="language-typescript">// Kodunu buraya yapıştır\n</code></pre>',
        plain_text: "Ne işe yarar:\n// Kodunu buraya yapıştır",
      }),
    },
    {
      id: "quick-checklist",
      name: "Hızlı Checklist",
      description: "Sade kontrol listesi",
      color: "sage",
      tags: ["liste"],
      build: () => ({
        title: "Kontrol Listesi",
        color: "sage",
        tags: ["liste"],
        content: `<ul data-type="taskList">${taskItem("Madde 1")}${taskItem("Madde 2")}${taskItem("Madde 3")}</ul>`,
        plain_text: "Madde 1\nMadde 2\nMadde 3",
      }),
    },
    {
      id: "account-details",
      name: "Hesap Bilgileri",
      description: "Tek tıkla kopyalanan kullanıcı adı ve şifre",
      color: "lavender",
      tags: ["hesap"],
      build: () => ({
        title: "Hesap",
        color: "lavender",
        tags: ["hesap"],
        content:
          "<p><strong>Site:</strong> </p>" +
          `<p><strong>Kullanıcı:</strong> ${copyable("kullanıcı adı")}</p>` +
          `<p><strong>Şifre:</strong> ${copyable("şifre", true)}</p>`,
        plain_text: `Site:\nKullanıcı: kullanıcı adı\nŞifre: ${SECRET_MASK}`,
      }),
    },
  ];
}

export const NOTE_TEMPLATES = getNoteTemplates("tr");
