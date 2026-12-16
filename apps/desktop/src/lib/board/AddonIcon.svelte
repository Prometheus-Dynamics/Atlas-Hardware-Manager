<script lang="ts" module>
  // An add-on's icon (HeliOS docs/addons.md 4.1), wherever an add-on is named: the board's own drawing, as an image
  // from a blob URL (never inline markup), its dark variant in a dark theme when it has one. An add-on without an icon,
  // or whose icon was refused, shows the app's one default; one on its way leaves its box empty and fades in. The box
  // is the same size either way, so an icon arriving late or never moves nothing.
  import { call } from "../api/client";
  import { logUiError, settings } from "../stores/app.svelte";

  export type IconRef = { type: string; sha256: string } | null | undefined;
  export type Iconed = { name: string; icon?: IconRef; icon_dark?: IconRef };

  // One blob URL per icon hash, for the app's life: an icon's bytes are its hash's, whichever board or add-on gave
  // them, so a list read again, an update back to a known icon or a rollback fetch nothing.
  const urls = new Map<string, Promise<string>>();
  /** The ones that came. */
  const here = new Map<string, string>();

  function urlOf(boardId: string, addon: string, variant: "light" | "dark", ref: { type: string; sha256: string }): Promise<string> {
    let url = urls.get(ref.sha256);
    if (!url) {
      url = call<{ type: string; sha256: string; data_base64: string }>("board.addon.icon", {
        id: boardId,
        addon,
        variant,
        sha256: ref.sha256,
      }).then((icon) => {
        const bytes = Uint8Array.from(atob(icon.data_base64), (c) => c.charCodeAt(0));
        const made = URL.createObjectURL(new Blob([bytes], { type: icon.type === "svg" ? "image/svg+xml" : "image/png" }));
        here.set(ref.sha256, made);
        return made;
      });
      // A refusal is not kept: the next list read asks again.
      url.catch(() => urls.delete(ref.sha256));
      urls.set(ref.sha256, url);
    }
    return url;
  }

  // Whether the app is drawn dark: the theme chosen in Settings, or the system's when it follows the system.
  let systemDark = $state(typeof window !== "undefined" && !!window.matchMedia?.("(prefers-color-scheme: dark)").matches);
  if (typeof window !== "undefined") {
    window.matchMedia?.("(prefers-color-scheme: dark)").addEventListener?.("change", (e) => (systemDark = e.matches));
  }
  function dark(): boolean {
    const theme = settings()?.theme ?? "system";
    return theme === "dark" || (theme === "system" && systemDark);
  }
</script>

<script lang="ts">
  import Icon from "../ui/Icon.svelte";

  let { boardId, addon, size = 12 }: { boardId: string; addon: Iconed; size?: number } = $props();

  const variant = $derived<"light" | "dark">(dark() && addon.icon_dark ? "dark" : "light");
  const ref = $derived(variant === "dark" ? addon.icon_dark : addon.icon);
  let url = $state("");
  let urlHash = $state("");
  /** It came after its box was drawn: it fades in. */
  let late = $state(false);
  /** The hash of the icon that was refused: one refused before is not a wait, however often it is asked again. */
  let refused = $state("");

  $effect(() => {
    const want = ref;
    const name = addon.name;
    const board = boardId;
    const as = variant;
    if (!want) {
      url = "";
      urlHash = "";
      return;
    }
    if (want.sha256 === urlHash) return;
    const got = here.get(want.sha256);
    if (got) {
      late = false;
      url = got;
      urlHash = want.sha256;
      return;
    }
    let current = true;
    urlOf(board, name, as, want)
      .then((u) => {
        if (!current) return;
        late = true;
        url = u;
        urlHash = want.sha256;
      })
      .catch((e) => {
        if (!current) return;
        url = "";
        urlHash = "";
        refused = want.sha256;
        logUiError(`board.addon.icon ${name}`, e);
      });
    return () => {
      current = false;
    };
  });
</script>

<span
  class="addon-ico"
  style="--ico:{size}px"
  data-addon-icon={url ? variant : ref && ref.sha256 !== refused ? "waiting" : "default"}
  data-addon-icon-hash={url ? urlHash : ""}
>
  {#if url}<img class:late src={url} alt="" draggable="false" />{:else if !ref || ref.sha256 === refused}<Icon name="layers" />{/if}
</span>

<style>
  /* The app's list-icon size (svg.i.sm) unless asked larger, so it sits where an icon sits in every list. */
  .addon-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    width: var(--ico);
    height: var(--ico);
  }
  .addon-ico img {
    width: var(--ico);
    height: var(--ico);
    object-fit: contain;
    display: block;
  }
  .addon-ico :global(svg.i) {
    width: max(12px, calc(var(--ico) * 0.6));
    height: max(12px, calc(var(--ico) * 0.6));
  }
  .addon-ico img.late {
    animation: arrive 140ms ease-out;
  }
  @keyframes arrive {
    from {
      opacity: 0;
    }
  }
</style>
