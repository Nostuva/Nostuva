import { UNDO_DURATION } from "$lib/activity/model";
import { activity, notice } from "$lib/runes/activity.svelte";

export function showImportProgress(
  workId: string,
  phase: "Checking files" | "Adding files",
  completed: number,
  total: number,
) {
  activity.startWork(
    workId,
    "import",
    `${phase} · ${completed} of ${total}`,
    total > 0 ? completed / total : 0,
  );
}

interface FailedImport {
  name: string;
  reason: string;
}

export function createImportReport(protectedSpace = false) {
  const added: string[] = [];
  const failed: FailedImport[] = [];
  let addedCount = 0;
  let failedCount = 0;
  let skippedCount = 0;

  function lines(names: string[], reasons?: string[]): string {
    return names
      .map((name, index) => (reasons ? `${name}: ${reasons[index]}` : name))
      .map(line => `  ${line}`)
      .join("\n");
  }

  function detail(): string {
    const sections: string[] = [];
    if (failed.length) {
      sections.push(
        `Failed (${failed.length})\n${lines(
          failed.map(item => item.name),
          failed.map(item => item.reason),
        )}`,
      );
    }
    if (added.length) sections.push(`Added (${added.length})\n${lines(added)}`);
    return sections.join("\n\n");
  }

  return {
    added(name = "") {
      addedCount++;
      if (!protectedSpace) added.push(name);
    },
    failed(name = "", reason = "") {
      failedCount++;
      if (!protectedSpace) failed.push({ name, reason });
    },
    skip(count: number) {
      skippedCount += count;
    },
    get addedCount() {
      return addedCount;
    },
    publish(interruptedTotal?: number) {
      if (protectedSpace) {
        const settled = addedCount + failedCount + skippedCount;
        const total = interruptedTotal ?? settled;
        const locked = total - settled;
        const unit = total === 1 ? "file" : "files";
        const summary = `${addedCount} of ${total} ${unit} added`;
        const title =
          locked > 0
            ? `${summary}. ${locked} ${locked === 1 ? "wasn't" : "weren't"} added because the space locked.`
            : summary;
        if (failedCount || skippedCount) {
          const details = [
            failedCount
              ? `Could not add ${failedCount} ${failedCount === 1 ? "file" : "files"}.`
              : "",
            skippedCount
              ? `Skipped ${skippedCount} ${skippedCount === 1 ? "photo" : "photos"} with location data.`
              : "",
          ]
            .filter(Boolean)
            .join("\n");
          notice.error(title, details);
          return;
        }
        if (locked > 0) {
          notice.note(title, UNDO_DURATION);
          return;
        }
      }
      if (failed.length === 0) {
        if (addedCount === 1) notice.silent("File added");
        else if (addedCount > 1)
          notice.silent(
            `${addedCount} files added`,
            protectedSpace ? undefined : detail(),
          );
        return;
      }
      if (failed.length === 1 && added.length === 0) {
        notice.error(`Couldn't add "${failed[0].name}"`, failed[0].reason);
        return;
      }
      const total = added.length + failed.length;
      notice.error(
        added.length
          ? `${added.length} of ${total} files added`
          : `Couldn't add ${failed.length} files`,
        detail(),
      );
    },
  };
}
