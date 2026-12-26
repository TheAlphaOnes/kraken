export interface ListGroup<T> {
  title: string;
  /** With their places in the whole list, for the keyboard. */
  rows: { row: T; index: number }[];
}

/** The rows of a list under their headings. Those of one group stand together already. */
export function inGroups<T extends { group: string }>(rows: readonly T[]): ListGroup<T>[] {
  const groups: ListGroup<T>[] = [];
  rows.forEach((row, index) => {
    if (groups[groups.length - 1]?.title !== row.group) groups.push({ title: row.group, rows: [] });
    groups[groups.length - 1].rows.push({ row, index });
  });
  return groups;
}
