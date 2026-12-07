export type BlockKind = "tag" | "date" | "type" | "has" | "text";

export type Block = {
  kind: BlockKind;
  values: string[];
  negated: boolean;
  exact: boolean;
};

export type DateGranularity = "year" | "month" | "day" | "week" | "range";

export type DateReading = {
  granularity: DateGranularity;
  from_ms: number;
  to_ms: number;
};

export type BlockReading = DateReading | string | null;

export type ParsedBlock = {
  block: Block;
  reading: BlockReading;
  error?: string | null;
};

export type ParsedSearchText = {
  blocks: ParsedBlock[];
  rest: string;
};

export type BlockMatch = {
  index: number;
  matches: boolean;
};
