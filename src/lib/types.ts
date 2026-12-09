export type DockSide = "left" | "right" | "top";

/** A tucked edge tab drawn by a shared edge rail window. */
export interface RailTab {
  id: string;
  title: string;
  color: string;
  opacity: number;
  /** A reminder is set and has not fired yet: the tab shows a small bell. */
  has_reminder: boolean;
  /** Start of the tab along its edge, logical px from the rail start
   *  (the monitor's top on the sides, its left end on top). */
  offset: number;
}

export interface RailSnapshot {
  side: DockSide;
  tabs: RailTab[];
}

export type ThemeId =
  | "amber"
  | "sage"
  | "sky"
  | "lavender"
  | "rose"
  | "pearl"
  | "graphite"
  | "midnight";

export interface WindowBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface NoteWindowState {
  x: number;
  y: number;
  width: number;
  height: number;
  is_pinned: boolean;
  is_open: boolean;
  is_collapsed: boolean;
  is_locked: boolean;
  /** "Keep open": the note hides its close button and cannot be closed from its window. */
  keep_open?: boolean;
  /** "Hidden": the content is blurred until shown, and previews of it are hidden. */
  is_obscured?: boolean;
  dock_side: DockSide | null;
  opacity: number;
  font_scale: number;
  pre_collapse_height?: number;
  pre_dock_bounds?: WindowBounds;
}

export interface NoteTab {
  id: string;
  note_id: string;
  title: string;
  content: string;
  plain_text: string;
  position: number;
  updated_at: string;
}

export type PreviewLineKind = "heading" | "text" | "bullet" | "task" | "code";

/** One line of a note's start as the Hub draws it (see `buildNotePreview`). */
export interface PreviewLine {
  kind: PreviewLineKind;
  text: string;
  /** A checklist item that is done */
  checked: boolean;
}

export interface NoteTabSummary {
  id: string;
  title: string;
  plain_text: string;
  /** The tab's first lines with their kind; missing from older backends */
  preview?: PreviewLine[];
}

export interface NoteSummary {
  id: string;
  title: string;
  title_color?: string | null;
  color: ThemeId | string;
  tags?: string[];
  is_archived: boolean;
  deleted_at: string | null;
  reminder_at: string | null;
  reminder_notified: boolean;
  active_tab_id: string;
  tab_count: number;
  tabs: NoteTabSummary[];
  checklist_done: number;
  checklist_total: number;
  created_at: string;
  updated_at: string;
  window: NoteWindowState;
}

export interface NoteRecord {
  id: string;
  title: string;
  title_color?: string | null;
  color: ThemeId | string;
  tags?: string[];
  is_archived: boolean;
  deleted_at: string | null;
  reminder_at: string | null;
  reminder_notified: boolean;
  active_tab_id: string;
  tabs: NoteTab[];
  created_at: string;
  updated_at: string;
  window: NoteWindowState;
}

export interface CreateNoteInput {
  title?: string;
  content?: string;
  plain_text?: string;
  color?: ThemeId;
  tags?: string[];
}

export interface DroppedFileItem {
  path: string;
  name: string;
  is_dir: boolean;
}

/** Most pages (tabs) one note can have. Same as MAX_TABS_PER_NOTE in src-tauri/src/state.rs. */
export const MAX_TABS_PER_NOTE = 5;
