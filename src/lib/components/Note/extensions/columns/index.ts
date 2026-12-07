import { Gapcursor } from "@tiptap/extensions";
import { Column, Columns } from "./extension";

export const columnsExtensions = [Columns, Column, Gapcursor];

export { columnsContext } from "./context";
export type { ColumnsContext } from "./context";
