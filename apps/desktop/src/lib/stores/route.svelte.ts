// Where the person is. The route lives in the URL's hash, so Back works and a page can be
// opened directly (including popped-out terminal windows at `#/terminal/<id>`).

import { breadcrumb } from "./app.svelte";

export type PageName =
  | "devices"
  | "dashboard"
  | "dashboard-win"
  | "color"
  | "board"
  | "flash"
  | "disk"
  | "mcu"
  | "systemcore"
  | "logs"
  | "settings"
  | "terminal"
  | "stream";
export type Route = { page: PageName; arg: string };

const PAGES: PageName[] = [
  "devices",
  "dashboard",
  "dashboard-win",
  "color",
  "board",
  "flash",
  "disk",
  "mcu",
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
  const arg = decodeURIComponent(rest.join("/") || queryPart);
  return PAGES.includes(page as PageName) ? { page: page as PageName, arg } : { page: "devices", arg: "" };
}

export const route = $state<Route>(parse(location.hash));

window.addEventListener("hashchange", () => {
  const next = parse(location.hash);
  route.page = next.page;
  route.arg = next.arg;
  breadcrumb(`opened ${next.page}${next.arg ? ` ${next.arg}` : ""}`);
});

export function href(page: PageName, arg = ""): string {
  return arg ? `#/${page}/${encodeURIComponent(arg)}` : `#/${page}`;
}

export function go(page: PageName, arg = "") {
  location.hash = href(page, arg).slice(1);
}
