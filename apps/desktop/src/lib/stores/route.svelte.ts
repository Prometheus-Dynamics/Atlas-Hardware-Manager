// Where the person is. The route lives in the URL's hash, so Back works and a page can be
// opened directly (including popped-out terminal windows at `#/terminal/<id>`).

import { breadcrumb } from "./app.svelte";

export type PageName =
  | "devices"
  | "dashboard"
  | "dashboard-win"
  | "color"
  | "virtual"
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
  "virtual",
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

let lastOpened = "";
// Said once per page: the page a start opens on is seen both as the first hash and as its change.
const opened = (r: Route) => {
  const said = `opened ${r.page}${r.arg ? ` ${r.arg}` : ""}${r.tab ? ` (${r.tab})` : ""}`;
  if (said !== lastOpened) breadcrumb(said);
  lastOpened = said;
};
// The page the window opened on (a start with `--open <page>` names it), so the log says where a session began.
if (location.hash) opened(route);

window.addEventListener("hashchange", () => {
  const next = parse(location.hash);
  route.page = next.page;
  route.arg = next.arg;
  route.tab = next.tab;
  opened(next);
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
