// Persisted collapsible main sidebar state (`50px` icon-only rail when collapsed).
const KEY = "atlas:sidebar-collapsed";

function loadInitial(): boolean {
  try {
    return typeof localStorage !== "undefined" && localStorage.getItem(KEY) === "1";
  } catch {
    return false;
  }
}

export const sidebarState = $state({
  collapsed: loadInitial(),
});

export function toggleSidebar() {
  sidebarState.collapsed = !sidebarState.collapsed;
  try {
    localStorage.setItem(KEY, sidebarState.collapsed ? "1" : "0");
  } catch {
    // ignore storage limits
  }
}
