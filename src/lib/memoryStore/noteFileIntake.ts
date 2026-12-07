type Intake = (files: File[]) => Promise<unknown>;

const intakes = new Map<string, Intake>();
const waiting = new Map<string, File[]>();

export function receiveNoteFiles(memoryId: string, intake: Intake) {
  intakes.set(memoryId, intake);
  const held = waiting.get(memoryId);
  if (held) {
    waiting.delete(memoryId);
    void intake(held);
  }
  return function stopReceiving() {
    if (intakes.get(memoryId) === intake) intakes.delete(memoryId);
  };
}

export function deliverNoteFiles(memoryId: string, files: File[]) {
  const intake = intakes.get(memoryId);
  if (intake) void intake(files);
  else waiting.set(memoryId, files);
}
