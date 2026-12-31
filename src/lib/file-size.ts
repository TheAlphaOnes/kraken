/** Such as "2.4 MB". */
export function fileSize(bytes: number): string {
  const [unit, name] = bytes < 1e6 ? [1e3, "KB"] : bytes < 1e9 ? [1e6, "MB"] : [1e9, "GB"];
  const count = bytes / unit;
  return `${count < 10 ? count.toFixed(1) : Math.round(count)} ${name}`;
}
