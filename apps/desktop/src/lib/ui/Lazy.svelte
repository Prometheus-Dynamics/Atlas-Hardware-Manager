<script module lang="ts">
  // Caches dynamically imported Svelte 5 components by loader identity across mounts so
  // heavy workspaces stay out of the initial first-paint bundle and re-mount synchronously.
  import type { Component } from "svelte";

  export type Loader = () => Promise<{ default: Component<any> }>;
  const cache = new Map<Loader, Component<any>>();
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
    void fn().then((mod) => {
      cache.set(fn, mod.default);
      if (alive) Comp = mod.default;
    });
    return () => {
      alive = false;
    };
  });
</script>

{#if Comp}
  <Comp {...rest} />
{/if}
