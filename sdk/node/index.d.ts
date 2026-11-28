export type Layout = 'list' | 'grid' | 'strip' | 'list_detail' | 'emoji_grid';
export type SelectionStyle = 'border' | 'fill' | 'zoom';
export type ActionKind =
  | 'noop'
  | 'copy'
  | 'open'
  | 'exec'
  | 'plugin_action'
  | 'activate'
  | 'clip'
  | 'web'
  | 'query'
  | 'back';

export interface Catalog {
  layout?: Layout;
  placeholder?: string;
  empty?: string;
  columns?: number;
  card_width?: number;
  card_height?: number;
  spacing?: number;
  show_search?: boolean;
  show_footer?: boolean;
  selection_style?: SelectionStyle;
  filters?: string[];
}

export interface Node {
  type:
    | 'column'
    | 'row'
    | 'form'
    | 'label'
    | 'type_label'
    | 'icon'
    | 'shortcut_hint'
    | 'markdown'
    | 'image_preview'
    | 'text_input'
    | 'select'
    | 'list'
    | 'button';
  id: string;
  props?: Record<string, unknown>;
  children?: Node[];
  events?: Record<string, Record<string, unknown>>;
  accessibility_label?: string;
}

export interface Result {
  id: string;
  title: string;
  subtitle?: string;
  icon?: string;
  glyph?: string;
  keywords?: string;
  expression?: string;
  kind: ActionKind;
  value?: unknown;
  tag?: string;
  push?: boolean;
  preview?: Node | null;
}

export interface MenuAction {
  id: string;
  title: string;
  glyph?: string;
  shortcut?: string;
  action_type: ActionKind;
  action_value?: unknown;
  push?: boolean;
}

export interface View {
  results?: Result[];
  nodes?: Node[];
  actions?: MenuAction[];
  filters?: string[];
  catalog?: Catalog | null;
  error?: string | null;
  toast?: string | null;
}

export interface ToastOutcome {
  type: 'toast';
  title: string;
  body?: string;
  is_error?: boolean;
}

export interface ViewOutcome extends View {
  type: 'view';
}

export type Outcome = { type: 'ok' } | ToastOutcome | ViewOutcome;

export interface Host {
  pluginId: string;
  settings: Record<string, unknown>;
}

export interface Event {
  node_id: string;
  name: 'activate' | 'submit' | 'change' | 'filter' | string;
  value: unknown;
  inputs: Record<string, string>;
  query: string;
}

export declare const Nodes: {
  markdown(id: string, text: string): Node;
  label(id: string, text: string, wrap?: boolean): Node;
  imagePreview(id: string, source: string, alt?: string): Node;
  textInput(id: string, opts?: { text?: string; placeholder?: string; password?: boolean }): Node;
  select(id: string, options: string[], value?: string): Node;
  button(id: string, text: string, variant?: 'primary' | 'danger' | 'secondary'): Node;
  form(id: string, opts?: { title?: string; description?: string; error?: string; submitText?: string }, children?: Node[]): Node;
};

export declare const Results: {
  copy(id: string, title: string, value: string, extra?: Partial<Result>): Result;
  exec(id: string, title: string, argv: string[], extra?: Partial<Result>): Result;
  activate(id: string, title: string, value?: unknown, push?: boolean, extra?: Partial<Result>): Result;
};

export declare function serve(
  onSearch: (query: string, host: Host) => View | Promise<View>,
  onEvent?: ((event: Event, host: Host) => Outcome | Promise<Outcome>) | null,
): Promise<void>;
