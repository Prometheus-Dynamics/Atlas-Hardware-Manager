<script lang="ts" module>
  // Crisp 24 px stroke icons for Atlas desktop and web UI.
  export const ICONS = {
    chip: "M7 7h10v10H7z M10 4v3 M14 4v3 M10 17v3 M14 17v3 M4 10h3 M4 14h3 M17 10h3 M17 14h3",
    robot: "M5 8h14v11H5z M12 4v4 M9 13h.01 M15 13h.01 M9 16h6",
    bolt: "M13 3L5 14h6l-1 7 8-11h-6z",
    gear: "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z M12 3v3 M12 18v3 M3 12h3 M18 12h3 M5.6 5.6l2 2 M16.4 16.4l2 2 M5.6 18.4l2-2 M16.4 7.6l2-2",
    locate: "M12 3v3 M12 18v3 M3 12h3 M18 12h3 M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z",
    power: "M12 3v8 M7.5 6.2a7 7 0 1 0 9 0",
    plus: "M12 5v14 M5 12h14",
    pin: "M9 3h6l-1 6 3 3v1H7v-1l3-3z M12 13v8",
    download: "M12 4v11 M8 11l4 4 4-4 M5 20h14",
    folder: "M3 6h6l2 2h10v11H3z",
    file: "M6 3h8l4 4v14H6z M14 3v4h4",
    log: "M6 3h9l3 3v15H6z M9 11h6 M9 15h6",
    retry: "M19 11a7 7 0 1 0-2 5 M19 5v6h-6",
    stop: "M7 7h10v10H7z",
    bundle: "M4 4h16v16H4z M8 9h8 M8 13h8 M8 17h5",
    plug: "M12 3v12 M9 6l3-3 3 3 M7 12h10 M6 16h3v3 M15 16h3v3",
    external: "M14 4h6v6 M10 14L20 4 M20 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h5",
    terminal: "M4 5h16v14H4z M8 10l3 2.5L8 15 M13 15h4",
    cube: "M12 3l8 4.5v9L12 21l-8-4.5v-9z M12 12l8-4.5 M12 12v9 M12 12L4 7.5",
    activity: "M3 12h4l3-7 4 14 3-7h4",
    shield: "M12 3l7 3v6c0 4.5-3 7.5-7 9-4-1.5-7-4.5-7-9V6z",
    check: "M5 13l4 4L19 7",
    camera: "M4 8h3l2-2h6l2 2h3v11H4z M12 11a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
    controller: "M4 7h16v10H4z M8 12h4 M10 10v4 M16 11h.01 M16 13h.01",
    link: "M10 13a5 5 0 0 0 7.5.5l2.5-2.5a5 5 0 0 0-7-7L11.5 5.5 M14 11a5 5 0 0 0-7.5-.5L4 13a5 5 0 0 0 7 7l1.5-1.5",
    lock: "M6 11h12v9H6z M8 11V7a4 4 0 0 1 8 0v4",
    drive: "M4 7h16v10H4z M8 13h.01 M12 13h4",
    x: "M6 6l12 12 M18 6L6 18",
    upload: "M12 15V4 M8 8l4-4 4 4 M5 20h14",
    trash: "M4 7h16 M9 7V4h6v3 M7 7l1 13h8l1-13",
    edit: "M4 20h4l10-10-4-4L4 16z M13 7l4 4",
    folderPlus: "M3 6h6l2 2h10v11H3z M12 11v6 M9 14h6",
    search: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14z M20 20l-4-4",
    play: "M7 5l12 7-12 7z",
    pause: "M7 5h3v14H7z M14 5h3v14h-3z",
    eye: "M2 12s4-6 10-6 10 6 10 6-4 6-10 6S2 12 2 12z M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
    eyeOff: "M3 3l18 18 M10.6 10.6a3 3 0 0 0 4.2 4.2 M9.9 5.2A10 10 0 0 1 22 12s-1.5 2.3-4 4 M6.5 6.5C4 8.2 2 12 2 12s4 6 10 6c1.4 0 2.7-.3 3.9-.8",
    sliders: "M4 6h16 M4 12h16 M4 18h16 M9 4v4 M15 10v4 M8 16v4",
    printer: "M6 9V4h12v5 M6 18H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2 M6 14h12v6H6z",
    star: "M12 3l2.9 5.9 6.5.9-4.7 4.6 1.1 6.5L12 17.8 6.2 20.9l1.1-6.5L2.6 9.8l6.5-.9z",
    maximize: "M4 9V4h5 M15 4h5v5 M20 15v5h-5 M9 20H4v-5",
    minimize: "M9 4v5H4 M15 9V4h5 M15 20v-5h5 M4 15h5v5",
    sun: "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z M12 2v2 M12 20v2 M4.9 4.9l1.4 1.4 M17.7 17.7l1.4 1.4 M2 12h2 M20 12h2 M4.9 19.1l1.4-1.4 M17.7 6.3l1.4-1.4",
    arrowUp: "M12 19V5 M5 12l7-7 7 7",
    grid: "M4 4h7v7H4z M13 4h7v7h-7z M4 13h7v7H4z M13 13h7v7h-7z",
    palette: "M12 3a9 9 0 1 0 0 18h1.5a2.5 2.5 0 0 0 0-5H12a2 2 0 0 1-2-2 2 2 0 0 1 2-2h6a3 3 0 0 0 3-3 9 9 0 0 0-9-6z M7.5 10.5h.01 M10.5 7.5h.01 M14.5 7.5h.01",
  } as const;
  export type IconName = keyof typeof ICONS;
</script>

<script lang="ts">
  let { name, sm = true }: { name: IconName; sm?: boolean } = $props();
</script>

<svg class={sm ? "i sm" : "i"} viewBox="0 0 24 24" aria-hidden="true"><path d={ICONS[name]} /></svg>
