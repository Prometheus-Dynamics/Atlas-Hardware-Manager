import "./style.css";
import { DOC_GROUPS, DOC_PAGES } from "./content";
import { VISUALS } from "./visuals";
import { mountWidgets, renderWidgetPlaceholder } from "./interactive";

export type DocsMountOptions = {
  embed?: boolean;
  theme?: "dark" | "light";
  initialPage?: string;
  flameSrc?: string;
};

export type DocsController = {
  setTheme: (theme: "dark" | "light") => void;
  navigateTo: (pageId: string, sectionId?: string) => void;
  destroy: () => void;
};

function escapeHtml(s: string): string {
  return s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function stripTags(html: string): string {
  return html.replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim();
}

type SearchHit = {
  pageId: string;
  sectionId: string;
  pageTitle: string;
  sectionHeading: string;
  snippet: string;
  score: number;
};

function runSearch(raw: string): SearchHit[] {
  const q = raw.trim().toLowerCase();
  if (!q) return [];
  const terms = q.split(/\s+/).filter(Boolean);
  const hits: SearchHit[] = [];

  for (const page of DOC_PAGES) {
    const titleLow = page.title.toLowerCase();
    const kwLow = page.keywords.join(" ").toLowerCase();
    const pageMeta = `${titleLow} ${page.lead.toLowerCase()} ${kwLow}`;
    for (const sec of page.sections) {
      const headLow = sec.heading.toLowerCase();
      const plain = stripTags(sec.html);
      const codeText = (sec.code?.tabs ?? []).map((t) => `${t.label} ${t.code}`).join(" ");
      const hay = `${pageMeta} ${headLow} ${plain.toLowerCase()} ${codeText.toLowerCase()}`;
      if (terms.every((t) => hay.includes(t))) {
        let score = 0;
        for (const t of terms) {
          if (titleLow.includes(t)) score += 50;
          if (headLow.includes(t)) score += 40;
          if (kwLow.includes(t)) score += 20;
          if (plain.toLowerCase().includes(t)) score += 5;
        }
        const idx = plain.toLowerCase().indexOf(terms[0]!);
        const start = idx > 30 ? idx - 30 : 0;
        const snippet =
          (start > 0 ? "…" : "") +
          plain.slice(start, start + 110) +
          (plain.length > start + 110 ? "…" : "");
        hits.push({
          pageId: page.id,
          sectionId: sec.id,
          pageTitle: page.title,
          sectionHeading: sec.heading,
          snippet: snippet || page.lead,
          score,
        });
      }
    }
  }
  hits.sort((a, b) => b.score - a.score);
  return hits.slice(0, 14);
}

function searchBoxHtml(inputId: string, resultsId: string, placeholder: string): string {
  return `
    <svg class="pd-search-ico" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
      <circle cx="11" cy="11" r="7"></circle>
      <path d="M20 20l-4-4"></path>
    </svg>
    <input id="${inputId}" class="pd-search-input" data-docs-search type="search" placeholder="${placeholder}" autocomplete="off" aria-label="Search documentation" />
    <span class="pd-search-kbd">/</span>
    <div id="${resultsId}" class="pd-search-results" data-docs-results hidden></div>`;
}

export function mountPrometheusDocs(root: HTMLElement, opts: DocsMountOptions = {}): DocsController {
  const isEmbed = Boolean(opts.embed);
  const flameSrc = opts.flameSrc ?? "./prometheus-flame.png";

  let theme: "dark" | "light" = opts.theme ?? "dark";
  let activePageId = resolveInitialPage();
  let activeLang = loadSavedLang();
  let searchQuery = "";
  let searchOpen = false;
  let searchHighlight = 0;
  let cleanupWidgets: () => void = () => {};

  root.classList.add("pd-docs-app");
  root.setAttribute("data-docs-theme", theme);
  if (isEmbed) root.setAttribute("data-embed", "1");
  else root.removeAttribute("data-embed");

  function resolveInitialPage(): string {
    if (opts.initialPage && DOC_PAGES.some((p) => p.id === opts.initialPage)) {
      return opts.initialPage;
    }
    if (!isEmbed) {
      const hash = location.hash.replace(/^#\/?/, "").split("/")[0] || "";
      const match = DOC_PAGES.find((p) => p.id === hash);
      if (match) return match.id;
    }
    return DOC_PAGES[0]!.id;
  }

  function loadSavedLang(): string {
    try {
      return localStorage.getItem("pd-docs-lang") || "Java";
    } catch {
      return "Java";
    }
  }

  function applyTheme(next: "dark" | "light", persist = false) {
    theme = next;
    root.setAttribute("data-docs-theme", theme);
    if (!isEmbed) {
      document.documentElement.setAttribute("data-theme", theme);
      if (document.body) {
        document.body.style.background = theme === "light" ? "#f3f5f8" : "#0f1217";
      }
    }
    if (persist) {
      try {
        localStorage.setItem("pd-docs-theme", theme);
      } catch {
        // ignore storage restrictions
      }
    }
    const btn = root.querySelector<HTMLButtonElement>("[data-theme-toggle]");
    if (btn) btn.textContent = theme === "dark" ? "Light" : "Dark";
  }

  root.innerHTML = `
    <header class="pd-header">
      <a class="pd-brand" href="#overview" data-nav-page="overview">
        <img class="pd-flame" src="${escapeHtml(flameSrc)}" alt="" aria-hidden="true" draggable="false" />
        <span>Prometheus Dynamics</span>
        <span class="pd-badge">Docs</span>
      </a>
      <div class="pd-search-wrap">
        ${searchBoxHtml("pd-search", "pd-search-results", "Search Raze, LED codes, PDLib, Limelight, Stereo…")}
      </div>
      <button class="pd-theme-btn" data-theme-toggle type="button" title="Switch color theme">${theme === "dark" ? "Light" : "Dark"}</button>
    </header>
    <div class="pd-shell">
      <div class="pd-rail-col">
        <div class="pd-rail-search">
          ${searchBoxHtml("pd-rail-search-input", "pd-rail-search-results", "Search docs…")}
        </div>
        <nav class="pd-sidebar" data-pd-sidebar aria-label="Documentation chapters"></nav>
      </div>
      <main class="pd-main" data-pd-main tabindex="-1"></main>
      <aside class="pd-toc" data-pd-toc aria-label="On this page"></aside>
    </div>
  `;

  applyTheme(theme, false);

  function renderSidebar() {
    const nav = root.querySelector<HTMLElement>("[data-pd-sidebar]");
    if (!nav) return;

    let html = "";
    for (const group of DOC_GROUPS) {
      html += `<div class="pd-nav-group">${escapeHtml(group)}</div>`;
      for (const page of DOC_PAGES.filter((p) => p.group === group)) {
        const active = page.id === activePageId ? " active" : "";
        html += `
          <a class="pd-nav-item${active}" href="#${page.id}" data-nav-page="${page.id}">
            <span>${escapeHtml(page.title)}</span>
          </a>`;
      }
    }
    nav.innerHTML = html;
  }

  function renderArticle(scrollToSectionId?: string) {
    const main = root.querySelector<HTMLElement>("[data-pd-main]");
    const toc = root.querySelector<HTMLElement>("[data-pd-toc]");
    if (!main || !toc) return;

    cleanupWidgets();
    cleanupWidgets = () => {};

    const idx = DOC_PAGES.findIndex((p) => p.id === activePageId);
    const page = DOC_PAGES[idx >= 0 ? idx : 0]!;
    const prev = idx > 0 ? DOC_PAGES[idx - 1] : null;
    const next = idx >= 0 && idx < DOC_PAGES.length - 1 ? DOC_PAGES[idx + 1] : null;

    let sectionsHtml = "";
    for (const sec of page.sections) {
      const visualHtml = sec.visual
        ? `<figure class="pd-figure">${VISUALS[sec.visual.id]}<figcaption>${escapeHtml(sec.visual.caption)}</figcaption></figure>`
        : "";
      const widgetHtml = sec.widget ? renderWidgetPlaceholder(sec.widget) : "";

      let codeHtml = "";
      if (sec.code && sec.code.tabs.length > 0) {
        const selectedIdx = Math.max(
          0,
          sec.code.tabs.findIndex((t) => t.label === activeLang),
        );
        const selectedTab = sec.code.tabs[selectedIdx]!;
        const tabsMarkup =
          sec.code.tabs.length > 1
            ? `<div class="pd-code-tabs" role="tablist">
                ${sec.code.tabs
                  .map(
                    (t, i) =>
                      `<button type="button" role="tab" class="pd-code-tab${i === selectedIdx ? " active" : ""}" data-code-tab="${i}" data-tab-label="${escapeHtml(t.label)}">${escapeHtml(t.label)}</button>`,
                  )
                  .join("")}
              </div>`
            : `<span class="pd-code-lang">${escapeHtml(sec.code.title || selectedTab.label)}</span>`;

        codeHtml = `
          <div class="pd-code-block" data-code-block>
            <div class="pd-code-head">
              ${tabsMarkup}
              <button type="button" class="pd-copy-btn" data-copy-code>Copy</button>
            </div>
            ${sec.code.tabs
              .map(
                (t, i) =>
                  `<pre data-code-panel="${i}"${i === selectedIdx ? "" : " hidden"}><code>${escapeHtml(t.code)}</code></pre>`,
              )
              .join("")}
          </div>`;
      }

      sectionsHtml += `
        <section data-sec-id="${sec.id}">
          <h2>${escapeHtml(sec.heading)}</h2>
          ${sec.html}
          ${visualHtml}
          ${widgetHtml}
          ${codeHtml}
        </section>`;
    }

    const pagerHtml = `
      <div class="pd-pager">
        ${
          prev
            ? `<a class="pd-pager-btn prev" href="#${prev.id}" data-nav-page="${prev.id}">
                <span class="pd-pager-dir">← Previous</span>
                <span class="pd-pager-title">${escapeHtml(prev.title)}</span>
              </a>`
            : `<div></div>`
        }
        ${
          next
            ? `<a class="pd-pager-btn next" href="#${next.id}" data-nav-page="${next.id}">
                <span class="pd-pager-dir">Next →</span>
                <span class="pd-pager-title">${escapeHtml(next.title)}</span>
              </a>`
            : `<div></div>`
        }
      </div>`;

    main.innerHTML = `
      <article class="pd-article" data-doc-page="${page.id}">
        <div class="pd-eyebrow">${escapeHtml(page.group)}</div>
        <h1>${escapeHtml(page.title)}</h1>
        <p class="pd-lead">${escapeHtml(page.lead)}</p>
        ${sectionsHtml}
        ${pagerHtml}
      </article>`;

    toc.innerHTML = `
      <div class="pd-toc-title">On This Page</div>
      ${page.sections
        .map(
          (sec, i) =>
            `<a class="pd-toc-link${i === 0 ? " active" : ""}" href="#${page.id}/${sec.id}" data-toc-id="${sec.id}">${escapeHtml(sec.heading)}</a>`,
        )
        .join("")}`;

    cleanupWidgets = mountWidgets(main);

    if (scrollToSectionId) {
      const el = main.querySelector<HTMLElement>(`[data-sec-id="${scrollToSectionId}"]`);
      if (el) el.scrollIntoView({ behavior: "smooth", block: "start" });
      else main.scrollTop = 0;
    } else {
      main.scrollTop = 0;
    }

    if (!isEmbed) {
      document.title = `${page.title} — Prometheus Dynamics Docs`;
    }
  }

  function navigateTo(pageId: string, sectionId?: string) {
    if (!DOC_PAGES.some((p) => p.id === pageId)) return;
    const changed = activePageId !== pageId;
    activePageId = pageId;
    if (!isEmbed) {
      const targetHash = sectionId ? `#${pageId}/${sectionId}` : `#${pageId}`;
      if (location.hash !== targetHash) {
        history.replaceState(null, "", targetHash);
      }
    }
    if (changed) {
      renderSidebar();
      renderArticle(sectionId);
    } else if (sectionId) {
      const main = root.querySelector<HTMLElement>("[data-pd-main]");
      main?.querySelector<HTMLElement>(`[data-sec-id="${sectionId}"]`)?.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  }

  function activeSearchBoxes(): { input: HTMLInputElement | null; results: HTMLElement | null } {
    const input = root.querySelector<HTMLInputElement>(isEmbed ? "#pd-rail-search-input" : "#pd-search");
    const results = root.querySelector<HTMLElement>(isEmbed ? "#pd-rail-search-results" : "#pd-search-results");
    return { input, results };
  }

  function renderSearchDropdown() {
    root.querySelectorAll<HTMLElement>("[data-docs-results]").forEach((b) => {
      b.hidden = true;
      b.innerHTML = "";
    });
    const { results } = activeSearchBoxes();
    if (!results || !searchOpen || !searchQuery.trim()) return;

    const hits = runSearch(searchQuery);
    results.hidden = false;
    if (hits.length === 0) {
      results.innerHTML = `<div class="pd-search-empty">No docs matched "${escapeHtml(searchQuery)}".</div>`;
      return;
    }
    if (searchHighlight >= hits.length) searchHighlight = 0;
    results.innerHTML = hits
      .map(
        (h, i) => `
        <button type="button" class="pd-search-hit${i === searchHighlight ? " active" : ""}" data-hit-page="${h.pageId}" data-hit-sec="${h.sectionId}">
          <span class="pd-search-hit-title">
            <span>${escapeHtml(h.sectionHeading)}</span>
            <span class="pd-search-hit-cat">${escapeHtml(h.pageTitle)}</span>
          </span>
          <span class="pd-search-hit-snip">${escapeHtml(h.snippet)}</span>
        </button>`,
      )
      .join("");
  }

  const onRootClick = async (ev: MouseEvent) => {
    const target = ev.target as HTMLElement | null;
    if (!target) return;

    const navEl = target.closest<HTMLElement>("[data-nav-page]");
    if (navEl) {
      ev.preventDefault();
      navigateTo(navEl.dataset.navPage!);
      return;
    }

    const tocEl = target.closest<HTMLElement>("[data-toc-id]");
    if (tocEl) {
      ev.preventDefault();
      const id = tocEl.dataset.tocId!;
      const main = root.querySelector<HTMLElement>("[data-pd-main]");
      main?.querySelector<HTMLElement>(`[data-sec-id="${id}"]`)?.scrollIntoView({ behavior: "smooth", block: "start" });
      root.querySelectorAll(".pd-toc-link").forEach((a) => a.classList.toggle("active", a === tocEl));
      return;
    }

    const hitEl = target.closest<HTMLElement>("[data-hit-page]");
    if (hitEl) {
      ev.preventDefault();
      searchOpen = false;
      renderSearchDropdown();
      navigateTo(hitEl.dataset.hitPage!, hitEl.dataset.hitSec);
      return;
    }

    const tabBtn = target.closest<HTMLButtonElement>("[data-code-tab]");
    if (tabBtn) {
      const idx = tabBtn.dataset.codeTab!;
      const label = tabBtn.dataset.tabLabel || "";
      const block = tabBtn.closest<HTMLElement>("[data-code-block]");
      if (block) {
        block.querySelectorAll<HTMLButtonElement>("[data-code-tab]").forEach((b) => {
          b.classList.toggle("active", b === tabBtn);
        });
        block.querySelectorAll<HTMLElement>("[data-code-panel]").forEach((p) => {
          p.hidden = p.dataset.codePanel !== idx;
        });
      }
      if (label) {
        activeLang = label;
        try {
          localStorage.setItem("pd-docs-lang", label);
        } catch {
          // ignore
        }
      }
      return;
    }

    const copyBtn = target.closest<HTMLButtonElement>("[data-copy-code]");
    if (copyBtn) {
      const block = copyBtn.closest<HTMLElement>("[data-code-block]");
      const visiblePre = block?.querySelector<HTMLElement>("[data-code-panel]:not([hidden])");
      const text = visiblePre?.textContent ?? "";
      try {
        await navigator.clipboard.writeText(text);
        copyBtn.textContent = "Copied";
        setTimeout(() => {
          copyBtn.textContent = "Copy";
        }, 1400);
      } catch {
        copyBtn.textContent = "Copy failed";
        setTimeout(() => {
          copyBtn.textContent = "Copy";
        }, 1400);
      }
      return;
    }

    if (target.closest("[data-theme-toggle]")) {
      applyTheme(theme === "dark" ? "light" : "dark", true);
    }
  };

  root.addEventListener("click", onRootClick);

  root.querySelectorAll<HTMLInputElement>("[data-docs-search]").forEach((searchInput) => {
    searchInput.addEventListener("input", () => {
      searchQuery = searchInput.value;
      searchOpen = true;
      searchHighlight = 0;
      renderSearchDropdown();
    });
    searchInput.addEventListener("focus", () => {
      if (searchQuery.trim()) {
        searchOpen = true;
        renderSearchDropdown();
      }
    });
    searchInput.addEventListener("keydown", (e) => {
      const hits = runSearch(searchQuery);
      if (e.key === "ArrowDown" && hits.length > 0) {
        e.preventDefault();
        searchHighlight = (searchHighlight + 1) % hits.length;
        renderSearchDropdown();
      } else if (e.key === "ArrowUp" && hits.length > 0) {
        e.preventDefault();
        searchHighlight = (searchHighlight - 1 + hits.length) % hits.length;
        renderSearchDropdown();
      } else if (e.key === "Enter" && hits[searchHighlight]) {
        e.preventDefault();
        const chosen = hits[searchHighlight]!;
        searchOpen = false;
        renderSearchDropdown();
        navigateTo(chosen.pageId, chosen.sectionId);
      } else if (e.key === "Escape") {
        searchOpen = false;
        renderSearchDropdown();
        searchInput.blur();
      }
    });
  });

  const onDocClick = (e: MouseEvent) => {
    const t = e.target as HTMLElement | null;
    if (!t?.closest(".pd-search-wrap") && !t?.closest(".pd-rail-search")) {
      searchOpen = false;
      renderSearchDropdown();
    }
  };

  const onWinKeyDown = (e: KeyboardEvent) => {
    if (e.key === "/" && document.activeElement?.tagName !== "INPUT" && document.activeElement?.tagName !== "TEXTAREA") {
      const input = activeSearchBoxes().input;
      if (input) {
        e.preventDefault();
        input.focus();
      }
    }
  };

  const onHashChange = () => {
    if (isEmbed) return;
    const clean = location.hash.replace(/^#\/?/, "");
    const [pageId, secId] = clean.split("/");
    if (pageId && DOC_PAGES.some((p) => p.id === pageId)) {
      navigateTo(pageId, secId);
    }
  };

  const onMessage = (ev: MessageEvent) => {
    const data = ev.data as { type?: string; theme?: string } | null;
    if (!data || data.type !== "atlas-theme") return;
    if (data.theme === "dark" || data.theme === "light") {
      applyTheme(data.theme, false);
    }
  };

  document.addEventListener("click", onDocClick);
  window.addEventListener("keydown", onWinKeyDown);
  if (!isEmbed) {
    window.addEventListener("hashchange", onHashChange);
    window.addEventListener("message", onMessage);
  }

  renderSidebar();
  renderArticle();

  return {
    setTheme(next: "dark" | "light") {
      applyTheme(next, false);
    },
    navigateTo,
    destroy() {
      cleanupWidgets();
      root.removeEventListener("click", onRootClick);
      document.removeEventListener("click", onDocClick);
      window.removeEventListener("keydown", onWinKeyDown);
      if (!isEmbed) {
        window.removeEventListener("hashchange", onHashChange);
        window.removeEventListener("message", onMessage);
      }
      root.innerHTML = "";
    },
  };
}
