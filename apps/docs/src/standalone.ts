import { mountPrometheusDocs } from "./main";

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
  });
}
