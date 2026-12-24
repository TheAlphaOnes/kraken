/** `feat(server): read the port` is `read-the-port`. */
export function branchNameOf(message: string): string {
  const subject = message
    .trim()
    .split("\n", 1)[0]
    .replace(/^[a-z]+(\([^)]*\))?!?:\s*/i, "");
  const words = subject.toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? [];
  return words.slice(0, 6).join("-");
}
