// Only retry reads. Starting a login or connection twice can replace the live draft.
export async function readStatus<T>(read: () => Promise<T>, active: () => boolean): Promise<T> {
  for (let attempt = 0; ; attempt++) {
    try {
      return await read();
    } catch (error) {
      const status = (error as { status?: number })?.status;
      if (!active() || attempt >= 2 || (status && status < 500 && status !== 408 && status !== 429))
        throw error;
      await new Promise(resolve => setTimeout(resolve, 1000 * 2 ** attempt));
      if (!active()) throw error;
    }
  }
}
