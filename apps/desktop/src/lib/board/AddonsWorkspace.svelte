<script module lang="ts">
  type CachedRemoteAsset = { name: string; addon: string; version: string; size: number; url: string };
  type CachedRemoteRelease = {
    tag: string;
    name: string;
    prerelease: boolean;
    published_at?: string | null;
    notes: string;
    html_url?: string | null;
    assets: CachedRemoteAsset[];
  };
  type CachedRepoResult = { repo: string; releases: CachedRemoteRelease[]; error: string };
  const CATALOG_CACHE_TTL_MS = 5 * 60 * 1000;
  let sharedCatalogCache: { reposKey: string; checkedAt: number; results: CachedRepoResult[] } | null = null;
</script>

<script lang="ts">
  // A board's add-ons (HeliOS docs/addons.md section 9). The left list is the board's installed add-ons, each named
  // by itself, and is the one switcher; Install adds one from a file. The right is the chosen add-on's entry: first
  // the part Atlas draws alike for every add-on, from `addon.list`, `addon.describe` and `addon.settings.get` (its
  // state and why, versions, interfaces, claims, settings, and enable, disable, update, rollback, remove, logs), then
  // what the add-on defines: its described page (AddonPage), its own UI in a frame with Open in browser, or nothing.
  // Atlas names no add-on: everything here is read from the board.
  import { onMount, untrack } from "svelte";
  import { call, onFileDrag } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import { breadcrumb, logUiError, topic } from "../stores/app.svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import AddonIcon, { type IconRef } from "./AddonIcon.svelte";
  import AddonPage from "./AddonPage.svelte";
  import {
    ADDON_PLACEMENTS,
    readAddonPlacementOverrides,
    resolveAddonPlacement,
    resolveAddonUrl,
    saveAddonPlacement,
    type AddonPlacement,
  } from "./addonNav";
  import type { BoardCamera } from "./types";
  import { styxCameraId, styxListEntries } from "../vision/cameraStream";

  type Interface = { name: string; range: string; offered?: string | null; met: boolean };
  type Claim = { name: string; kind: string; value?: unknown; met: boolean; holder?: string | null };
  type Item = {
    name: string;
    title?: string;
    version: string;
    previous?: string | null;
    summary?: string | null;
    state: string;
    why?: string | null;
    page?: string;
    url?: string | null;
    page_sha256?: string | null;
    interfaces?: Interface[];
    claims?: Claim[];
    warnings?: string[];
    icon?: IconRef;
    icon_dark?: IconRef;
    /** Who signed it: null where no key the board trusts did, absent on a board that does not say. */
    signed_by?: string | null;
    /** The account its program runs as; none: it runs no program. */
    account?: string | null;
    /** The cameras it was given, by Styx's id; absent on a board that gives none. */
    cameras?: string[];
    /** Whether this add-on declares Styx camera access (e.g. `groups = ["styx"]`). */
    takes_cameras?: boolean;
    /** Optional default navigation placement from HeliOS (`top` | `pipelines` | `system` | `addons`). */
    page_placement?: string | null;
  };
  type Decl = { name: string; args: { name: string; type: string; default?: unknown }[]; ok: string; policy: string };
  type Described = { name: string; page_kind: string; page?: Record<string, unknown> | null; page_sha256?: string | null; calls?: Decl[]; url?: string | null };
  type Declared = {
    key: string;
    type: string;
    default: unknown;
    min?: number;
    max?: number;
    step?: number;
    choices?: string[];
    label: string;
    help?: string;
    restart?: boolean;
  };
  type Setting = { declared: Declared; value?: unknown };
  /** `title` and `version` are the package's own, once it was read. */
  type Progress = { phase: string; sent: number; total: number; title?: string; version?: string };
  type RemoteAddonAsset = CachedRemoteAsset;
  type RemoteAddonRelease = CachedRemoteRelease;
  type RepoCatalogResult = CachedRepoResult;

  let {
    boardId,
    online,
    cameras = [],
    host = null,
    initialAddon = null,
    initialSubTab = null,
  }: {
    boardId: string;
    online: boolean;
    cameras?: BoardCamera[];
    host?: string | null;
    initialAddon?: string | null;
    initialSubTab?: "page" | "manage" | "logs" | null;
  } = $props();

  const STATE_WORDS: Record<string, string> = {
    running: "Running",
    starting: "Starting",
    starting_late: "Starting late",
    stopped: "Stopped",
    failed: "Failed",
    needs_update: "Needs an update for this HeliOS",
  };
  const STATE_TONE: Record<string, string> = {
    running: "ok",
    starting: "info",
    starting_late: "warn",
    stopped: "off",
    failed: "err",
    needs_update: "warn",
  };

  let list = $state<Item[] | null>(null);
  let listError = $state("");
  let chosen = $state("");
  let described = $state<Record<string, Described>>({});
  let settings = $state<Record<string, Setting[]>>({});
  /** The board's words for the last action, at the entry (or the list, for an install). */
  let said = $state<{ tone: "ok" | "err" | "info"; text: string; where: string } | null>(null);
  let busy = $state("");
  let confirmRemove = $state(false);
  /** The add-on's own page that has loaded: until then its frame, white while empty, is not drawn. */
  let frameShown = $state("");
  let logs = $state<string | null>(null);
  let logsLoading = $state(false);
  let settingError = $state<Record<string, string>>({});
  let claimError = $state<Record<string, string>>({});
  type EntrySubTab = "page" | "manage" | "logs";
  let entryTab = $state<EntrySubTab>("manage");
  let draggingFile = $state(false);
  let htmlDragDepth = 0;
  let placementOverrides = $state<Record<string, AddonPlacement>>({});

  $effect(() => {
    placementOverrides = readAddonPlacementOverrides(boardId);
  });

  function hasAddonPage(a: Item | null): boolean {
    return !!a && (a.page === "described" || a.page === "web");
  }

  function defaultTabFor(a: Item | null): EntrySubTab {
    return hasAddonPage(a) ? "page" : "manage";
  }

  $effect(() => {
    if (!initialAddon) return;
    chosen = initialAddon;
    if (initialSubTab) {
      entryTab = initialSubTab;
    }
  });

  // Online Add-ons Install Modal (Check remote repos + Local file) & cached background update badges
  const DEFAULT_ADDON_REPO = "Prometheus-Dynamics/HeliOS";
  const ADDON_REPOS_STORAGE_KEY = "atlas.addons.release_repos";
  const LEGACY_ADDON_REPO_STORAGE_KEY = "atlas.addons.release_repo";
  function readSavedAddonRepos(): string[] {
    try {
      if (typeof window === "undefined") return [DEFAULT_ADDON_REPO];
      const raw = window.localStorage?.getItem(ADDON_REPOS_STORAGE_KEY);
      if (raw) {
        const parsed = JSON.parse(raw);
        if (Array.isArray(parsed)) {
          const clean = [...new Set(parsed.map((s) => String(s ?? "").trim()).filter((s) => s.includes("/")))];
          if (clean.length > 0) return clean;
        }
      }
      const legacy = window.localStorage?.getItem(LEGACY_ADDON_REPO_STORAGE_KEY)?.trim();
      if (legacy && legacy.includes("/")) return [legacy];
    } catch {
      // Ignore private-mode storage errors.
    }
    return [DEFAULT_ADDON_REPO];
  }
  function persistAddonRepos(repos: string[]) {
    try {
      if (typeof window !== "undefined") {
        window.localStorage?.setItem(ADDON_REPOS_STORAGE_KEY, JSON.stringify(repos));
      }
    } catch {
      // Ignore private-mode storage errors.
    }
  }

  /** Compare semver-ish version strings (e.g. "0.4.0" vs "0.2.0"). Returns >0 if a > b. */
  function compareAddonVersions(a: string, b: string): number {
    const clean = (v: string) =>
      (v.trim().replace(/^v/i, "").split(/[+-]/)[0] ?? "")
        .split(".")
        .map((n) => Number.parseInt(n, 10) || 0);
    const pa = clean(a);
    const pb = clean(b);
    const len = Math.max(pa.length, pb.length);
    for (let i = 0; i < len; i++) {
      const diff = (pa[i] ?? 0) - (pb[i] ?? 0);
      if (diff !== 0) return diff;
    }
    return a.trim().localeCompare(b.trim());
  }

  let installModalOpen = $state(false);
  let installModalTab = $state<"remote" | "local">("remote");
  let installModalFocusAddon = $state<string | null>(null);
  let savedRepos = $state<string[]>(readSavedAddonRepos());
  let newRepoInput = $state("");
  let catalogLoading = $state(false);
  let catalogChecked = $state(false);
  let repoCatalogs = $state<RepoCatalogResult[]>(sharedCatalogCache?.results ?? []);

  type CatalogRow = {
    key: string;
    repo: string;
    asset: RemoteAddonAsset;
    release: RemoteAddonRelease;
    installed: Item | null;
    status: "installed" | "update" | "available";
  };

  const catalogByRepo = $derived.by(() => {
    const installedByName = new Map((list ?? []).map((i) => [i.name.toLowerCase(), i]));
    return repoCatalogs.map((rc) => {
      const entries: CatalogRow[] = [];
      for (const rel of rc.releases) {
        for (const asset of rel.assets) {
          const inst = installedByName.get(asset.addon.toLowerCase()) ?? null;
          const status: "installed" | "update" | "available" = !inst
            ? "available"
            : compareAddonVersions(asset.version, inst.version) > 0
              ? "update"
              : "installed";
          entries.push({ key: `${rc.repo}:${rel.tag}:${asset.name}`, repo: rc.repo, asset, release: rel, installed: inst, status });
        }
      }
      return { repo: rc.repo, error: rc.error, entries };
    });
  });

  /** Best available remote update per installed add-on name (lowercase), used for row update badges. */
  const availableUpdatesByAddon = $derived.by(() => {
    const best: Record<string, CatalogRow> = {};
    for (const group of catalogByRepo) {
      for (const entry of group.entries) {
        if (entry.status !== "update") continue;
        const k = entry.asset.addon.toLowerCase();
        const prev = best[k];
        if (!prev || compareAddonVersions(entry.asset.version, prev.asset.version) > 0) {
          best[k] = entry;
        }
      }
    }
    return best;
  });

  function formatBytes(n: number): string {
    if (!Number.isFinite(n) || n <= 0) return "—";
    if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
    if (n >= 1024) return `${Math.round(n / 1024)} KB`;
    return `${n} B`;
  }

  async function checkAddonUpdates(opts?: { force?: boolean; silent?: boolean }) {
    const repos = savedRepos.length > 0 ? savedRepos : [DEFAULT_ADDON_REPO];
    const reposKey = repos.join("|");
    if (
      !opts?.force &&
      sharedCatalogCache &&
      sharedCatalogCache.reposKey === reposKey &&
      Date.now() - sharedCatalogCache.checkedAt < CATALOG_CACHE_TTL_MS
    ) {
      repoCatalogs = sharedCatalogCache.results;
      catalogChecked = true;
      return;
    }
    catalogLoading = true;
    try {
      const results = await Promise.all(
        repos.map(async (repo): Promise<RepoCatalogResult> => {
          try {
            const got = await call<{ repo?: string; releases?: RemoteAddonRelease[] }>("board.addon.releases", { repo });
            return {
              repo: got?.repo ?? repo,
              releases: Array.isArray(got?.releases) ? got.releases : [],
              error: "",
            };
          } catch (e) {
            if (!opts?.silent) logUiError("board.addon.releases", e);
            return {
              repo,
              releases: [],
              error: e instanceof Error ? e.message : String(e),
            };
          }
        }),
      );
      repoCatalogs = results;
      catalogChecked = true;
      sharedCatalogCache = { reposKey, checkedAt: Date.now(), results };
    } finally {
      catalogLoading = false;
    }
  }

  function addAddonRepo() {
    const cleaned = newRepoInput.trim().replace(/^https?:\/\/github\.com\//i, "").replace(/\/+$/, "");
    if (!cleaned || !cleaned.includes("/")) return;
    if (!savedRepos.some((r) => r.toLowerCase() === cleaned.toLowerCase())) {
      savedRepos = [...savedRepos, cleaned];
      persistAddonRepos(savedRepos);
    }
    newRepoInput = "";
    void checkAddonUpdates({ force: true });
  }

  function removeAddonRepo(repo: string) {
    const next = savedRepos.filter((r) => r !== repo);
    savedRepos = next.length > 0 ? next : [DEFAULT_ADDON_REPO];
    persistAddonRepos(savedRepos);
    repoCatalogs = repoCatalogs.filter((rc) => rc.repo !== repo);
    sharedCatalogCache = null;
  }

  function openInstallModal(tab: "remote" | "local" = "remote", focusAddon: string | null = null) {
    installModalTab = tab;
    installModalFocusAddon = focusAddon;
    installModalOpen = true;
    if (tab === "remote" && !catalogLoading) {
      void checkAddonUpdates({ force: !catalogChecked });
    }
  }

  function closeInstallModal() {
    installModalOpen = false;
    installModalFocusAddon = null;
  }

  async function installRemote(asset: RemoteAddonAsset) {
    before = progress;
    busy = "install";
    said = null;
    installModalOpen = false;
    breadcrumb(`add-on install remote ${asset.name}`);
    try {
      const got = await call<{ chosen: boolean; name?: string; title?: string; version?: string; installed?: Item }>(
        "board.addon.install_url",
        { id: boardId, url: asset.url, name: asset.name },
      );
      if (got.chosen && got.name) {
        chosen = got.name;
        const why = got.installed?.why ? `: ${got.installed.why}` : "";
        said = { tone: "ok", text: `Installed ${got.title || got.name} ${got.version ?? ""}${why}`, where: "list" };
      }
    } catch (e) {
      said = { tone: "err", text: e instanceof Error ? e.message : String(e), where: "list" };
      logUiError("board.addon.install_url", e);
    } finally {
      busy = "";
      await loadList();
    }
  }

  // Lightweight cached background update check once an online board reports installed add-ons.
  let bgCheckDoneForBoard = "";
  $effect(() => {
    const bid = boardId;
    const hasInstalled = online && Array.isArray(list) && list.length > 0;
    if (!hasInstalled || untrack(() => bgCheckDoneForBoard) === bid) return;
    untrack(() => {
      bgCheckDoneForBoard = bid;
      void checkAddonUpdates({ silent: true });
    });
  });

  const item = $derived(list?.find((i) => i.name === chosen) ?? null);
  const itemHasPage = $derived(hasAddonPage(item));
  const effectiveEntryTab = $derived<EntrySubTab>(entryTab === "page" && !itemHasPage ? "manage" : entryTab);
  const itemPlacement = $derived<AddonPlacement>(
    item ? resolveAddonPlacement(boardId, item.name, item.page_placement, placementOverrides) : "addons",
  );
  /** The add-on's own page. Rewrites `.local` to direct board IP/host in both desktop and web mode so WebKitGTK loads cleanly. */
  const url = $derived(resolveAddonUrl(item?.url, host));
  const entry = $derived(item ? described[item.name] : undefined);
  const progress = $derived(topic<Progress>(`addon_install:${boardId}`));
  /** What the last install left there: not this one's. */
  let before = $state.raw<Progress | undefined>(undefined);
  /** The install under way, until the board's answer to it is here. */
  const installing = $derived(busy === "install" && progress !== before ? progress : null);
  function stage(p: Progress): string {
    const what = p.title ? `${p.title} ${p.version ?? ""}` : "the package";
    if (p.phase === "downloading") {
      return p.total > 0 ? `Downloading ${what}: ${Math.round((p.sent / Math.max(1, p.total)) * 100)}%` : `Downloading ${what}…`;
    }
    if (p.phase === "sending") return `Sending ${what}: ${Math.round((p.sent / Math.max(1, p.total)) * 100)}%`;
    return p.title ? `Installing ${what}` : `Checking ${what}`;
  }

  async function loadList() {
    try {
      const got = await call<Item[]>("board.addon.list", { id: boardId });
      if (!Array.isArray(got)) {
        list = null;
        listError = "The board's add-on list was not reported.";
        return;
      }
      list = got;
      listError = "";
      if (!list.some((i) => i.name === chosen)) {
        const next = list[0] ?? null;
        chosen = next?.name ?? "";
        if (!initialSubTab) entryTab = defaultTabFor(next);
      }
    } catch (e) {
      listError = e instanceof Error ? e.message : String(e);
      logUiError("board.addon.list", e);
    }
  }

  async function loadEntry(name: string, digest: string | null | undefined) {
    const have = described[name];
    if (!have || have.page_sha256 !== (digest ?? null)) {
      try {
        const got = await call<Described>("board.addon.describe", { id: boardId, name });
        described = { ...described, [name]: got };
      } catch (e) {
        logUiError("board.addon.describe", e);
      }
    }
    try {
      const got = await call<{ settings: Setting[] }>("board.addon.settings.get", { id: boardId, name });
      settings = { ...settings, [name]: got.settings ?? [] };
    } catch (e) {
      logUiError("board.addon.settings.get", e);
    }
  }

  // The list: read when the view opens and after each change made here; between, the board's `addons` topic gives
  // each new list as it changes, also one nobody here asked for (an add-on that stopped or failed by itself).
  $effect(() => {
    if (!online) return;
    void boardId;
    untrack(() => void loadList());
  });
  const listSaid = $derived(topic<Item[]>(`addons:${boardId}`));
  $effect(() => {
    const now = listSaid;
    if (!Array.isArray(now)) return;
    untrack(() => {
      list = now;
      if (!now.some((i) => i.name === chosen)) {
        const next = now[0] ?? null;
        chosen = next?.name ?? "";
        entryTab = defaultTabFor(next);
      }
    });
  });
  // On a board's own page that topic is `addons`, its own board's, and the list is read again as it changes.
  $effect(() => {
    if (IS_WEB_MODE && topic("addons") && online) untrack(() => void loadList());
  });

  $effect(() => {
    const current = item;
    if (!current || !online) return;
    const name = current.name;
    const digest = current.page_sha256;
    untrack(() => void loadEntry(name, digest));
  });

  function choose(name: string) {
    const next = list?.find((i) => i.name === name) ?? null;
    chosen = name;
    entryTab = defaultTabFor(next);
    confirmRemove = false;
    frameShown = "";
    logs = null;
    said = null;
    settingError = {};
    claimError = {};
    cameraError = {};
  }

  function setItemPlacement(next: AddonPlacement) {
    if (!item) return;
    placementOverrides = saveAddonPlacement(boardId, item.name, next);
  }

  async function installDropped() {
    if (!online || busy !== "") return;
    before = progress;
    busy = "install";
    said = null;
    installModalOpen = false;
    breadcrumb("add-on install (dropped file)");
    try {
      const got = await call<{ chosen: boolean; name?: string; title?: string; version?: string; installed?: Item }>("board.addon.install", {
        id: boardId,
        drop: true,
      });
      if (got.chosen && got.name) {
        chosen = got.name;
        const why = got.installed?.why ? `: ${got.installed.why}` : "";
        said = { tone: "ok", text: `Installed ${got.title || got.name} ${got.version ?? ""}${why}`, where: "list" };
      }
    } catch (e) {
      said = { tone: "err", text: e instanceof Error ? e.message : String(e), where: "list" };
      logUiError("board.addon.install", e);
    } finally {
      busy = "";
      await loadList();
    }
  }

  async function installDroppedWebFile(file: File) {
    if (!online || busy !== "") return;
    if (!file.name.toLowerCase().endsWith(".addon")) {
      said = { tone: "err", text: `${file.name}: drop a signed .addon package.`, where: "list" };
      return;
    }
    busy = "install";
    said = null;
    installModalOpen = false;
    breadcrumb(`add-on install web drop ${file.name}`);
    try {
      const buf = await file.arrayBuffer();
      const digest = await crypto.subtle.digest("SHA-256", buf);
      const sha256 = [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
      const resp = await fetch(`/api/addons/upload/${sha256}`, {
        method: "PUT",
        headers: { "Content-Type": "application/octet-stream" },
        body: buf,
      });
      if (!resp.ok) {
        const body = await resp.text().catch(() => "");
        throw new Error(`Upload failed (${resp.status}): ${body || resp.statusText}`);
      }
      await call("board.action", {
        id: boardId,
        action: "addon.install",
        args: JSON.stringify({ sha256 }),
      });
      said = { tone: "ok", text: `Installed ${file.name}.`, where: "list" };
    } catch (e) {
      said = { tone: "err", text: e instanceof Error ? e.message : String(e), where: "list" };
      logUiError("board.addon.install", e);
    } finally {
      busy = "";
      await loadList();
    }
  }

  onMount(() =>
    onFileDrag((event) => {
      if (IS_WEB_MODE) return;
      const locked = !online || busy !== "";
      draggingFile = event === "enter" && !locked;
      if (event === "drop" && !locked) {
        void installDropped();
      }
    }),
  );

  function onHtmlDragEnter(e: DragEvent) {
    if (!online || busy !== "") return;
    if (e.dataTransfer?.types && !Array.from(e.dataTransfer.types).includes("Files")) return;
    e.preventDefault();
    htmlDragDepth += 1;
    draggingFile = true;
  }

  function onHtmlDragOver(e: DragEvent) {
    if (!online || busy !== "") return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
  }

  function onHtmlDragLeave(e: DragEvent) {
    e.preventDefault();
    htmlDragDepth = Math.max(0, htmlDragDepth - 1);
    if (htmlDragDepth === 0) draggingFile = false;
  }

  function onHtmlDrop(e: DragEvent) {
    e.preventDefault();
    htmlDragDepth = 0;
    draggingFile = false;
    if (!online || busy !== "") return;
    // In Desktop Tauri mode, `onFileDrag` already handles native OS file drops with full local paths.
    if (!IS_WEB_MODE) return;
    const file = e.dataTransfer?.files?.[0];
    if (file) void installDroppedWebFile(file);
  }

  async function act(what: string, run: () => Promise<unknown>, done: string) {
    busy = what;
    said = null;
    breadcrumb(`add-on ${what}${item ? ` ${item.name}` : ""}`);
    try {
      await run();
      if (done) said = { tone: "ok", text: done, where: "entry" };
    } catch (e) {
      said = { tone: "err", text: e instanceof Error ? e.message : String(e), where: what === "install" ? "list" : "entry" };
      logUiError(`board.addon.${what}`, e);
    } finally {
      busy = "";
      await loadList();
    }
  }

  async function install() {
    before = progress;
    busy = "install";
    said = null;
    installModalOpen = false;
    breadcrumb("add-on install");
    try {
      const got = await call<{ chosen: boolean; name?: string; title?: string; version?: string; installed?: Item }>("board.addon.install", {
        id: boardId,
      });
      if (got.chosen && got.name) {
        chosen = got.name;
        const why = got.installed?.why ? `: ${got.installed.why}` : "";
        said = { tone: "ok", text: `Installed ${got.title || got.name} ${got.version ?? ""}${why}`, where: "list" };
      }
    } catch (e) {
      said = { tone: "err", text: e instanceof Error ? e.message : String(e), where: "list" };
      logUiError("board.addon.install", e);
    } finally {
      busy = "";
      await loadList();
    }
  }

  const onBoard = (name: string, args: Record<string, unknown> = {}) => (callName: string) =>
    call(callName, { id: boardId, name, ...args });

  async function setSetting(name: string, key: string, value: unknown) {
    const { [key]: _gone, ...rest } = settingError;
    settingError = rest;
    try {
      const got = await call<{ settings: Setting[] }>("board.addon.settings.set", {
        id: boardId,
        name,
        values: { [key]: value },
      });
      settings = { ...settings, [name]: got.settings ?? [] };
    } catch (e) {
      settingError = { ...settingError, [key]: e instanceof Error ? e.message : String(e) };
      logUiError("board.addon.settings.set", e);
    }
  }

  async function setClaim(name: string, claim: Claim, value: unknown, take = false) {
    const { [claim.name]: _gone, ...rest } = claimError;
    claimError = rest;
    try {
      await call("board.addon.claims.set", { id: boardId, name, claim: claim.name, value, take });
    } catch (e) {
      claimError = { ...claimError, [claim.name]: e instanceof Error ? e.message : String(e) };
      logUiError("board.addon.claims.set", e);
    } finally {
      await loadList();
    }
  }

  // ── Cameras: which add-on was given each (`addon.list`), and who Styx says holds it now (`styx.list` `claimed_by`) ──
  /** Who holds each camera, by Styx's id: null where nobody does, undefined where Styx does not say. */
  let holders = $state<Record<string, string | null | undefined> | null>(null);
  let camerasError = $state("");
  let cameraBusy = $state("");
  let cameraError = $state<Record<string, string>>({});
  const takesCameras = $derived(
    typeof item?.takes_cameras === "boolean"
      ? item.takes_cameras
      : (item?.cameras?.length ?? 0) > 0 || (item?.page === "web" && !!item?.account),
  );
  /** The board's cameras, and any the add-on was given that is not there now. */
  const cameraIds = $derived([
    ...new Set([...Object.keys(holders ?? {}), ...(holders === null ? [] : (item?.cameras ?? []))]),
  ]);
  const cameraName = (id: string) => cameras.find((c) => styxCameraId(c) === id)?.name ?? id;
  const titleOf = (name: string) => list?.find((i) => i.name === name)?.title || name;
  function heldBy(id: string): string {
    const by = holders?.[id];
    if (by) return titleOf(by);
    const given = list?.find((i) => i.cameras?.includes(id));
    if (given) return `Given to ${given.title || given.name}, not held`;
    return by === null ? "No one" : "—";
  }

  async function readCameras() {
    const bid = boardId;
    try {
      const said = JSON.parse(await call<string>("board.action", { id: bid, action: "styx.list" }));
      if (bid !== boardId) return;
      holders = Object.fromEntries(
        styxListEntries(said).map((c) => [String(c.id), c.claimed_by as string | null | undefined]),
      );
      camerasError = "";
    } catch (e) {
      if (bid !== boardId) return;
      holders = null;
      const words = e instanceof Error ? e.message : String(e);
      // Orion's word for a resource nobody on the board provides.
      const why = words === "not found" ? "Styx is not running on this board." : words;
      // Asked each second: said once in the log.
      if (why !== camerasError) logUiError("styx.list", e);
      camerasError = why;
    }
  }

  $effect(() => {
    if (!online || !takesCameras) return;
    void boardId;
    let timer = 0;
    let shown = true;
    const read = async () => {
      await readCameras();
      if (shown) timer = window.setTimeout(read, 1000);
    };
    untrack(() => void read());
    return () => {
      shown = false;
      clearTimeout(timer);
      holders = null;
      camerasError = "";
    };
  });

  async function setCamera(addon: Item, id: string, give: boolean) {
    const { [id]: _gone, ...rest } = cameraError;
    cameraError = rest;
    cameraBusy = id;
    const others = (addon.cameras ?? []).filter((c) => c !== id);
    breadcrumb(`add-on ${addon.name}: ${give ? "give" : "take back"} ${id}`);
    try {
      await call("board.addon.cameras.set", { id: boardId, name: addon.name, cameras: give ? [...others, id] : others });
    } catch (e) {
      cameraError = { ...cameraError, [id]: e instanceof Error ? e.message : String(e) };
      logUiError("board.addon.cameras.set", e);
    } finally {
      await loadList();
      cameraBusy = "";
    }
  }

  async function loadAddonLogs(name: string) {
    logsLoading = true;
    try {
      const got = await call<{ text?: string }>("board.addon.logs", { id: boardId, name, lines: 200 });
      logs = typeof got.text === "string" ? got.text : "Not reported.";
    } catch (e) {
      logs = e instanceof Error ? e.message : String(e);
      logUiError("board.addon.logs", e);
    } finally {
      logsLoading = false;
    }
  }

  function openLogsTab(name: string) {
    entryTab = "logs";
    void loadAddonLogs(name);
  }

  /** The setting's value as the add-on reported it; null (not reported) is not its declared default. */
  const valueOf = (s: Setting): unknown => (s.value === undefined ? null : s.value);
  const show = (v: unknown) => (v === null || v === undefined || v === "" ? "—" : String(v));
</script>

<div
  class="aw"
  class:aw-dragging={draggingFile}
  role="region"
  aria-label="Board add-ons workspace"
  data-panel="addons"
  data-addon-dropzone={draggingFile ? "active" : "idle"}
  ondragenter={onHtmlDragEnter}
  ondragover={onHtmlDragOver}
  ondragleave={onHtmlDragLeave}
  ondrop={onHtmlDrop}
>
  {#if draggingFile}
    <div class="aw-drop-overlay" aria-live="polite">
      <div class="aw-drop-card">
        <Icon name="upload" />
        <b>Drop .addon package to verify &amp; install</b>
        <span class="sub2">Verified against board keys before transfer</span>
      </div>
    </div>
  {/if}
  <section class="panel aw-list">
    <div class="ph">
      <h2>Add-ons</h2>
      <span class="grow"></span>
      <button
        type="button"
        class="btn sm"
        data-addon-install
        disabled={!online || busy !== ""}
        onclick={() => openInstallModal("remote")}
      >
        <Icon name="upload" />Install
      </button>
    </div>
    <div class="aw-said" data-addon-install-said={said?.where === "list" ? said.tone : ""}>
      {#if installing}
        <Notice
          tone="info"
          spinning
          dismissible={false}
          text={stage(installing)}
        />
      {:else if said?.where === "list"}
        <Notice tone={said.tone} text={said.text} ondismiss={() => (said = null)} />
      {/if}
    </div>
    <div class="tbl aw-rows" role="listbox" aria-label="Installed add-ons">
      {#if listError}
        <Notice tone="err" text={listError} dismissible={false} />
      {:else if list && list.length === 0}
        <div class="aw-empty">No add-ons on this board.</div>
      {/if}
      {#each list ?? [] as a (a.name)}
        {@const rowUpd = online ? availableUpdatesByAddon[a.name.toLowerCase()] : undefined}
        <div
          role="option"
          tabindex="0"
          aria-selected={a.name === chosen}
          class="tr aw-row"
          class:sel={a.name === chosen}
          data-addon={a.name}
          onclick={() => choose(a.name)}
          onkeydown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              choose(a.name);
            }
          }}
        >
          <AddonIcon {boardId} addon={a} size={28} />
          <span class="aw-name">
            <b>{a.title || a.name}</b>
            <span class="sub2 mono">{a.version}</span>
          </span>
          <span class="aw-row-right">
            {#if rowUpd}
              <button
                type="button"
                class="aw-row-upd"
                data-addon-row-update={a.name}
                data-addon-row-update-ver={rowUpd.asset.version}
                aria-label={`Update ${a.title || a.name} to v${rowUpd.asset.version}`}
                title={`Update available: v${rowUpd.asset.version} (${rowUpd.repo})`}
                onclick={(e) => {
                  e.stopPropagation();
                  openInstallModal("remote", a.name);
                }}
              >
                <Icon name="arrowUp" />
              </button>
            {/if}
            <span class="chip {online ? (STATE_TONE[a.state] ?? 'off') : 'off'}" data-addon-state={a.state}>{!online ? "—" : a.state === "needs_update" ? "Needs update" : (STATE_WORDS[a.state] ?? a.state)}</span>
          </span>
        </div>
      {/each}
    </div>
  </section>

  <section class="panel aw-entry" data-addon-entry={item?.name ?? ""}>
    {#if item}
      <div class="ph aw-entry-ph">
        <AddonIcon {boardId} addon={item} size={20} />
        <h2>{item.title || item.name}</h2>
        <span class="chip {online ? (STATE_TONE[item.state] ?? 'off') : 'off'}" data-addon-entry-state={item.state}>{!online ? "—" : (STATE_WORDS[item.state] ?? item.state)}</span>
        <div class="seg aw-subtabs" role="tablist" aria-label="Add-on views" data-addon-subtabs>
          {#if itemHasPage}
            <button
              type="button"
              role="tab"
              aria-selected={effectiveEntryTab === "page"}
              class:on={effectiveEntryTab === "page"}
              data-addon-subtab="page"
              onclick={() => (entryTab = "page")}
            >{item.page === "web" ? "App" : "Controls"}</button>
          {/if}
          <button
            type="button"
            role="tab"
            aria-selected={effectiveEntryTab === "manage"}
            class:on={effectiveEntryTab === "manage"}
            data-addon-subtab="manage"
            onclick={() => (entryTab = "manage")}
          >Manage</button>
          <button
            type="button"
            role="tab"
            aria-selected={effectiveEntryTab === "logs"}
            class:on={effectiveEntryTab === "logs"}
            data-addon-subtab="logs"
            data-addon-logs
            disabled={!online}
            onclick={() => openLogsTab(item.name)}
          >Logs</button>
        </div>
        <span class="grow"></span>
        {#if item.state === "starting_late"}
          <button
            type="button"
            class="btn sm"
            data-addon-start
            disabled={!online || busy !== ""}
            onclick={() => act("enable", () => onBoard(item.name)("board.addon.enable"), "")}>Start</button
          >
        {/if}
        {#if item.state === "stopped" && !item.why}
          <button
            type="button"
            class="btn sm"
            data-addon-enable
            disabled={!online || busy !== ""}
            onclick={() => act("enable", () => onBoard(item.name)("board.addon.enable"), "")}>Enable</button
          >
        {:else}
          <button
            type="button"
            class="btn sm"
            data-addon-disable
            disabled={!online || busy !== "" || item.state === "needs_update"}
            onclick={() => act("disable", () => onBoard(item.name)("board.addon.disable"), "")}>Disable</button
          >
        {/if}
        {#if item.page === "web"}
          {#if url}
            <span class="mono faint ell aw-head-url" data-addon-web-url title={url}>{url}</span>
          {/if}
          <button
            type="button"
            class="btn sm"
            data-addon-open
            disabled={!url}
            title={url ? `Open ${url} in browser` : "Web URL not reported yet"}
            onclick={() => url && call("board.open_url", { id: boardId, url }).catch((e) => logUiError("board.open_url", e))}
          >
            <Icon name="external" />Open in browser
          </button>
        {/if}
      </div>

      <div class="aw-body" class:aw-body-full={effectiveEntryTab === "logs" || (effectiveEntryTab === "page" && item.page === "web")}>
        {#if said?.where === "entry"}
          <span data-addon-said={said.tone}><Notice tone={said.tone} text={said.text} ondismiss={() => (said = null)} /></span>
        {/if}
        {#if item.why}
          <span data-addon-why><Notice tone={item.state === "needs_update" || item.state === "failed" || item.state === "starting_late" ? "warn" : "info"} text={item.why} dismissible={false} /></span>
        {/if}
        {#each item.warnings ?? [] as w (w)}
          <Notice tone="warn" text={w} dismissible={false} />
        {/each}

        {#if item.page === "described" && entry?.page}
          <div style:display={effectiveEntryTab === "page" ? "contents" : "none"}>
            {#key item.name}
              <AddonPage
                boardId={boardId}
                addon={item.name}
                page={entry.page}
                calls={entry.calls ?? []}
                live={online && item.state === "running"}
              />
            {/key}
            {#if item.state !== "running"}
              <Notice tone="info" text={`${item.title || item.name} is not running: its page is drawn with its controls off.`} dismissible={false} />
            {/if}
          </div>
        {/if}

        {#if effectiveEntryTab === "page"}
          {#if item.page === "web"}
            <div class="aw-web" data-addon-web>
              {#if url && item.state === "running"}
                <div class="aw-frame">
                  {#key url}
                    <iframe
                      class:shown={frameShown === url}
                      title={item.title || item.name}
                      src={url}
                      onload={() => (frameShown = url ?? "")}
                    ></iframe>
                  {/key}
                </div>
              {:else}
                <Notice tone="info" text={`${item.title || item.name} is ${STATE_WORDS[item.state] ?? item.state}. Enable it to view its web app.`} dismissible={false} />
              {/if}
            </div>
          {/if}
        {:else if effectiveEntryTab === "logs"}
          <div class="aw-logs-pane">
            <div class="aw-logs-bar">
              <span class="sub2 mono">Service journal for {item.name}</span>
              <span class="grow"></span>
              <button
                type="button"
                class="btn sm"
                disabled={!online || logsLoading}
                onclick={() => void loadAddonLogs(item.name)}
              >
                <Icon name="retry" />{logsLoading ? "Refreshing…" : "Refresh"}
              </button>
            </div>
            <pre class="aw-logs aw-logs-full mono" data-addon-logs-text>{logs ?? (logsLoading ? "Loading logs…" : "No lines.")}</pre>
          </div>
        {:else}
          <div class="aw-manage-bar">
            <div class="aw-actions">
              {#if confirmRemove}
                <span class="aw-confirm" data-addon-remove-confirm>
                  <span>Remove {item.title || item.name}?</span>
                  <button
                    type="button"
                    class="btn sm danger"
                    data-addon-remove-yes
                    disabled={busy !== ""}
                    onclick={() => {
                      confirmRemove = false;
                      void act("remove", () => onBoard(item.name, { keep_state: true })("board.addon.remove"), "");
                    }}>Remove</button
                  >
                  <button
                    type="button"
                    class="btn sm danger"
                    data-addon-remove-data
                    disabled={busy !== ""}
                    onclick={() => {
                      confirmRemove = false;
                      void act("remove", () => onBoard(item.name, { keep_state: false })("board.addon.remove"), "");
                    }}>Remove with its data</button
                  >
                  <button type="button" class="btn sm quiet" data-addon-remove-no onclick={() => (confirmRemove = false)}>Cancel</button>
                </span>
              {:else}
                <button type="button" class="btn sm" data-addon-update disabled={!online || busy !== ""} onclick={install}>Update…</button>
                <button
                  type="button"
                  class="btn sm"
                  data-addon-rollback
                  disabled={!online || busy !== "" || !item.previous}
                  title={item.previous ? `Back to ${item.previous}` : "No previous version is kept"}
                  onclick={() => act("rollback", () => onBoard(item.name)("board.addon.rollback"), "")}>Rollback</button
                >
                <button type="button" class="btn sm danger" data-addon-remove disabled={!online || busy !== ""} onclick={() => (confirmRemove = true)}>Remove</button>
              {/if}
            </div>
            {#if itemHasPage}
              <label class="aw-placement-row">
                <span class="sub2">Navigation</span>
                <select
                  class="sel aw-placement-sel"
                  aria-label="Navigation placement"
                  data-addon-placement
                  value={itemPlacement}
                  onchange={(e) => setItemPlacement((e.currentTarget as HTMLSelectElement).value as AddonPlacement)}
                >
                  {#each ADDON_PLACEMENTS as pl (pl.id)}
                    <option value={pl.id}>{pl.label}</option>
                  {/each}
                </select>
              </label>
            {/if}
          </div>
          <div class="aw-std">
            <dl class="kv" data-addon-facts>
              <dt>Version</dt><dd class="mono">{item.version}</dd>
              <dt>Previous</dt><dd class="mono">{show(item.previous)}</dd>
              <dt>Signed by</dt>
              <dd data-addon-signer>{item.signed_by === null ? "No key this board trusts" : show(item.signed_by)}</dd>
              {#if item.summary}<dt>About</dt><dd class="aw-about">{item.summary}</dd>{/if}
              {#each item.interfaces ?? [] as i (i.name)}
                <dt>{i.name}</dt>
                <dd class="mono" data-addon-interface={i.name} data-met={i.met}>
                  <span class="chip {i.met ? 'ok' : 'warn'}">{i.met ? "met" : "not met"}</span>
                  needs {i.range} · {i.offered ? `board has ${i.offered}` : "board has none"}
                </dd>
              {/each}
            </dl>
            {#if (item.claims ?? []).length > 0}
              <div class="tbl aw-claims" data-addon-claims>
                <div class="tr h aw-claim"><span>Claim</span><span>Kind</span><span>Assigned</span><span>Change</span></div>
                {#each item.claims ?? [] as c (c.name)}
                  <div class="tr aw-claim" class:warnrow={!c.met} data-addon-claim={c.name}>
                    <span class="mono">{c.name}</span>
                    <span>{c.kind}</span>
                    <span class="mono aw-claim-val" data-addon-claim-value
                      >{#if !c.met && c.holder && (list ?? []).some((a) => a.name === c.holder)}<AddonIcon
                          {boardId}
                          addon={(list ?? []).find((a) => a.name === c.holder)!}
                        />{/if}{c.met ? show(c.value) : c.holder ? `unmet: held by ${c.holder}` : "unmet"}</span
                    >
                    <span class="aw-claim-change">
                      {#if !c.met && c.holder}
                        <button
                          type="button"
                          class="btn sm"
                          data-addon-claim-take
                          disabled={!online}
                          onclick={() => setClaim(item.name, c, null, true)}>Take from {c.holder}</button
                        >
                      {:else if c.kind !== "hardware"}
                        <input
                          class="inp aw-input mono"
                          aria-label={`New value for ${c.name}`}
                          placeholder="New value"
                          disabled={!online}
                          onkeydown={(e) => {
                            if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur();
                          }}
                          onchange={(e) => {
                            const raw = (e.currentTarget as HTMLInputElement).value.trim();
                            if (!raw) return;
                            void setClaim(item.name, c, c.kind === "port" ? Number(raw) : raw);
                            (e.currentTarget as HTMLInputElement).value = "";
                          }}
                        />
                      {/if}
                    </span>
                  </div>
                  {#if claimError[c.name]}
                    <Notice tone="err" text={claimError[c.name]!} dismissible={false} />
                  {/if}
                {/each}
              </div>
            {/if}
            {#if takesCameras}
              <div class="tbl aw-claims" data-addon-cameras>
                <div class="tr h aw-camera"><span>Camera</span><span>Held by</span><span></span></div>
                {#if camerasError}
                  <Notice tone="err" text={camerasError} dismissible={false} />
                {:else if holders && cameraIds.length === 0}
                  <div class="aw-empty">No cameras on this board.</div>
                {/if}
                {#each cameraIds as id (id)}
                  {@const given = (item.cameras ?? []).includes(id)}
                  <div class="tr aw-camera" data-addon-camera={id}>
                    <span>{cameraName(id)}</span>
                    <span data-addon-camera-holder>{online ? heldBy(id) : "—"}</span>
                    <span class="aw-claim-change">
                      <button
                        type="button"
                        class="btn sm"
                        data-addon-camera-set={given ? "take" : "give"}
                        disabled={!online || cameraBusy !== ""}
                        onclick={() => setCamera(item, id, !given)}>{given ? "Take back" : `Give to ${item.title || item.name}`}</button
                      >
                    </span>
                  </div>
                  {#if cameraError[id]}
                    <span data-addon-camera-error><Notice tone="err" text={cameraError[id]!} dismissible={false} /></span>
                  {/if}
                {/each}
                {#if cameraIds.length > 0}
                  <div class="aw-empty">While an add-on holds a camera, only it can change the camera's settings.</div>
                {/if}
              </div>
            {/if}
            {#if (settings[item.name] ?? []).length > 0}
              <div class="aw-settings" data-addon-settings>
                {#each settings[item.name] ?? [] as s (s.declared.key)}
                  {@const d = s.declared}
                  {@const v = valueOf(s)}
                  <div class="aw-setting" data-addon-setting={d.key}>
                    {#if (d.type === "int" || d.type === "float") && v === null}
                      <span class="aw-lbl" title={d.help ?? ""}>{d.label}</span>
                      <span class="faint mono">Not reported</span>
                    {:else if d.type === "int" || d.type === "float"}
                      <StudioControl
                        label={d.label}
                        help={d.help}
                        value={Number(v)}
                        min={d.min ?? 0}
                        max={d.max ?? Math.max(100, Number(v) * 2)}
                        step={d.step ?? (d.type === "int" ? 1 : 0.1)}
                        decimals={d.type === "int" ? 0 : 1}
                        disabled={!online}
                        onchange={(n) => setSetting(item.name, d.key, d.type === "int" ? Math.round(n) : n)}
                      />
                    {:else}
                      <span class="aw-lbl" title={d.help ?? ""}>{d.label}</span>
                      {#if d.type === "bool" || d.type === "choice"}
                        {@const options = d.type === "bool" ? [false, true] : (d.choices ?? [])}
                        <span class="seg" role="radiogroup" aria-label={d.label}>
                          {#each options as o (String(o))}
                            <button
                              type="button"
                              role="radio"
                              aria-checked={o === v}
                              class:on={o === v}
                              disabled={!online}
                              onclick={() => {
                                if (o !== v) void setSetting(item.name, d.key, o);
                              }}>{d.type === "bool" ? (o ? "On" : "Off") : String(o)}</button
                            >
                          {/each}
                        </span>
                      {:else}
                        <input
                          class="inp aw-input"
                          aria-label={d.label}
                          value={String(v ?? "")}
                          disabled={!online}
                          onkeydown={(e) => {
                            if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur();
                          }}
                          onchange={(e) => setSetting(item.name, d.key, (e.currentTarget as HTMLInputElement).value)}
                        />
                      {/if}
                      {#if d.restart}<span class="sub2">restarts it</span>{/if}
                    {/if}
                    {#if settingError[d.key]}
                      <span class="aw-err" data-addon-setting-error><Notice tone="err" text={settingError[d.key]!} dismissible={false} /></span>
                    {/if}
                  </div>
                {/each}
              </div>
            {/if}
          </div>
        {/if}
      </div>
    {:else if list}
      <div class="aw-empty">Install an add-on from a file to see it here.</div>
    {/if}
  </section>
</div>

{#if installModalOpen}
  <div
    class="aw-modal-bg"
    role="presentation"
    data-addon-install-modal
    onclick={(e) => {
      if (e.target === e.currentTarget) closeInstallModal();
    }}
    onkeydown={(e) => {
      if (e.key === "Escape") closeInstallModal();
    }}
  >
    <div class="aw-modal" role="dialog" aria-modal="true" aria-label="Install Add-on">
      <div class="aw-modal-head">
        <h2>Install Add-on</h2>
        <div class="seg" role="tablist" aria-label="Add-on install source" data-addon-catalog-tabs>
          <button
            type="button"
            role="tab"
            aria-selected={installModalTab === "remote"}
            class:on={installModalTab === "remote"}
            data-addon-tab="remote"
            onclick={() => {
              installModalTab = "remote";
              if (!catalogChecked && !catalogLoading) void checkAddonUpdates();
            }}
          >Check remote</button>
          <button
            type="button"
            role="tab"
            aria-selected={installModalTab === "local"}
            class:on={installModalTab === "local"}
            data-addon-tab="local"
            onclick={() => (installModalTab = "local")}
          >Local file</button>
        </div>
        <span class="grow"></span>
        <button type="button" class="btn sm quiet" data-addon-modal-close onclick={closeInstallModal} aria-label="Close">
          <Icon name="x" />
        </button>
      </div>

      <div class="aw-modal-body">
        {#if installModalTab === "remote"}
          <div class="aw-repos-bar">
            <div class="aw-repo-chips" data-addon-repo-list>
              {#each savedRepos as repo (repo)}
                <span class="aw-repo-chip mono" data-addon-saved-repo={repo}>
                  <span>{repo}</span>
                  {#if savedRepos.length > 1}
                    <button
                      type="button"
                      class="aw-repo-rm"
                      aria-label={`Remove ${repo}`}
                      onclick={() => removeAddonRepo(repo)}
                    >×</button>
                  {/if}
                </span>
              {/each}
            </div>
            <div class="aw-repo-add-row">
              <input
                class="inp mono aw-repo-inp"
                type="text"
                placeholder="Add GitHub repo (owner/repo)"
                aria-label="Add GitHub repository"
                data-addon-repo-input
                bind:value={newRepoInput}
                onkeydown={(e) => {
                  if (e.key === "Enter") addAddonRepo();
                }}
              />
              <button
                type="button"
                class="btn sm"
                data-addon-repo-add
                disabled={!newRepoInput.trim().includes("/")}
                onclick={addAddonRepo}
              >+ Add Repo</button>
              <button
                type="button"
                class="btn sm"
                data-addon-check-updates
                disabled={catalogLoading}
                onclick={() => void checkAddonUpdates({ force: true })}
              >
                <Icon name="retry" />{catalogLoading ? "Checking…" : "Check"}
              </button>
            </div>
          </div>

          {#if catalogLoading && !catalogChecked}
            <div class="aw-empty">Checking GitHub Releases for signed .addon packages…</div>
          {:else}
            <div class="aw-repo-sections" data-addon-catalog-list>
              {#each catalogByRepo as group (group.repo)}
                <div class="aw-repo-group" data-addon-repo-group={group.repo}>
                  <div class="aw-repo-group-head">
                    <b class="mono">{group.repo}</b>
                    <span class="sub2">{group.entries.length} package{group.entries.length === 1 ? "" : "s"}</span>
                  </div>
                  {#if group.error}
                    <Notice tone="err" text={group.error} dismissible={false} />
                  {:else if group.entries.length === 0}
                    <div class="aw-empty">No <code>.addon</code> release assets found in {group.repo}.</div>
                  {:else}
                    <div class="aw-cat-list">
                      {#each group.entries as e (e.key)}
                        <div
                          class="aw-cat-card"
                          class:focus={installModalFocusAddon && e.asset.addon.toLowerCase() === installModalFocusAddon.toLowerCase()}
                          data-addon-remote={e.asset.addon}
                        >
                          <div class="aw-cat-top">
                            <b>{e.asset.addon}</b>
                            <span class="chip neu mono">v{e.asset.version}</span>
                            {#if e.release.tag}
                              <span class="sub2 mono">{e.release.tag}</span>
                            {/if}
                            <span class="sub2 mono">{formatBytes(e.asset.size)}</span>
                            <span class="grow"></span>
                            {#if e.status === "update"}
                              <span class="chip warn" data-addon-remote-status="update">Update available</span>
                            {:else if e.status === "installed"}
                              <span class="chip ok" data-addon-remote-status="installed">Installed</span>
                            {:else}
                              <span class="chip info" data-addon-remote-status="available">Available</span>
                            {/if}
                            <button
                              type="button"
                              class="btn sm {e.status === 'update' || e.status === 'available' ? 'pri' : ''}"
                              data-addon-install-remote={e.asset.addon}
                              disabled={!online || busy !== ""}
                              onclick={() => void installRemote(e.asset)}
                            >
                              {e.status === "update" ? "Update" : e.status === "installed" ? "Reinstall" : "Install"}
                            </button>
                          </div>
                          {#if e.release.notes}
                            <div class="sub2 aw-cat-notes">{e.release.notes.split("\n")[0]}</div>
                          {/if}
                        </div>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
        {:else}
          <div
            class="aw-local-box aw-dropzone"
            class:active={draggingFile}
            role="region"
            aria-label="Local add-on dropzone"
            data-addon-local-pane
            ondragenter={onHtmlDragEnter}
            ondragover={onHtmlDragOver}
            ondragleave={onHtmlDragLeave}
            ondrop={onHtmlDrop}
          >
            <div>
              <b>Drop a .addon file here, or browse disk</b>
              <div class="sub2">Signed <code>.addon</code> bundles are verified against the board's keys and uploaded directly.</div>
            </div>
            <button type="button" class="btn sm pri" data-addon-upload-local disabled={!online || busy !== ""} onclick={install}>
              <Icon name="upload" />Choose .addon File…
            </button>
          </div>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .aw {
    position: relative;
    display: grid;
    grid-template-columns: 260px minmax(0, 1fr);
    gap: 6px;
    min-height: 0;
    height: 100%;
    min-width: 0;
  }
  .aw-drop-overlay {
    position: absolute;
    inset: 4px;
    z-index: 40;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 2px dashed var(--accent);
    border-radius: 8px;
    background: color-mix(in srgb, var(--glass-strong) 92%, transparent);
    backdrop-filter: blur(4px);
    pointer-events: none;
  }
  .aw-drop-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 18px 26px;
    border-radius: 8px;
    background: var(--glass);
    border: 1px solid var(--glass-border-strong);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.24);
    font-size: 13px;
  }
  .aw-dropzone {
    border: 1.5px dashed var(--glass-border-strong);
    transition: border-color 0.14s ease, background 0.14s ease;
  }
  .aw-dropzone.active {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, var(--inset));
  }
  .aw-entry-ph {
    gap: 8px;
  }
  .aw-subtabs {
    margin-left: 4px;
  }
  .aw-head-url {
    max-width: 240px;
    font-size: 11px;
  }
  .aw-manage-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
    padding: 6px 8px;
    border: 1px solid var(--hairline);
    border-radius: 4px;
    background: var(--inset);
  }
  .aw-placement-row {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
  }
  .aw-placement-sel {
    height: 24px;
    font-size: 11px;
    padding: 0 8px;
  }
  .aw-logs-pane {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
    flex: 1 1 0;
    height: 100%;
  }
  .aw-logs-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
  }
  .aw-modal-bg {
    position: fixed;
    inset: 0;
    z-index: 220;
    background: rgba(8, 12, 20, 0.56);
    backdrop-filter: blur(4px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }
  .aw-modal {
    width: min(680px, 100%);
    max-height: min(82vh, 640px);
    background: var(--glass);
    border: 1px solid var(--glass-border-strong);
    border-radius: 8px;
    box-shadow: 0 22px 60px rgba(0, 0, 0, 0.34);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .aw-modal-head {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    background: var(--glass-strong);
    border-bottom: 1px solid var(--glass-border);
  }
  .aw-modal-head h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 700;
  }
  .aw-modal-body {
    padding: 12px;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 180px;
  }
  .aw-repos-bar {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px 10px;
    background: var(--inset);
    border: 1px solid var(--hairline);
    border-radius: 5px;
  }
  .aw-repo-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .aw-repo-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 7px;
    border-radius: 999px;
    background: var(--glass);
    border: 1px solid var(--glass-border-strong);
    font-size: 11px;
    color: var(--fg);
  }
  .aw-repo-rm {
    border: 0;
    background: transparent;
    color: var(--fg-faint);
    cursor: pointer;
    font-size: 13px;
    line-height: 1;
    padding: 0 2px;
  }
  .aw-repo-rm:hover {
    color: var(--err-fg);
  }
  .aw-repo-add-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .aw-repo-sections {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .aw-repo-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .aw-repo-group-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11.5px;
    padding: 0 2px;
  }
  .aw-cat-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .aw-cat-card {
    padding: 8px 10px;
    border: 1px solid var(--hairline);
    border-radius: 4px;
    background: var(--inset);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .aw-cat-card.focus {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .aw-cat-top {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    font-size: 12px;
  }
  .aw-cat-notes {
    font-size: 11px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .aw-local-box {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 14px;
    border: 1px solid var(--hairline);
    border-radius: 5px;
    background: var(--inset);
    font-size: 12px;
  }
  .aw-row-right {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    justify-content: flex-end;
    flex: none;
  }
  .aw-row-upd {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border-radius: 999px;
    border: 1px solid color-mix(in srgb, var(--warn) 55%, transparent);
    background: var(--warn-bg, rgba(245, 158, 11, 0.16));
    color: var(--warn-fg, #b45309);
    cursor: pointer;
    flex: none;
  }
  .aw-row-upd :global(svg) {
    width: 11px;
    height: 11px;
  }
  .aw-row-upd:hover {
    filter: brightness(1.06);
  }
  .aw .panel {
    border-radius: 2px;
  }
  .aw-list,
  .aw-entry {
    min-height: 0;
  }
  .aw-said {
    padding: 0 6px;
  }
  .aw-said:empty {
    display: none;
  }
  .aw-rows {
    overflow: auto;
    min-height: 0;
  }
  .aw-row {
    grid-template-columns: max-content minmax(0, 1fr) max-content;
    column-gap: 8px;
    width: 100%;
    border: 0;
    border-bottom: 1px solid var(--hairline);
    background: transparent;
    color: inherit;
    text-align: left;
    font: inherit;
    cursor: pointer;
  }
  /* The global `.sel` (a select's look) would give the chosen row a select's height, border and padding. */
  .aw .aw-row,
  .aw .aw-row.sel {
    height: auto;
    min-height: 30px;
    padding: 3px 12px;
    border-radius: 0;
    border: 0;
    border-bottom: 1px solid var(--hairline);
    background-clip: padding-box;
  }
  .aw .aw-row:not(.sel) {
    background: transparent;
  }
  .aw-claim-val {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .aw-name {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.25;
  }
  .aw-name .sub2 {
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .aw-name b {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .aw-empty {
    padding: 10px 12px;
    color: var(--fg-faint);
    font-size: 11.5px;
  }
  .aw-actions {
    display: flex;
    gap: 4px;
    align-items: center;
  }
  .aw-confirm {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    font-size: 11px;
    color: var(--err-fg);
  }
  .aw-body {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    overflow: auto;
    min-height: 0;
    flex: 1;
  }
  .aw-body.aw-body-full {
    padding: 6px 8px;
    overflow: hidden;
  }
  .aw-std {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 12px;
    min-width: 0;
  }
  .aw-claims {
    grid-column: span 1;
  }
  .aw-claim {
    grid-template-columns: minmax(0, 1.3fr) 58px minmax(0, 1.1fr) minmax(0, 1.1fr);
    padding: 0 6px;
  }
  .aw-claim > * {
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .aw-camera {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr) minmax(0, 1.2fr);
    padding: 0 6px;
  }
  /* The add-on's name in it may be longer than the column. */
  .aw-camera .btn {
    height: auto;
    min-height: 22px;
    min-width: 0;
    flex-shrink: 1;
    white-space: normal;
    overflow-wrap: anywhere;
    text-align: left;
  }
  .aw-claim-change {
    display: flex;
    align-items: center;
  }
  .aw-settings {
    grid-column: span 2;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 12px;
  }
  .aw-setting {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    flex-wrap: wrap;
  }
  .aw-setting :global(.sc-wrap) {
    flex: 1;
    min-width: 0;
  }
  .aw-lbl {
    width: 130px;
    flex: none;
    color: var(--fg-faint);
    font-size: 11.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .aw-input {
    height: 22px;
    min-width: 0;
    width: 100%;
    max-width: 220px;
    border-radius: 2px;
    font-size: 11.5px;
  }
  .aw-err {
    flex-basis: 100%;
  }
  .aw-logs {
    margin: 0;
    overflow: auto;
    padding: 8px 10px;
    background: var(--inset);
    border: 1px solid var(--hairline);
    border-radius: 2px;
    font-size: 10.5px;
    white-space: pre-wrap;
  }
  .aw-logs.aw-logs-full {
    max-height: none;
    flex: 1 1 0;
    height: 100%;
    min-height: 0;
  }
  .aw-web {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
    flex: 1 1 0;
    height: 100%;
  }
  .aw-about {
    white-space: normal;
  }
  .aw-frame iframe {
    display: block;
    width: 100%;
    height: 100%;
    border: 0;
    opacity: 0;
  }
  .aw-frame iframe.shown {
    opacity: 1;
  }
  .aw-frame {
    flex: 1;
    min-height: 320px;
    border: 1px solid var(--hairline);
    border-radius: 2px;
    background: var(--inset);
  }
  .aw-repo-inp {
    flex: 1;
    min-width: 0;
    height: 24px;
    font-size: 11px;
    padding: 0 7px;
  }
  .grow {
    flex: 1;
  }
  .ell {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
