export interface MenuEntry {
  id: string;
  title: string;
  icon?: string;
}

export interface MenuViewState {
  entries: MenuEntry[];
  highlightedIndex: number;
  hint: string | null;
  query: string;
}

export interface DatePickRequest {
  anchorRect: DOMRect | null;
  selected: string | null;
  onSelect: (isoDate: string) => void;
  onCancel: () => void;
}
