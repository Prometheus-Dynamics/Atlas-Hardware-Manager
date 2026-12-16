import { mountPrometheusDocs } from "./main";
import { ONLINE_DOCS_BASE } from "./onlineDocs";

const root = document.getElementById("docs-root");
if (root) {
  const params = new URLSearchParams(location.search);
  const qTheme = params.get("theme");
  let savedTheme: string | null = null;
  try {
    savedTheme = localStorage.getItem("pd-docs-theme");
  } catch {
    // ignore
  }
  const prefersDark =
    typeof window !== "undefined" &&
    window.matchMedia &&
    window.matchMedia("(prefers-color-scheme: dark)").matches;
  const theme: "dark" | "light" =
    qTheme === "light" || qTheme === "dark"
      ? qTheme
      : savedTheme === "light" || savedTheme === "dark"
        ? savedTheme
        : prefersDark
          ? "dark"
          : "light";

  mountPrometheusDocs(root, {
    embed: params.get("embed") === "1",
    theme,
    flameSrc: "./prometheus-flame.png",
    mediaBase: "./media",
    // The site ships its GIFs; the copy inside the app does not, and plays them from the online docs.
    onlineBase: ONLINE_DOCS_BASE,
  });
}
