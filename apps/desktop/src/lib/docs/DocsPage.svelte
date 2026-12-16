<script lang="ts">
  // Full-bleed native Prometheus Dynamics documentation (`Tools -> Docs`).
  // Mounts the exact same `apps/docs/` module directly into the DOM (zero `<iframe>`,
  // zero WebKitGTK `tauri://` CORS/CSP friction) and syncs Atlas's active dark/light theme.
  import { onMount } from "svelte";
  import { mountPrometheusDocs, type DocsController } from "./site/main";
  import { route } from "../stores/route.svelte";
  import { prefs } from "../stores/prefs.svelte";

  let hostEl = $state<HTMLDivElement | null>(null);
  let controller: DocsController | null = null;

  function resolveEffectiveTheme(): "dark" | "light" {
    const attr = document.documentElement.dataset.theme;
    if (attr === "light" || attr === "dark") return attr;
    return window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  }

  onMount(() => {
    if (!hostEl) return;
    controller = mountPrometheusDocs(hostEl, {
      embed: true,
      theme: resolveEffectiveTheme(),
      initialPage: route.arg || undefined,
      flameSrc: "./prometheus-flame.png",
      mediaBase: "./docs/media",
      // The app ships each walkthrough's still, not its GIF; the GIF plays from here (Settings, Online Docs).
      onlineBase: prefs.docsOnline,
      gifsShipped: false,
    });

    const mo = new MutationObserver(() => {
      controller?.setTheme(resolveEffectiveTheme());
    });
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });

    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onMq = () => controller?.setTheme(resolveEffectiveTheme());
    mq.addEventListener("change", onMq);

    return () => {
      mo.disconnect();
      mq.removeEventListener("change", onMq);
      controller?.destroy();
      controller = null;
    };
  });

  $effect(() => {
    if (route.page === "docs" && route.arg && controller) {
      controller.navigateTo(route.arg);
    }
  });
</script>

<div class="main docs-fullbleed" data-panel="docs" bind:this={hostEl}></div>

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
</style>
