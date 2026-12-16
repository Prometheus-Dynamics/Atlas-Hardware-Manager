/**
 * Where the docs' walkthrough GIFs are fetched from when they are not shipped beside the page.
 *
 * The app ships each walkthrough as a small still (`media/posters/<name>.webp`) and plays the GIF from here when it can
 * be reached: the GIFs are 70 MB together, more than the rest of the app. The address is the docs' `public` folder on
 * the repository's `main` branch, served by GitHub as `image/gif` with open CORS; a walkthrough is
 * `<address>/media/<name>.gif`. The app's Settings can point it at any other copy of the docs, or turn it off.
 */
export const ONLINE_DOCS_BASE = "https://raw.githubusercontent.com/Prometheus-Dynamics/Atlas-Hardware-Manager/main/apps/docs/public";
