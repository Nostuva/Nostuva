import { formatDate, type FormatDateOptions } from "./formatDate";

export function formatDateTime(
  value: Date | string | number,
  options: FormatDateOptions,
): string {
  const day = formatDate(value, options);
  if (!day) return "";
  const time = new Date(value).toLocaleTimeString(undefined, {
    hour: "numeric",
    minute: "2-digit",
  });
  return `${day}, ${time}`;
}
