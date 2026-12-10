<script module lang="ts">
  // Caches dynamically imported Svelte 5 components by loader identity across mounts so
  // heavy workspaces stay out of the initial first-paint bundle and re-mount synchronously.
  import type { Component } from "svelte";

  export type Loader = () => Promise<{ default: Component<any> }>;
  const cache = new Map<Loader, Component<any>>();

  // A page's stylesheet that did not arrive: the page goes on without it, and it is asked for until it is here.
  if (typeof window !== "undefined") {
    window.addEventListener("vite:preloadError", (event) => {
      const href = /^Unable to preload CSS for (\S+)$/.exec(event.payload.message)?.[1];
      if (href === undefined) return;
      event.preventDefault();
      stylesheet(href);
    });
  }

  function stylesheet(href: string, wait = 1000) {
    const link = document.createElement("link");
    link.rel = "stylesheet";
    link.href = href;
    link.onerror = () => {
      link.remove();
      setTimeout(stylesheet, wait, href, Math.min(wait * 2, 5000));
    };
    document.head.append(link);
  }
</script>

<script lang="ts">
  let { load, ...rest }: { load: Loader; [key: string]: unknown } = $props();

  let Comp = $state<Component<any> | null>(null);

  $effect(() => {
    const fn = load;
    const hit = cache.get(fn);
    if (hit) {
      Comp = hit;
      return;
    }
    Comp = null;
    let alive = true;
    let again: ReturnType<typeof setTimeout> | undefined;
    const ask = (wait: number) =>
      void fn().then(
        (mod) => {
          cache.set(fn, mod.default);
          if (alive) Comp = mod.default;
        },
        (error) => {
          console.error("a page did not load, and is asked for again:", error);
          if (alive) again = setTimeout(ask, wait, Math.min(wait * 2, 5000));
        },
      );
    ask(1000);
    return () => {
      alive = false;
      clearTimeout(again);
    };
  });
</script>

{#if Comp}
  <Comp {...rest} />
{/if}
