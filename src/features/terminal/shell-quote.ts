const SAFE = /^[\p{L}\p{N}_@%+=:,./-]+$/u;

/** Writes file paths as separate shell arguments. */
export function quotePaths(paths: string[]): string {
  return paths
    .map((path) => (SAFE.test(path) ? path : `'${path.replace(/'/g, "'\\''")}'`))
    .join(" ");
}
