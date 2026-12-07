import {
  FULL_LINE_WIDTH,
  type DefaultStyle,
  type DefaultStyleKey,
} from "./defaultStyle";
import { FONTS } from "./fonts";

export interface WritingOption<Key extends DefaultStyleKey> {
  id: string;
  label: string;
  value: DefaultStyle[Key] | null;
  todays?: true;
}

type OptionTable = { [Key in DefaultStyleKey]: readonly WritingOption<Key>[] };

export const WRITING_OPTIONS: OptionTable = {
  fontFamily: [
    { id: "system", label: "System", value: null, todays: true },
    ...FONTS.map(font => ({ id: font.id, label: font.label, value: font.id })),
  ],
  fontSize: [
    { id: "15", label: "15", value: 15 },
    { id: "16", label: "16", value: 16, todays: true },
    { id: "17", label: "17", value: 17 },
    { id: "18", label: "18", value: 18 },
    { id: "19", label: "19", value: 19 },
    { id: "20", label: "20", value: 20 },
    { id: "22", label: "22", value: 22 },
  ],
  lineHeight: [
    { id: "1.4", label: "1.4", value: 1.4 },
    { id: "1.55", label: "1.55", value: 1.55 },
    { id: "1.75", label: "1.75", value: 1.75, todays: true },
    { id: "1.9", label: "1.9", value: 1.9 },
    { id: "2.1", label: "2.1", value: 2.1 },
  ],
  paragraphSpacing: [
    { id: "0.15", label: "0.15", value: 0.15, todays: true },
    { id: "0.5", label: "0.5", value: 0.5 },
    { id: "0.8", label: "0.8", value: 0.8 },
    { id: "1.2", label: "1.2", value: 1.2 },
    { id: "1.6", label: "1.6", value: 1.6 },
  ],
  lineWidth: [
    { id: "narrow", label: "Narrow", value: 52 },
    { id: "medium", label: "Medium", value: 72 },
    { id: "wide", label: "Wide", value: 88, todays: true },
    { id: "full", label: "Full", value: FULL_LINE_WIDTH },
  ],
};

function optionsFor(
  key: DefaultStyleKey,
): readonly WritingOption<DefaultStyleKey>[] {
  return WRITING_OPTIONS[key] as readonly WritingOption<DefaultStyleKey>[];
}

export function optionIdFor(key: DefaultStyleKey, style: DefaultStyle): string {
  const options = optionsFor(key);
  const value = style[key];
  if (value === undefined) {
    return options.find(option => option.todays)?.id ?? "";
  }
  return options.find(option => option.value === value)?.id ?? "";
}

export function valueForOption(
  key: DefaultStyleKey,
  id: string,
): DefaultStyle[DefaultStyleKey] | null {
  const option = optionsFor(key).find(candidate => candidate.id === id);
  if (!option || option.todays) return null;
  return option.value;
}
