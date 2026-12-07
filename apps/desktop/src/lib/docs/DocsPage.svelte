<script lang="ts">
  // Full-bleed embedded Prometheus Dynamics documentation (`Tools -> Docs`).
  // Renders the exact same static site built in `apps/docs/` (synced into `public/docs/`)
  // with zero double headers or extra wrapper chrome, and syncs Atlas's active dark/light theme.
  import { onMount } from "svelte";
  import { route } from "../stores/route.svelte";

  let iframeEl = $state<HTMLIFrameElement | null>(null);
  let loaded = $state(false);

  function resolveEffectiveTheme(): "dark" | "light" {
    const attr = document.documentElement.dataset.theme;
    if (attr === "light" || attr === "dark") return attr;
    return window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  }

  const initialTheme = resolveEffectiveTheme();

  const iframeSrc = $derived.by(() => {
    const hash = route.arg ? `#${encodeURIComponent(route.arg)}` : "";
    return `./docs/index.html?embed=1&theme=${initialTheme}${hash}`;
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

<div class="main docs-fullbleed" data-panel="docs">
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
</div>

<style>
  .docs-fullbleed {
    position: relative;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    padding: 0;
    margin: 0;
    overflow: hidden;
    background: var(--bg);
  }
  .docs-frame {
    width: 100%;
    height: 100%;
    border: 0;
    display: block;
    background: var(--bg);
    opacity: 0;
    transition: opacity 110ms ease;
  }
  .docs-frame.ready {
    opacity: 1;
  }
</style>
