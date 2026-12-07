import {
  defaultOpenPage,
  sourceIdentity,
  type OpenPageSelection,
  type SourceIdentity,
} from "./source";

export type OpenPageLoader = (
  previous: readonly SourceIdentity[],
) => Promise<OpenPageSelection>;

export class OpenPageSession {
  private active = false;
  private epoch = 0;
  private previous: SourceIdentity[] = [];

  constructor(
    private readonly load: OpenPageLoader,
    private readonly publish: (selection: OpenPageSelection) => void,
  ) {}

  start() {
    if (this.active) return;
    this.active = true;
    this.refresh();
  }

  refresh() {
    if (!this.active) return;
    const epoch = ++this.epoch;
    this.publish(defaultOpenPage());
    void this.load(this.previous).then(
      selection => {
        if (!this.active || epoch !== this.epoch) return;
        const sources = selection.sources.slice(0, 3);
        this.previous = sources.map(sourceIdentity);
        this.publish({ ...selection, sources });
      },
      () => {
        if (!this.active || epoch !== this.epoch) return;
        this.previous = [];
        this.publish(defaultOpenPage());
      },
    );
  }

  stop() {
    this.active = false;
    this.epoch += 1;
    this.previous = [];
    this.publish(defaultOpenPage());
  }
}
