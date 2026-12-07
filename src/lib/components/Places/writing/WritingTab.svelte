<script lang="ts">
  import { Switch } from "$components";
  import { spelling } from "$lib/settings/spelling.svelte";
  import { toggleById, choiceById } from "$lib/settings/registry";
  import Place from "$lib/components/Places/Place.svelte";
  import Field from "$lib/components/Places/ui/Field.svelte";
  import Group from "$lib/components/Places/ui/Group.svelte";
  import Row from "$lib/components/Places/ui/Row.svelte";
  import Seg from "$lib/components/Places/ui/Seg.svelte";
  import {
    clampCustomSize,
    CUSTOM_SIZE_PX,
  } from "$lib/components/Note/extensions/textStyle/sizes";
  import {
    CUSTOM_SIZE_PAUSE_MS,
    sizeToApplyWhilePaused,
    typedCustomSize,
  } from "$lib/components/Places/customSizeEntry";
  import { SETTING_IDS } from "$lib/settings/catalog";
  import { writingDefaults } from "$runes";

  let customSizePause: ReturnType<typeof setTimeout> | undefined;

  $effect(() => () => clearTimeout(customSizePause));

  function applyCustomSizeAfterPause(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    clearTimeout(customSizePause);
    customSizePause = setTimeout(() => {
      const size = sizeToApplyWhilePaused(input.value);
      if (size !== null) void writingDefaults.update({ fontSize: size });
    }, CUSTOM_SIZE_PAUSE_MS);
  }

  function commitCustomSize(event: Event) {
    clearTimeout(customSizePause);
    const input = event.currentTarget as HTMLInputElement;
    const typed = typedCustomSize(input.value);
    if (typed === null) {
      input.value = String(writingDefaults.current.fontSize ?? "");
      return;
    }
    const size = clampCustomSize(typed);
    input.value = String(size);
    void writingDefaults.update({ fontSize: size });
  }
</script>

<Place id="writing">
  <Group title="Typography">
    <Row
      id={SETTING_IDS.writingFont}
      title="Font"
      saved={SETTING_IDS.writingFont}
      stack
    >
      {#snippet control()}
        <Seg id={SETTING_IDS.writingFont} label="Font" />
      {/snippet}
    </Row>
    <Row
      id={SETTING_IDS.writingSize}
      title="Size"
      saved={SETTING_IDS.writingSize}
      stack
    >
      {#snippet control()}
        <Seg id={SETTING_IDS.writingSize} label="Size" />
      {/snippet}
      <Field
        type="number"
        inputmode="numeric"
        label="Custom size in pixels"
        placeholder="Custom size, px"
        min={CUSTOM_SIZE_PX.min}
        max={CUSTOM_SIZE_PX.max}
        step="0.5"
        value={String(writingDefaults.current.fontSize ?? "")}
        oninput={applyCustomSizeAfterPause}
        onchange={commitCustomSize}
      />
    </Row>
    <Row
      id={SETTING_IDS.writingLineSpacing}
      title="Line spacing"
      saved={SETTING_IDS.writingLineSpacing}
      stack
    >
      {#snippet control()}
        <Seg id={SETTING_IDS.writingLineSpacing} label="Line spacing" />
      {/snippet}
    </Row>
    <Row
      id={SETTING_IDS.writingParagraphSpacing}
      title="Paragraph spacing"
      saved={SETTING_IDS.writingParagraphSpacing}
      stack
    >
      {#snippet control()}
        <Seg
          id={SETTING_IDS.writingParagraphSpacing}
          label="Paragraph spacing"
        />
      {/snippet}
    </Row>
    <Row
      id={SETTING_IDS.writingLineWidth}
      title="Line width"
      saved={SETTING_IDS.writingLineWidth}
      stack
    >
      {#snippet control()}
        <Seg id={SETTING_IDS.writingLineWidth} label="Line width" />
      {/snippet}
    </Row>
  </Group>
  <Group title="Spelling">
    <Row
      id={SETTING_IDS.spellCheck}
      title="Spell check"
      saved={SETTING_IDS.spellCheck}
    >
      {#snippet control({ labelledby, describedby })}
        <Switch
          checked={spelling.enabled}
          {labelledby}
          {describedby}
          onchange={() =>
            toggleById(SETTING_IDS.spellCheck).set(!spelling.enabled)}
        />
      {/snippet}
    </Row>
    <Row
      id={SETTING_IDS.spellingLanguage}
      title="Spelling language"
      saved={SETTING_IDS.spellingLanguage}
      note={spelling.canChooseLanguage
        ? spelling.languages.length
          ? "Uses dictionaries installed on this device."
          : "No dictionaries are installed. Install a Hunspell dictionary for your language."
        : "Follows your device’s spell checker. Change its language in device or keyboard settings."}
      stack
    >
      {#if spelling.canChooseLanguage}
        <select
          aria-label="Spelling language"
          value={spelling.language}
          onchange={event =>
            choiceById(SETTING_IDS.spellingLanguage).set(
              event.currentTarget.value,
            )}
          class="min-h-11 w-full rounded-lg bg-white/6 px-3 text-sm text-white/90"
        >
          {#each spelling.languageOptions as option (option.id)}
            <option value={option.id}>{option.label}</option>
          {/each}
        </select>
      {/if}
    </Row>
  </Group>
</Place>
