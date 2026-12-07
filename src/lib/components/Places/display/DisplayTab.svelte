<script lang="ts">
  import { Switch } from "$components";
  import Place from "$lib/components/Places/Place.svelte";
  import Group from "$lib/components/Places/ui/Group.svelte";
  import Row from "$lib/components/Places/ui/Row.svelte";
  import Seg from "$lib/components/Places/ui/Seg.svelte";
  import { SETTING_IDS } from "$lib/settings/catalog";
  import { toggleById } from "$lib/settings/registry";

  const imageLights = toggleById(SETTING_IDS.imageLights);
  const videoLights = toggleById(SETTING_IDS.videoLights);
  const noteScene = toggleById(SETTING_IDS.noteScene);
  const counterScene = toggleById(SETTING_IDS.countdownScene);
</script>

<Place id="display">
  <Group title="Library">
    <Row
      id={SETTING_IDS.layout}
      title="Layout"
      saved={SETTING_IDS.layout}
      stack
    >
      {#snippet control()}
        <Seg id={SETTING_IDS.layout} label="Layout" />
      {/snippet}
    </Row>
  </Group>

  <Group title="Pictures">
    <Row
      id={SETTING_IDS.imageLights}
      title="Image lights"
      note="The glow around every image."
      saved={SETTING_IDS.imageLights}
    >
      {#snippet control({ labelledby, describedby })}
        <Switch
          checked={imageLights.get()}
          {labelledby}
          {describedby}
          onchange={() => imageLights.set(!imageLights.get())}
        />
      {/snippet}
    </Row>
    <Row
      id={SETTING_IDS.videoLights}
      title="Video lights"
      note="The light that follows every video."
      saved={SETTING_IDS.videoLights}
    >
      {#snippet control({ labelledby, describedby })}
        <Switch
          checked={videoLights.get()}
          {labelledby}
          {describedby}
          onchange={() => videoLights.set(!videoLights.get())}
        />
      {/snippet}
    </Row>
  </Group>

  <Group title="Notes">
    <Row
      id={SETTING_IDS.noteScene}
      title="Scene behind notes"
      saved={SETTING_IDS.noteScene}
    >
      {#snippet control({ labelledby, describedby })}
        <Switch
          checked={noteScene.get()}
          {labelledby}
          {describedby}
          onchange={() => noteScene.set(!noteScene.get())}
        />
      {/snippet}
    </Row>
    <Row
      id={SETTING_IDS.noteScenePace}
      title="Pace"
      note={noteScene.get()
        ? "How fast it draws, and how long each place stays."
        : "Turn on the scene to set its pace."}
      saved={SETTING_IDS.noteScenePace}
      unavailable={!noteScene.get()}
      stack
    >
      {#snippet control()}
        <Seg
          id={SETTING_IDS.noteScenePace}
          label="Pace"
          disabled={!noteScene.get()}
        />
      {/snippet}
    </Row>
  </Group>

  <Group title="Counters">
    <Row
      id={SETTING_IDS.countdownScene}
      title="Living scene"
      note="The room on countdowns, the stone garden on days since. Off shows a still."
      saved={SETTING_IDS.countdownScene}
    >
      {#snippet control({ labelledby, describedby })}
        <Switch
          checked={counterScene.get()}
          {labelledby}
          {describedby}
          onchange={() => counterScene.set(!counterScene.get())}
        />
      {/snippet}
    </Row>
    <Row
      id={SETTING_IDS.countdownSceneMotion}
      title="Motion"
      note={counterScene.get()
        ? "Calm slows and thins it. Still draws one frame."
        : "Turn on the living scene to choose its motion."}
      saved={SETTING_IDS.countdownSceneMotion}
      unavailable={!counterScene.get()}
      stack
    >
      {#snippet control()}
        <Seg
          id={SETTING_IDS.countdownSceneMotion}
          label="Motion"
          disabled={!counterScene.get()}
        />
      {/snippet}
    </Row>
  </Group>
</Place>
