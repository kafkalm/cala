// UI state for recently interacted-with cards and sessions. Rendering a
// row is a read and must not change which user interaction we remember.
export class RecentMap<T> extends Map<string, T> {
  constructor(private readonly limit: number) {
    super();
  }

  override set(key: string, value: T) {
    this.delete(key);
    super.set(key, value);
    if (this.size > this.limit) this.delete(this.keys().next().value!);
    return this;
  }
}
