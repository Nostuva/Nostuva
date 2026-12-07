export interface StreamSlice {
  offset: number;
  length: number;
}

export interface StreamOptions {
  loop: boolean;
  ahead: number;
  concurrency: number;
  premultiply: boolean;
}

export type Decode = (blob: Blob, premultiply: boolean) => Promise<ImageBitmap>;

export function decodeBitmap(
  blob: Blob,
  premultiply: boolean,
): Promise<ImageBitmap> {
  return createImageBitmap(blob, {
    premultiplyAlpha: premultiply ? "premultiply" : "none",
    colorSpaceConversion: "none",
  });
}

export class FrameStream {
  failed = false;
  decodedTotal = 0;
  private position = 0;
  private readonly decoded = new Map<number, ImageBitmap | null>();
  private readonly pending = new Set<number>();
  private closed = false;

  constructor(
    private readonly source: Blob,
    private readonly slices: readonly StreamSlice[],
    private options: StreamOptions,
    private readonly decode: Decode = decodeBitmap,
  ) {
    this.pump();
  }

  get count(): number {
    return this.slices.length;
  }

  get held(): number {
    let count = 0;
    for (const bitmap of this.decoded.values()) if (bitmap) count += 1;
    return count;
  }

  private wrap(index: number): number {
    if (!this.options.loop) return index;
    const n = this.slices.length;
    return ((index % n) + n) % n;
  }

  setAhead(ahead: number): void {
    if (this.closed) return;
    if (ahead === this.options.ahead) return;
    this.options = { ...this.options, ahead };
    this.trim();
    this.pump();
  }

  seek(index: number): void {
    if (this.closed) return;
    this.position = this.wrap(index);
    this.trim();
    this.pump();
  }

  frame(index: number): ImageBitmap | null | undefined {
    return this.decoded.get(this.wrap(index));
  }

  readyAhead(): number {
    let count = 0;
    while (count < this.options.ahead) {
      const index = this.position + count;
      if (!this.options.loop && index >= this.slices.length) break;
      if (!this.decoded.has(this.wrap(index))) break;
      count += 1;
    }
    return count;
  }

  decodedThrough(): number {
    return this.position + this.readyAhead();
  }

  private wanted(index: number): boolean {
    const n = this.slices.length;
    const distance = this.options.loop
      ? (index - this.position + n) % n
      : index - this.position;
    return distance >= -1 && distance < this.options.ahead;
  }

  private trim(): void {
    for (const [index, bitmap] of this.decoded) {
      if (this.wanted(index)) continue;
      bitmap?.close();
      this.decoded.delete(index);
    }
  }

  private pump(): void {
    if (this.closed) return;
    for (let step = 0; step < this.options.ahead; step += 1) {
      if (this.pending.size >= this.options.concurrency) return;
      const raw = this.position + step;
      if (!this.options.loop && raw >= this.slices.length) return;
      const index = this.wrap(raw);
      if (this.decoded.has(index) || this.pending.has(index)) continue;
      this.start(index);
    }
  }

  private start(index: number): void {
    const slice = this.slices[index];
    if (slice.length === 0) {
      this.decoded.set(index, null);
      return;
    }
    this.pending.add(index);
    this.decode(
      this.source.slice(slice.offset, slice.offset + slice.length),
      this.options.premultiply,
    )
      .then(bitmap => {
        this.pending.delete(index);
        if (this.closed || !this.wanted(index)) {
          bitmap.close();
        } else {
          this.decoded.set(index, bitmap);
          this.decodedTotal += 1;
        }
        this.pump();
      })
      .catch(error => {
        this.pending.delete(index);
        if (this.closed) return;
        this.failed = true;
        console.warn(`room stream frame ${index} failed`, error);
      });
  }

  close(): void {
    this.closed = true;
    for (const bitmap of this.decoded.values()) bitmap?.close();
    this.decoded.clear();
  }
}
