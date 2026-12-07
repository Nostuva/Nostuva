import { SvelteMap } from "svelte/reactivity";
import { listen } from "@tauri-apps/api/event";
import { error } from "@tauri-apps/plugin-log";
import { getDb } from "$lib/db";

export interface EnrichmentError {
  jobType: string;
  error: string;
}

interface MemoryJobState {
  active: string[];
  running: string[];
  completed: string[];
  errors: EnrichmentError[];
}

function createEnrichmentStore() {
  const jobsByMemory = new SvelteMap<string, MemoryJobState>();

  listen<{
    memory_id: string;
    job_type: string;
    status: string;
    error?: string;
  }>("enrichment:progress", event => {
    const { memory_id, job_type, status, error: jobError } = event.payload;
    const current = jobsByMemory.get(memory_id);
    if (!current) return;

    const newState: MemoryJobState = {
      active:
        status === "pending"
          ? current.active
          : current.active.filter(jt => jt !== job_type),
      running: current.running.filter(jt => jt !== job_type),
      completed:
        status === "completed"
          ? [...current.completed, job_type]
          : current.completed,
      errors:
        status === "failed"
          ? [
              ...current.errors,
              { jobType: job_type, error: jobError ?? "Unknown error" },
            ]
          : current.errors,
    };

    jobsByMemory.set(memory_id, newState);

    if (newState.active.length === 0 && newState.errors.length === 0) {
      setTimeout(() => {
        const cur = jobsByMemory.get(memory_id);
        if (cur && cur.active.length === 0) {
          jobsByMemory.delete(memory_id);
        }
      }, 2000);
    }
  });

  return {
    get jobsByMemory() {
      return jobsByMemory;
    },

    async initFromDB() {
      try {
        const db = await getDb();
        const rows = await db.select<
          { memory_id: string; job_type: string; status: string }[]
        >(
          `SELECT memory_id, job_type, status FROM enrichment_jobs WHERE status IN ('pending', 'running')`,
        );
        for (const row of rows) {
          const existing = jobsByMemory.get(row.memory_id);
          if (existing) {
            if (!existing.active.includes(row.job_type)) {
              jobsByMemory.set(row.memory_id, {
                ...existing,
                active: [...existing.active, row.job_type],
                running:
                  row.status === "running"
                    ? [...existing.running, row.job_type]
                    : existing.running,
              });
            }
          } else {
            jobsByMemory.set(row.memory_id, {
              active: [row.job_type],
              running: row.status === "running" ? [row.job_type] : [],
              completed: [],
              errors: [],
            });
          }
        }
      } catch (e) {
        const message = e instanceof Error ? e.message : String(e);
        error(`Failed to init enrichment state from DB: ${message}`);
      }
    },

    startEnrichment(memoryId: string, jobTypes: string[]) {
      jobsByMemory.set(memoryId, {
        active: [...jobTypes],
        running: [],
        completed: [],
        errors: [],
      });
    },

    async reconcile(memoryId: string, jobIds: string[]) {
      try {
        const db = await getDb();
        const requested = jobIds.length
          ? ` OR id IN (${jobIds.map((_, i) => `$${i + 2}`).join(", ")})`
          : "";
        const rows = await db.select<
          {
            id: string;
            job_type: string;
            status: string;
            error: string | null;
          }[]
        >(
          `SELECT id, job_type, status, error FROM enrichment_jobs WHERE memory_id = $1 AND (status IN ('pending', 'running')${requested})`,
          [memoryId, ...jobIds],
        );
        const current = jobsByMemory.get(memoryId) ?? {
          active: [],
          running: [],
          completed: [],
          errors: [],
        };
        const run = rows.filter(row => jobIds.includes(row.id));
        const failed = run.filter(row => row.status === "failed");
        jobsByMemory.set(memoryId, {
          active: [
            ...new Set(
              rows
                .filter(
                  row => row.status === "pending" || row.status === "running",
                )
                .map(row => row.job_type),
            ),
          ],
          running: rows
            .filter(row => row.status === "running")
            .map(row => row.job_type),
          completed: jobIds.length
            ? run
                .filter(row => row.status === "completed")
                .map(row => row.job_type)
            : current.completed,
          errors: [
            ...current.errors,
            ...failed
              .filter(
                row => !current.errors.some(e => e.jobType === row.job_type),
              )
              .map(row => ({
                jobType: row.job_type,
                error: row.error ?? "Unknown error",
              })),
          ],
        });
      } catch (e) {
        const message = e instanceof Error ? e.message : String(e);
        error(
          `Failed to reconcile enrichment state for [${memoryId}]: ${message}`,
        );
      }
    },

    async releaseUnqueued(memoryId: string) {
      try {
        const db = await getDb();
        const rows = await db.select<{ job_type: string; status: string }[]>(
          `SELECT job_type, status FROM enrichment_jobs WHERE memory_id = $1 AND status IN ('pending', 'running')`,
          [memoryId],
        );
        const current = jobsByMemory.get(memoryId);
        if (!current) return;
        jobsByMemory.set(memoryId, {
          ...current,
          active: rows.map(row => row.job_type),
          running: rows
            .filter(row => row.status === "running")
            .map(row => row.job_type),
        });
      } catch (e) {
        const message = e instanceof Error ? e.message : String(e);
        error(
          `Failed to release enrichment state for [${memoryId}]: ${message}`,
        );
      }
    },

    isEnriching(memoryId: string): boolean {
      return (jobsByMemory.get(memoryId)?.active.length ?? 0) > 0;
    },

    getState(memoryId: string): MemoryJobState | undefined {
      return jobsByMemory.get(memoryId);
    },

    dismissError(memoryId: string, jobType: string) {
      const current = jobsByMemory.get(memoryId);
      if (!current) return;
      const newErrors = current.errors.filter(e => e.jobType !== jobType);
      jobsByMemory.set(memoryId, { ...current, errors: newErrors });
    },
  };
}

export const enrichmentStore = createEnrichmentStore();
