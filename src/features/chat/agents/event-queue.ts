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

  next(): Promise<T> {
    const event = this.events.shift();
    if (event !== undefined) return Promise.resolve(event);
    return new Promise((resolve) => {
      this.wake = resolve;
    });
  }
}
