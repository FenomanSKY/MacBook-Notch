export type NoteField = "title" | "body";
export type NoteEdit = { field: NoteField; before: string; value: string; seq: number };
export type OverlayPlacement = { onTop: boolean; collapsed: boolean };
export type OverlayView = {
  title: string; body: string; color: string | null; theme: "dark" | "light";
  tasks: { id: string; text: string; done: boolean }[];
  attachments: number;
  ack: Record<NoteField, number>; revision: number;
};

function textChange(from: string, to: string) {
  let start = 0;
  while (start < from.length && start < to.length && from[start] === to[start]) start++;
  let end = from.length;
  let toEnd = to.length;
  while (end > start && toEnd > start && from[end - 1] === to[toEnd - 1]) {
    end--;
    toEnd--;
  }
  return { start, end, text: to.slice(start, toEnd) };
}

// Apply changes on either side of a concurrent edit. Overlapping replacements use the latest input.
export function mergeNoteText(before: string, value: string, current: string): string {
  if (value === before || value === current) return current;
  if (before === current) return value;
  const mine = textChange(before, value);
  const other = textChange(before, current);
  const offset = other.text.length - (other.end - other.start);
  if (mine.end <= other.start) return current.slice(0, mine.start) + mine.text + current.slice(mine.end);
  if (other.end <= mine.start) return current.slice(0, mine.start + offset) + mine.text + current.slice(mine.end + offset);
  return current.slice(0, Math.min(mine.start, other.start))
    + before.slice(Math.min(mine.start, other.start), mine.start) + mine.text
    + before.slice(mine.end, Math.max(mine.end, other.end))
    + current.slice(Math.max(mine.end, other.end) + offset);
}
