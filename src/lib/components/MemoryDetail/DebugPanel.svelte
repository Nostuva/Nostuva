<script lang="ts">
  import { onMount } from "svelte";
  import { getDb } from "$lib/db";
  import { memoryStore } from "$lib/memoryStore";
  import { tagKey } from "$lib/utils/tagName";
  import type { MemoryDetailProps } from "$types";
  import type { AnimationBackground } from "$animations";

  interface Props extends MemoryDetailProps {
    activeBackground?: AnimationBackground;
    onBackgroundChange?: (background: AnimationBackground) => void;
  }

  let {
    memory,
    tags,
    tagMetas,
    autoTags,
    todoMeta,
    activeBackground = "fog",
    onBackgroundChange,
  }: Props = $props();

  const mem = $derived(memory);
  const autoTagByKey = $derived(
    new Map(autoTags.map(tag => [tagKey(tag.tag_name), tag])),
  );
  const backgroundOptions: { value: AnimationBackground; label: string }[] = [
    { value: "fog", label: "Fog" },
    { value: "kinetic-sumi", label: "Kinetic Sumi" },
  ];

  // ── Extra data fetched client-side (dev only) ──────────────────────────────

  interface MemorySignal {
    id: string;
    signal_type: string;
    producer: string;
    confidence: number | null;
    data_json: string;
    version: string | null;
    created_at: number;
  }

  interface MemoryColor {
    signal_id: string;
    lab_l: number;
    lab_a: number;
    lab_b: number;
    weight: number;
    hex_color: string | null;
  }

  interface EnrichmentJob {
    id: string;
    job_type: string;
    status: string;
    priority: number | null;
    error: string | null;
    created_at: number;
    started_at: number | null;
    completed_at: number | null;
  }

  interface AttachmentThumb {
    attachment_id: string;
    mime_type: string;
    byte_size: number;
    width: number | null;
    height: number | null;
    storage_relpath: string;
  }

  interface MemoryAttachmentRow {
    attachment_id: string;
    position: number | null;
    created_at: number;
  }

  let signals = $state<MemorySignal[]>([]);
  let colors = $state<MemoryColor[]>([]);
  let jobs = $state<EnrichmentJob[]>([]);
  let thumbsByAttachment = $state<Record<string, AttachmentThumb[]>>({});
  let attachmentRows = $state<MemoryAttachmentRow[]>([]);
  let loading = $state(true);

  const store = memoryStore();

  onMount(async () => {
    if (!store.allows("debugPanel")) return;
    const db = await getDb();
    const id = memory.id;

    const [sigs, cols, enrichJobs, attRows] = await Promise.all([
      db.select<MemorySignal[]>(
        `SELECT id, signal_type, producer, confidence, data_json, version, created_at
         FROM memory_signals WHERE memory_id = $1 ORDER BY created_at DESC`,
        [id],
      ),
      db.select<MemoryColor[]>(
        `SELECT signal_id, lab_l, lab_a, lab_b, weight, hex_color
         FROM memory_colors WHERE memory_id = $1 ORDER BY weight DESC`,
        [id],
      ),
      db.select<EnrichmentJob[]>(
        `SELECT id, job_type, status, priority, error, created_at, started_at, completed_at
         FROM enrichment_jobs WHERE memory_id = $1 ORDER BY created_at DESC`,
        [id],
      ),
      db.select<MemoryAttachmentRow[]>(
        `SELECT attachment_id, position, created_at FROM memory_attachments WHERE memory_id = $1 ORDER BY position`,
        [id],
      ),
    ]);

    signals = sigs;
    colors = cols;
    jobs = enrichJobs;
    attachmentRows = attRows;

    const attachmentIds = memory.attachments?.map(a => a.id) ?? [];
    const thumbMap: Record<string, AttachmentThumb[]> = {};
    await Promise.all(
      attachmentIds.map(async aid => {
        thumbMap[aid] = await db.select<AttachmentThumb[]>(
          `SELECT * FROM attachment_thumbs WHERE attachment_id = $1`,
          [aid],
        );
      }),
    );
    thumbsByAttachment = thumbMap;
    loading = false;
  });

  // ── Helpers ────────────────────────────────────────────────────────────────

  let collapsed = $state<Record<string, boolean>>({});
  let copied = $state(false);

  function toggle(section: string) {
    collapsed[section] = !collapsed[section];
  }

  function fmt(ts: number | null | undefined): string {
    if (ts == null) return "null";
    return new Date(ts)
      .toISOString()
      .replace("T", " ")
      .replace(".000Z", " UTC");
  }

  function bytes(n: number): string {
    if (n < 1024) return `${n} B`;
    if (n < 1048576) return `${(n / 1024).toFixed(1)} KB`;
    return `${(n / 1048576).toFixed(2)} MB`;
  }

  function fmtDuration(startMs: number | null, endMs: number | null): string {
    if (!startMs || !endMs) return "—";
    const ms = endMs - startMs;
    if (ms < 1000) return `${ms}ms`;
    return `${(ms / 1000).toFixed(2)}s`;
  }

  function prettyJson(raw: string): string {
    try {
      const parsed = JSON.parse(raw);
      // Truncate large numeric arrays (e.g. embeddings)
      const cleaned = truncateLargeArrays(parsed);
      return JSON.stringify(cleaned, null, 2);
    } catch {
      return raw;
    }
  }

  function truncateLargeArrays(obj: unknown, depth = 0): unknown {
    if (depth > 6) return obj;
    if (Array.isArray(obj)) {
      if (obj.length > 12 && obj.every(v => typeof v === "number")) {
        return `[…${obj.length} numbers, first: ${obj[0]?.toFixed(4)}]`;
      }
      return obj.map(v => truncateLargeArrays(v, depth + 1));
    }
    if (obj && typeof obj === "object") {
      return Object.fromEntries(
        Object.entries(obj as Record<string, unknown>).map(([k, v]) => [
          k,
          truncateLargeArrays(v, depth + 1),
        ]),
      );
    }
    return obj;
  }

  const jobStatusColor: Record<string, string> = {
    pending: "text-(--nk-amber)/80 bg-(--nk-amber)/10 border-(--nk-amber)/20",
    running: "text-sky-300/80 bg-sky-500/10 border-sky-500/20",
    completed: "text-emerald-300/80 bg-emerald-500/10 border-emerald-500/20",
    failed: "text-red-400/90 bg-red-500/10 border-red-500/20",
  };

  function copyAll() {
    if (!store.allows("debugPanel")) return;
    const dump = JSON.stringify(
      {
        memory: mem,
        tags,
        tagMetas,
        autoTags,
        todoMeta,
        signals,
        colors,
        jobs,
      },
      null,
      2,
    );
    navigator.clipboard.writeText(dump);
    copied = true;
    setTimeout(() => (copied = false), 1800);
  }

  function selectBackground(background: AnimationBackground) {
    onBackgroundChange?.(background);
  }
</script>

<div class="flex h-full flex-col overflow-hidden font-mono text-xs">
  <!-- Header -->
  <div
    class="flex items-center justify-between border-b border-emerald-500/20 px-4 py-3"
  >
    <div class="flex items-center gap-2">
      <span
        class="rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] font-bold tracking-widest text-emerald-400"
        >DEV</span
      >
      <span class="text-[#A1A1AA]">memory inspector</span>
    </div>
    <button
      onclick={copyAll}
      class="rounded px-2 py-1 text-[10px] text-[#71717A] transition-colors hover:bg-white/5 hover:text-emerald-400"
      >{copied ? "copied ✓" : "copy all"}</button
    >
  </div>

  <section class="border-b border-white/5 px-3 py-3">
    <div class="mb-2 flex items-center justify-between gap-3">
      <span class="text-emerald-400/80">detail background</span>
      <span class="text-[10px] text-[#52525B]">memory view</span>
    </div>
    <div class="grid grid-cols-2 gap-2">
      {#each backgroundOptions as option (option.value)}
        <button
          type="button"
          onclick={() => selectBackground(option.value)}
          class="
            rounded border px-2 py-1.5 text-left transition-colors
            {activeBackground === option.value
            ? 'border-emerald-400/35 bg-emerald-500/12 text-emerald-300'
            : 'border-white/6 bg-white/3 text-[#71717A] hover:border-white/12 hover:bg-white/5 hover:text-[#A1A1AA]'}
          "
          aria-pressed={activeBackground === option.value}
        >
          {option.label}
        </button>
      {/each}
    </div>
  </section>

  <div class="flex-1 overflow-y-auto">
    <!-- ── MEMORY CORE ── -->
    <div class="border-b border-white/5">
      <button
        onclick={() => toggle("memory")}
        class="flex w-full items-center gap-2 px-3 py-2 text-left hover:bg-white/3"
      >
        <span
          class="text-[10px] text-[#52525B] {collapsed.memory
            ? ''
            : 'rotate-90'} transition-transform">▶</span
        >
        <span class="text-emerald-400/80">memory</span>
      </button>
      {#if !collapsed.memory}
        <div class="pb-2">
          <div class="flex gap-2 px-3 py-1">
            <span class="w-24 shrink-0 text-[#52525B]">id</span><span
              class="break-all text-[#71717A] select-all">{mem.id}</span
            >
          </div>
          <div class="flex gap-2 px-3 py-1">
            <span class="w-24 shrink-0 text-[#52525B]">type</span><span
              class="text-(--nk-cyan-soft)/90">{mem.type}</span
            >
          </div>
          <div class="flex gap-2 px-3 py-1">
            <span class="w-24 shrink-0 text-[#52525B]">title</span
            >{#if mem.title}<span class="break-all text-(--nk-cyan-soft)/90"
                >{mem.title}</span
              >{:else}<span class="text-[#3F3F46] italic">null</span>{/if}
          </div>
          <div class="flex gap-2 px-3 py-1">
            <span class="w-24 shrink-0 text-[#52525B]">source_url</span
            >{#if mem.source_url}<span class="break-all text-cyan-400/80"
                >{mem.source_url}</span
              >{:else}<span class="text-[#3F3F46] italic">null</span>{/if}
          </div>
          <div class="flex gap-2 px-3 py-1">
            <span class="w-24 shrink-0 text-[#52525B]">source_kind</span
            >{#if mem.source_kind}<span class="text-(--nk-cyan-soft)/90"
                >{mem.source_kind}</span
              >{:else}<span class="text-[#3F3F46] italic">null</span>{/if}
          </div>
          <div class="flex gap-2 px-3 py-1">
            <span class="w-24 shrink-0 text-[#52525B]">created_at</span><span
              class="text-(--nk-amber)/70">{fmt(mem.created_at)}</span
            >
          </div>
          <div class="flex gap-2 px-3 py-1">
            <span class="w-24 shrink-0 text-[#52525B]">updated_at</span><span
              class="text-(--nk-amber)/70">{fmt(mem.updated_at)}</span
            >
          </div>
          {#if mem.deleted_at}<div class="flex gap-2 px-3 py-1">
              <span class="w-24 shrink-0 text-[#52525B]">deleted_at</span><span
                class="text-red-400">{fmt(mem.deleted_at)}</span
              >
            </div>{/if}
          {#if mem.body}
            <div class="border-t border-white/5 px-3 py-2">
              <div class="mb-1 text-[10px] text-[#52525B]">body</div>
              <div
                class="max-h-28 overflow-y-auto leading-relaxed break-all whitespace-pre-wrap text-[#A1A1AA]"
              >
                {mem.body}
              </div>
            </div>
          {/if}
          {#if mem.payload_json}
            <div class="border-t border-white/5 px-3 py-2">
              <div class="mb-1 text-[10px] text-[#52525B]">payload_json</div>
              <div
                class="max-h-40 overflow-y-auto leading-relaxed break-all whitespace-pre-wrap text-[#A1A1AA]"
              >
                {prettyJson(mem.payload_json)}
              </div>
            </div>
          {/if}
        </div>
      {/if}
    </div>

    <!-- ── ATTACHMENTS ── -->
    {#if mem.attachments?.length}
      <div class="border-b border-white/5">
        <button
          onclick={() => toggle("attachments")}
          class="flex w-full items-center gap-2 px-3 py-2 text-left hover:bg-white/3"
        >
          <span
            class="text-[10px] text-[#52525B] {collapsed.attachments
              ? ''
              : 'rotate-90'} transition-transform">▶</span
          >
          <span class="text-emerald-400/80">attachments</span>
          <span class="text-[#52525B]">[{mem.attachments.length}]</span>
        </button>
        {#if !collapsed.attachments}
          <div class="pb-2">
            {#each mem.attachments as att, i}
              {@const row = attachmentRows.find(
                r => r.attachment_id === att.id,
              )}
              {@const thumbs = thumbsByAttachment[att.id] ?? []}
              <div class="{i > 0 ? 'border-t border-white/5' : ''} px-3 py-2">
                <div class="mb-1 flex items-center gap-2">
                  <span class="text-[10px] text-[#52525B]">#{i}</span>
                  {#if row?.position != null}<span
                      class="text-[10px] text-[#52525B]"
                      >pos={row.position}</span
                    >{/if}
                </div>
                <div class="flex gap-2 py-0.5">
                  <span class="w-24 shrink-0 text-[#52525B]">id</span><span
                    class="break-all text-[#71717A] select-all">{att.id}</span
                  >
                </div>
                <div class="flex gap-2 py-0.5">
                  <span class="w-24 shrink-0 text-[#52525B]">mime</span><span
                    class="text-(--nk-cyan-soft)/90">{att.mime_type}</span
                  >
                </div>
                <div class="flex gap-2 py-0.5">
                  <span class="w-24 shrink-0 text-[#52525B]">size</span><span
                    class="text-sky-300/80 tabular-nums"
                    >{bytes(att.byte_size)}</span
                  >
                </div>
                {#if att.width && att.height}<div class="flex gap-2 py-0.5">
                    <span class="w-24 shrink-0 text-[#52525B]">dims</span><span
                      class="text-sky-300/80 tabular-nums"
                      >{att.width} × {att.height}</span
                    >
                  </div>{/if}
                {#if att.original_name}<div class="flex gap-2 py-0.5">
                    <span class="w-24 shrink-0 text-[#52525B]">name</span><span
                      class="break-all text-(--nk-cyan-soft)/90"
                      >{att.original_name}</span
                    >
                  </div>{/if}
                <div class="flex gap-2 py-0.5">
                  <span class="w-24 shrink-0 text-[#52525B]">hash</span><span
                    class="break-all text-[#71717A] select-all"
                    >{att.content_hash}</span
                  >
                </div>
                <div class="flex gap-2 py-0.5">
                  <span class="w-24 shrink-0 text-[#52525B]">path</span><span
                    class="break-all text-cyan-400/80"
                    >{att.storage_relpath}</span
                  >
                </div>
                <div class="flex gap-2 py-0.5">
                  <span class="w-24 shrink-0 text-[#52525B]">stored</span><span
                    class="text-(--nk-amber)/70">{fmt(att.created_at)}</span
                  >
                </div>
                {#if thumbs.length}
                  <div class="mt-1.5 border-t border-white/5 pt-1.5">
                    <div class="mb-1 text-[10px] text-[#52525B]">
                      thumbs [{thumbs.length}]
                    </div>
                    {#each thumbs as th}
                      <div class="flex gap-2 py-0.5 pl-2">
                        <span class="text-[#52525B]">{th.mime_type}</span>
                        <span class="text-sky-300/70 tabular-nums"
                          >{bytes(th.byte_size)}</span
                        >
                        {#if th.width && th.height}<span class="text-[#52525B]"
                            >{th.width}×{th.height}</span
                          >{/if}
                        <span class="ml-1 truncate text-cyan-400/60"
                          >{th.storage_relpath}</span
                        >
                      </div>
                    {/each}
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}

    <!-- ── COLORS ── -->
    {#if colors.length || loading}
      <div class="border-b border-white/5">
        <button
          onclick={() => toggle("colors")}
          class="flex w-full items-center gap-2 px-3 py-2 text-left hover:bg-white/3"
        >
          <span
            class="text-[10px] text-[#52525B] {collapsed.colors
              ? ''
              : 'rotate-90'} transition-transform">▶</span
          >
          <span class="text-emerald-400/80">memory_colors</span>
          {#if !loading}<span class="text-[#52525B]">[{colors.length}]</span
            >{/if}
        </button>
        {#if !collapsed.colors}
          <div class="pb-3">
            {#if loading}
              <div class="px-3 py-2 text-[#52525B]">loading…</div>
            {:else if colors.length === 0}
              <div class="px-3 py-2 text-[#3F3F46] italic">none</div>
            {:else}
              <!-- Color palette row -->
              <div class="flex flex-wrap gap-2 px-3 pt-2 pb-1">
                {#each colors as c}
                  <div class="group relative">
                    <div
                      class="size-7 rounded-sm shadow-sm ring-1 ring-white/10"
                      style="background:{c.hex_color ?? 'transparent'};"
                      title="L:{c.lab_l} a:{c.lab_a} b:{c.lab_b} w:{c.weight.toFixed(
                        3,
                      )}"
                    ></div>
                    <div
                      class="pointer-events-none absolute bottom-full left-1/2 z-50 mb-1 hidden -translate-x-1/2 rounded bg-black/90 px-1.5 py-1 text-[9px] whitespace-nowrap text-[#A1A1AA] group-hover:block"
                    >
                      {c.hex_color ?? "no hex"} · w {c.weight.toFixed(3)}
                    </div>
                  </div>
                {/each}
              </div>
              <!-- Detail table -->
              {#each colors as c, i}
                <div
                  class="flex items-center gap-3 {i > 0
                    ? 'border-t border-white/5'
                    : ''} px-3 py-1.5"
                >
                  <div
                    class="size-3 shrink-0 rounded-sm"
                    style="background:{c.hex_color ?? '#555'};"
                  ></div>
                  <span class="font-medium text-white/70"
                    >{c.hex_color ?? "—"}</span
                  >
                  <span class="text-[#52525B] tabular-nums"
                    >L:{c.lab_l} a:{c.lab_a} b:{c.lab_b}</span
                  >
                  <!-- Weight bar -->
                  <div class="ml-auto flex items-center gap-1.5">
                    <div
                      class="h-1 w-14 overflow-hidden rounded-full bg-white/10"
                    >
                      <div
                        class="h-full rounded-full bg-emerald-400/50"
                        style="width:{Math.min(100, c.weight * 100)}%"
                      ></div>
                    </div>
                    <span class="w-10 text-right text-[#52525B] tabular-nums"
                      >{(c.weight * 100).toFixed(1)}%</span
                    >
                  </div>
                </div>
              {/each}
            {/if}
          </div>
        {/if}
      </div>
    {/if}

    <!-- ── SIGNALS ── -->
    <div class="border-b border-white/5">
      <button
        onclick={() => toggle("signals")}
        class="flex w-full items-center gap-2 px-3 py-2 text-left hover:bg-white/3"
      >
        <span
          class="text-[10px] text-[#52525B] {collapsed.signals
            ? ''
            : 'rotate-90'} transition-transform">▶</span
        >
        <span class="text-emerald-400/80">memory_signals</span>
        {#if !loading}<span class="text-[#52525B]">[{signals.length}]</span
          >{/if}
      </button>
      {#if !collapsed.signals}
        <div class="pb-2">
          {#if loading}
            <div class="px-3 py-2 text-[#52525B]">loading…</div>
          {:else if signals.length === 0}
            <div class="px-3 py-2 text-[#3F3F46] italic">none</div>
          {:else}
            {#each signals as sig, i}
              <div class="{i > 0 ? 'border-t border-white/5' : ''} px-3 py-2">
                <div class="mb-1 flex flex-wrap items-center gap-2">
                  <span
                    class="rounded bg-(--nk-cyan)/15 px-1.5 py-0.5 text-[10px] text-(--nk-cyan-soft)"
                    >{sig.signal_type}</span
                  >
                  <span class="text-[#52525B]">{sig.producer}</span>
                  {#if sig.confidence != null}
                    <span class="ml-auto text-emerald-400/70 tabular-nums"
                      >{(sig.confidence * 100).toFixed(1)}%</span
                    >
                  {/if}
                </div>
                <div class="flex gap-2 py-0.5">
                  <span class="w-16 shrink-0 text-[#52525B]">id</span><span
                    class="break-all text-[#71717A] select-all">{sig.id}</span
                  >
                </div>
                {#if sig.version}<div class="flex gap-2 py-0.5">
                    <span class="w-16 shrink-0 text-[#52525B]">version</span
                    ><span class="text-sky-300/70">{sig.version}</span>
                  </div>{/if}
                <div class="flex gap-2 py-0.5">
                  <span class="w-16 shrink-0 text-[#52525B]">created</span><span
                    class="text-(--nk-amber)/70">{fmt(sig.created_at)}</span
                  >
                </div>
                <div class="mt-1.5 border-t border-white/5 pt-1.5">
                  <div class="mb-0.5 text-[10px] text-[#52525B]">data_json</div>
                  <div
                    class="max-h-36 overflow-y-auto leading-relaxed break-all whitespace-pre-wrap text-[#A1A1AA]"
                  >
                    {prettyJson(sig.data_json)}
                  </div>
                </div>
              </div>
            {/each}
          {/if}
        </div>
      {/if}
    </div>

    <!-- ── ENRICHMENT JOBS ── -->
    <div class="border-b border-white/5">
      <button
        onclick={() => toggle("jobs")}
        class="flex w-full items-center gap-2 px-3 py-2 text-left hover:bg-white/3"
      >
        <span
          class="text-[10px] text-[#52525B] {collapsed.jobs
            ? ''
            : 'rotate-90'} transition-transform">▶</span
        >
        <span class="text-emerald-400/80">enrichment_jobs</span>
        {#if !loading}<span class="text-[#52525B]">[{jobs.length}]</span>{/if}
      </button>
      {#if !collapsed.jobs}
        <div class="pb-2">
          {#if loading}
            <div class="px-3 py-2 text-[#52525B]">loading…</div>
          {:else if jobs.length === 0}
            <div class="px-3 py-2 text-[#3F3F46] italic">none</div>
          {:else}
            {#each jobs as job, i}
              <div class="{i > 0 ? 'border-t border-white/5' : ''} px-3 py-2">
                <div class="mb-1 flex flex-wrap items-center gap-2">
                  <span class="text-sky-300/80">{job.job_type}</span>
                  <span
                    class="rounded border px-1.5 py-0.5 text-[10px] {jobStatusColor[
                      job.status
                    ] ?? 'text-[#A1A1AA]'}">{job.status}</span
                  >
                  {#if job.priority != null}<span class="text-[#52525B]"
                      >p{job.priority}</span
                    >{/if}
                  {#if job.started_at && job.completed_at}
                    <span class="ml-auto text-[#52525B] tabular-nums"
                      >{fmtDuration(job.started_at, job.completed_at)}</span
                    >
                  {/if}
                </div>
                <div class="flex gap-2 py-0.5">
                  <span class="w-20 shrink-0 text-[#52525B]">id</span><span
                    class="break-all text-[#71717A] select-all">{job.id}</span
                  >
                </div>
                <div class="flex gap-2 py-0.5">
                  <span class="w-20 shrink-0 text-[#52525B]">created</span><span
                    class="text-(--nk-amber)/70">{fmt(job.created_at)}</span
                  >
                </div>
                {#if job.started_at}<div class="flex gap-2 py-0.5">
                    <span class="w-20 shrink-0 text-[#52525B]">started</span
                    ><span class="text-(--nk-amber)/70"
                      >{fmt(job.started_at)}</span
                    >
                  </div>{/if}
                {#if job.completed_at}<div class="flex gap-2 py-0.5">
                    <span class="w-20 shrink-0 text-[#52525B]">completed</span
                    ><span class="text-(--nk-amber)/70"
                      >{fmt(job.completed_at)}</span
                    >
                  </div>{/if}
                {#if job.error}
                  <div
                    class="mt-1 rounded border border-red-500/20 bg-red-500/10 px-2 py-1.5"
                  >
                    <div class="mb-0.5 text-[10px] text-[#52525B]">error</div>
                    <div class="break-all text-red-400/90">{job.error}</div>
                  </div>
                {/if}
              </div>
            {/each}
          {/if}
        </div>
      {/if}
    </div>

    <!-- ── TAGS ── -->
    <div class="border-b border-white/5">
      <button
        onclick={() => toggle("tags")}
        class="flex w-full items-center gap-2 px-3 py-2 text-left hover:bg-white/3"
      >
        <span
          class="text-[10px] text-[#52525B] {collapsed.tags
            ? ''
            : 'rotate-90'} transition-transform">▶</span
        >
        <span class="text-emerald-400/80">tags</span>
        <span class="text-[#52525B]">[{tags.length}]</span>
      </button>
      {#if !collapsed.tags}
        <div class="pb-2">
          {#each tags as tag, i}
            {@const auto = autoTagByKey.get(tagKey(tag))}
            <div
              class="flex items-center gap-2 {i > 0
                ? 'border-t border-white/5'
                : ''} px-3 py-1.5"
            >
              <span class={auto ? "text-sky-300" : "text-(--nk-cyan-soft)"}
                >{tag}</span
              >
              {#if auto}
                <span class="text-[#52525B]"
                  >auto{auto.source ? ` · ${auto.source}` : ""}</span
                >
              {/if}
              <span class="ml-auto flex items-center gap-2">
                {#if tagMetas[tag]}
                  {@const m = tagMetas[tag]!}
                  {#if m.color}<span class="text-[10px]" style="color:{m.color}"
                      >● {m.color}</span
                    >{/if}
                  {#if m.system_behavior}<span
                      class="rounded bg-(--nk-amber)/15 px-1 py-0.5 text-[10px] text-(--nk-amber)"
                      >{m.system_behavior}</span
                    >{/if}
                {/if}
                {#if auto && auto.confidence != null}
                  <span class="text-emerald-400/70 tabular-nums"
                    >{(auto.confidence * 100).toFixed(1)}%</span
                  >
                {/if}
              </span>
            </div>
          {:else}
            <div class="px-3 py-2 text-[#3F3F46] italic">none</div>
          {/each}
        </div>
      {/if}
    </div>

    <!-- ── TODO META ── -->
    {#if todoMeta}
      <div class="border-b border-white/5">
        <button
          onclick={() => toggle("todo")}
          class="flex w-full items-center gap-2 px-3 py-2 text-left hover:bg-white/3"
        >
          <span
            class="text-[10px] text-[#52525B] {collapsed.todo
              ? ''
              : 'rotate-90'} transition-transform">▶</span
          >
          <span class="text-emerald-400/80">todo_meta</span>
        </button>
        {#if !collapsed.todo}
          <div class="pb-2">
            <div class="flex gap-2 px-3 py-1">
              <span class="w-24 shrink-0 text-[#52525B]">last_reset_at</span
              ><span class="text-(--nk-amber)/70"
                >{fmt(todoMeta.last_reset_at)}</span
              >
            </div>
            <div class="flex gap-2 px-3 py-1">
              <span class="w-24 shrink-0 text-[#52525B]">updated_at</span><span
                class="text-(--nk-amber)/70">{fmt(todoMeta.updated_at)}</span
              >
            </div>
          </div>
        {/if}
      </div>
    {/if}
  </div>
</div>
