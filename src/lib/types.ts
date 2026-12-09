export type DockSide = "left" | "right";

/** A tucked edge tab drawn by a shared edge rail window. */
export interface RailTab {
  id: string;
  title: string;
  color: string;
  opacity: number;
  /** Top of the tab, logical px from the top of the rail (= top of the monitor). */
  y: number;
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

export interface NoteTabSummary {
  id: string;
  title: string;
  plain_text: string;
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
