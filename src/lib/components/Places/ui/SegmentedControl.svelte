<script lang="ts">
  import type { SettingOption } from "$lib/settings/catalog";

  let {
    label,
    options,
    value,
    onchange,
    disabled = false,
    settingId,
  }: {
    label: string;
    options: readonly SettingOption[];
    value: string;
    onchange: (value: string) => void;
    disabled?: boolean;
    settingId?: string;
  } = $props();
</script>

<div
  role="group"
  aria-label={label}
  data-setting-choice={settingId}
  class="flex w-full flex-wrap gap-0.5 rounded-(--nk-radius-inner) bg-white/6 p-0.5"
>
  {#each options as option (option.id)}
    <button
      type="button"
      aria-pressed={value === option.id}
      {disabled}
      onclick={() => onchange(option.id)}
      class={[
        "min-h-9 min-w-fit flex-1 cursor-pointer rounded-[5px] px-1 text-[0.8125rem] transition-colors duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan) disabled:cursor-default disabled:opacity-50 pointer-coarse:min-h-11",
        value === option.id
          ? "bg-white/14 text-white"
          : "text-white/60 hover:text-white/85",
      ]}>{option.label}</button
    >
  {/each}
</div>
