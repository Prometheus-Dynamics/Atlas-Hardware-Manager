// Where the person is. The route lives in the URL's hash, so Back works and a page can be
// opened directly (including popped-out terminal windows at `#/terminal/<id>`).

import { breadcrumb } from "./app.svelte";

export type PageName =
  | "devices"
  | "dashboard"
  | "dashboard-win"
  | "color"
  | "leds"
  | "docs"
  | "board"
  | "flash"
  | "disk"
  | "systemcore"
  | "logs"
  | "settings"
  | "terminal"
  | "stream";
export type Route = { page: PageName; arg: string; tab: string };

const PAGES: PageName[] = [
  "devices",
  "dashboard",
  "dashboard-win",
  "color",
  "leds",
  "docs",
  "board",
  "flash",
  "disk",
  "systemcore",
  "logs",
  "settings",
  "terminal",
  "stream",
];

function parse(hash: string): Route {
  const clean = hash.replace(/^#/, "");
  const [pathPart = "", queryPart = ""] = clean.split("?");
  const [, page = "", ...rest] = pathPart.split("/");
  const params = new URLSearchParams(queryPart);
  const tab = params.get("tab") ?? "";
  const arg = decodeURIComponent(rest.join("/") || (tab ? "" : queryPart));
  return PAGES.includes(page as PageName)
    ? { page: page as PageName, arg, tab }
    : { page: "devices", arg: "", tab: "" };
}

export const route = $state<Route>(parse(location.hash));

window.addEventListener("hashchange", () => {
  const next = parse(location.hash);
  route.page = next.page;
  route.arg = next.arg;
  route.tab = next.tab;
  breadcrumb(`opened ${next.page}${next.arg ? ` ${next.arg}` : ""}${next.tab ? ` (${next.tab})` : ""}`);
});

export function href(page: PageName, arg = "", tab = ""): string {
  const base = arg ? `#/${page}/${encodeURIComponent(arg)}` : `#/${page}`;
  return tab ? `${base}?tab=${encodeURIComponent(tab)}` : base;
}

export function go(page: PageName, arg = "", tab = "") {
  location.hash = href(page, arg, tab).slice(1);
}

/** Like `go`, in the place of the page shown: Back does not come to it again. */
export function goInPlace(page: PageName, arg = "", tab = "") {
  location.replace(href(page, arg, tab));
}
