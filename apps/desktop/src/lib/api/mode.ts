// Runtime mode helpers: separates Desktop Tauri mode (with USB boot-ROM flashing, local disk
// imaging, and system tray/window controls) from embedded Web Mode (served directly on :5800).

// The click tests run the one built UI as a board's page (`__ATLAS_WEB__`).
export const IS_WEB_MODE =
  (typeof import.meta.env !== "undefined" && import.meta.env.VITE_ATLAS_MODE === "web") ||
  "__ATLAS_WEB__" in globalThis;

/** Desktop-only capabilities (USB bootloaders, raw disk writes, native pop-out windows). */
export const HAS_DESKTOP_TOOLS = !IS_WEB_MODE;
