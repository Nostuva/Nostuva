<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";

  let {
    icon,
    label,
    danger = false,
    onclick,
  }: {
    icon: string;
    label: string;
    danger?: boolean;
    onclick: () => void;
  } = $props();
</script>

<button
  type="button"
  role="menuitem"
  class={["quick-menu-item", danger && "quick-menu-item-danger"]}
  {onclick}
>
  <Icon {icon} class="size-4" />
  <span>{label}</span>
</button>

<style>
  .quick-menu-item {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    width: 100%;
    min-height: 2.25rem;
    padding: 0 0.75rem;
    border-radius: 0.625rem;
    font-size: 0.875rem;
    color: rgba(255, 255, 255, 0.78);
    text-align: left;
  }

  @media (pointer: coarse) {
    .quick-menu-item {
      min-height: 2.75rem;
    }
  }

  .quick-menu-item:hover,
  .quick-menu-item:focus-visible {
    background: rgba(255, 255, 255, 0.07);
    color: #fff;
    outline: none;
  }

  .quick-menu-item-danger {
    color: rgba(252, 165, 165, 0.85);
  }

  .quick-menu-item-danger:hover,
  .quick-menu-item-danger:focus-visible {
    background: rgba(239, 68, 68, 0.12);
    color: rgb(254, 202, 202);
  }
</style>
