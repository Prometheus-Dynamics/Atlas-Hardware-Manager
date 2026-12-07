<script lang="ts">
  // Embedded offline Prometheus Dynamics documentation viewer (`Tools -> Docs`).
  // Renders the exact same static site built in `apps/docs/` (bundled into `public/docs/`)
  // and synchronizes Atlas's active dark/light theme seamlessly via query param & postMessage.
  import { onMount } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import { route } from "../stores/route.svelte";

  let iframeEl = $state<HTMLIFrameElement | null>(null);
  let loaded = $state(false);
  let reloadSeq = $state(0);

  function resolveEffectiveTheme(): "dark" | "light" {
    const attr = document.documentElement.dataset.theme;
    if (attr === "light" || attr === "dark") return attr;
    return window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  }

  let initialTheme = resolveEffectiveTheme();

  const iframeSrc = $derived.by(() => {
    const hash = route.arg ? `#${encodeURIComponent(route.arg)}` : "";
    const bust = reloadSeq > 0 ? `&r=${reloadSeq}` : "";
    return `./docs/index.html?embed=1&theme=${initialTheme}${bust}${hash}`;
  });

  function pushThemeToIframe() {
    const win = iframeEl?.contentWindow;
    if (!win) return;
    win.postMessage({ type: "atlas-theme", theme: resolveEffectiveTheme() }, "*");
  }

  onMount(() => {
    const mo = new MutationObserver(() => pushThemeToIframe());
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });

    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onMq = () => pushThemeToIframe();
    mq.addEventListener("change", onMq);

    return () => {
      mo.disconnect();
      mq.removeEventListener("change", onMq);
    };
  });
</script>

<Page
  title="Docs"
  crumb="Prometheus Dynamics · Offline"
  grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);"
>
  {#snippet chips()}
    <span class="chip"><span class="dot ok"></span>Bundled Offline</span>
  {/snippet}
  {#snippet actions()}
    <button
      type="button"
      class="btn quiet"
      title="Reload documentation view"
      onclick={() => {
        loaded = false;
        initialTheme = resolveEffectiveTheme();
        reloadSeq += 1;
      }}
    >
      <Icon name="retry" />Reload
    </button>
  {/snippet}

  <section class="panel docs-panel" data-panel="docs">
    {#if !loaded}
      <div class="docs-loading faint">Loading Prometheus Dynamics Documentation…</div>
    {/if}
    <iframe
      bind:this={iframeEl}
      class="docs-frame"
      class:ready={loaded}
      src={iframeSrc}
      title="Prometheus Dynamics Documentation"
      onload={() => {
        loaded = true;
        pushThemeToIframe();
      }}
    ></iframe>
  </section>
</Page>

<style>
  .docs-panel {
    position: relative;
    overflow: hidden;
    padding: 0;
    min-height: 0;
  }
  .docs-loading {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 12px;
    pointer-events: none;
  }
  .docs-frame {
    width: 100%;
    height: 100%;
    border: 0;
    display: block;
    background: transparent;
    opacity: 0;
    transition: opacity 140ms ease;
  }
  .docs-frame.ready {
    opacity: 1;
  }
</style>
