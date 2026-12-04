// Runtime mode helpers: separates Desktop Tauri mode (with USB boot-ROM flashing, local disk
// imaging, and system tray/window controls) from embedded Web Mode (served directly on :5800).

export const IS_WEB_MODE = import.meta.env.VITE_ATLAS_MODE === "web";

/** Desktop-only capabilities (USB bootloaders, raw disk writes, native pop-out windows). */
export const HAS_DESKTOP_TOOLS = !IS_WEB_MODE;
