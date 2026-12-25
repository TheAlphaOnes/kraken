/** Holds events until the one reader asks for them. */
export class EventQueue<T> {
  private readonly events: T[] = [];
  private wake: ((event: T) => void) | null = null;

  push(event: T): void {
    if (!this.wake) {
      this.events.push(event);
      return;
    }
    this.wake(event);
    this.wake = null;
  }

  /** Whether such an event waits. */
  has(isWanted: (event: T) => boolean): boolean {
    return this.events.some(isWanted);
  }

  /** Takes out such events, but none after the first that is an end. */
  take(isWanted: (event: T) => boolean, isEnd: (event: T) => boolean): T[] {
    const end = this.events.findIndex(isEnd);
    const before = this.events.splice(0, end < 0 ? this.events.length : end);
    this.events.unshift(...before.filter((event) => !isWanted(event)));
    return before.filter(isWanted);
  }

  next(): Promise<T> {
    const event = this.events.shift();
    if (event !== undefined) return Promise.resolve(event);
    return new Promise((resolve) => {
      this.wake = resolve;
    });
  }
}
