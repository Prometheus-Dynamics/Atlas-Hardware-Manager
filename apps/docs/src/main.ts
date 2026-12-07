import "./style.css";
import { DOC_PAGES, type DocPage } from "./content";
import { DIAGRAMS } from "./diagrams";

const GROUPS: DocPage["group"][] = ["Platform", "SDK & Vision", "Studios & Telemetry"];

let activePageId = resolveInitialPage();
let activeLang = loadSavedLang();
let searchQuery = "";
let searchOpen = false;
let searchHighlight = 0;

function resolveInitialPage(): string {
  const hash = location.hash.replace(/^#\/?/, "").split("/")[0] || "";
  const match = DOC_PAGES.find((p) => p.id === hash);
  return match ? match.id : DOC_PAGES[0]!.id;
}

function loadSavedLang(): string {
  try {
    return localStorage.getItem("pd-docs-lang") || "Java";
  } catch {
    return "Java";
  }
}

function setTheme(theme: "dark" | "light", persist = true) {
  document.documentElement.setAttribute("data-theme", theme);
  if (persist) {
    try {
      localStorage.setItem("pd-docs-theme", theme);
    } catch {
      // ignore storage restrictions in sandboxed embeds
    }
  }
  const btn = document.getElementById("pd-theme-toggle");
  if (btn) btn.textContent = theme === "dark" ? "Light" : "Dark";
}

function currentTheme(): "dark" | "light" {
  return document.documentElement.getAttribute("data-theme") === "light" ? "light" : "dark";
}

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
          plain.slice(start, start + 115) +
          (plain.length > start + 115 ? "…" : "");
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
  return hits.slice(0, 12);
}

function renderShell() {
  const root = document.getElementById("docs-root")!;
  const isEmbed = document.documentElement.getAttribute("data-embed") === "1";

  root.innerHTML = `
    <header class="pd-header">
      <a class="pd-brand" href="#overview" data-nav-page="overview">
        <span class="pd-mark" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
            <polygon points="12 2 21 7 21 17 12 22 3 17 3 7 12 2"></polygon>
            <polyline points="12 22 12 12"></polyline>
            <polyline points="21 7 12 12 3 7"></polyline>
          </svg>
        </span>
        <span>Prometheus Dynamics</span>
        <span class="pd-badge">Docs</span>
      </a>
      <div class="pd-search-wrap">
        <svg class="pd-search-ico" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <circle cx="11" cy="11" r="7"></circle>
          <path d="M20 20l-4-4"></path>
        </svg>
        <input id="pd-search" class="pd-search-input" type="search" placeholder="Search Atlas, HeliOS, PDLib, Limelight, Stereo…" autocomplete="off" aria-label="Search documentation" />
        <span class="pd-search-kbd">/</span>
        <div id="pd-search-results" class="pd-search-results" hidden></div>
      </div>
      ${
        isEmbed
          ? ""
          : `<button id="pd-theme-toggle" class="pd-theme-btn" type="button" title="Switch color theme">${currentTheme() === "dark" ? "Light" : "Dark"}</button>`
      }
    </header>
    <div class="pd-shell">
      <nav class="pd-sidebar" id="pd-sidebar" aria-label="Documentation chapters"></nav>
      <main class="pd-main" id="pd-main" tabindex="-1"></main>
      <aside class="pd-toc" id="pd-toc" aria-label="On this page"></aside>
    </div>
  `;

  renderSidebar();
  renderArticle();
  bindGlobalEvents();
}

function renderSidebar() {
  const nav = document.getElementById("pd-sidebar");
  if (!nav) return;

  let html = "";
  for (const group of GROUPS) {
    html += `<div class="pd-nav-group">${escapeHtml(group)}</div>`;
    for (const page of DOC_PAGES.filter((p) => p.group === group)) {
      const active = page.id === activePageId ? " active" : "";
      html += `
        <a class="pd-nav-item${active}" href="#${page.id}" data-nav-page="${page.id}">
          <span class="pd-nav-num">${page.num}</span>
          <span>${escapeHtml(page.title)}</span>
        </a>`;
    }
  }
  nav.innerHTML = html;
}

function renderArticle(scrollToSectionId?: string) {
  const main = document.getElementById("pd-main");
  const toc = document.getElementById("pd-toc");
  if (!main || !toc) return;

  const idx = DOC_PAGES.findIndex((p) => p.id === activePageId);
  const page = DOC_PAGES[idx >= 0 ? idx : 0]!;
  const prev = idx > 0 ? DOC_PAGES[idx - 1] : null;
  const next = idx >= 0 && idx < DOC_PAGES.length - 1 ? DOC_PAGES[idx + 1] : null;

  let sectionsHtml = "";
  for (const sec of page.sections) {
    let diagramHtml = "";
    if (sec.diagram) {
      diagramHtml = `
        <figure class="pd-figure">
          ${DIAGRAMS[sec.diagram.id]}
          <figcaption>${escapeHtml(sec.diagram.caption)}</figcaption>
        </figure>`;
    }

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
      <section id="${sec.id}">
        <h2>${escapeHtml(sec.heading)}</h2>
        ${sec.html}
        ${diagramHtml}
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
      <div class="pd-eyebrow">${escapeHtml(page.group)} · ${page.num}</div>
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

  if (scrollToSectionId) {
    const el = document.getElementById(scrollToSectionId);
    if (el) el.scrollIntoView({ behavior: "smooth", block: "start" });
    else main.scrollTop = 0;
  } else {
    main.scrollTop = 0;
  }

  document.title = `${page.title} — Prometheus Dynamics Docs`;
}

function navigateTo(pageId: string, sectionId?: string) {
  if (!DOC_PAGES.some((p) => p.id === pageId)) return;
  const changed = activePageId !== pageId;
  activePageId = pageId;
  const targetHash = sectionId ? `#${pageId}/${sectionId}` : `#${pageId}`;
  if (location.hash !== targetHash) {
    history.replaceState(null, "", targetHash);
  }
  if (changed) {
    renderSidebar();
    renderArticle(sectionId);
  } else if (sectionId) {
    document.getElementById(sectionId)?.scrollIntoView({ behavior: "smooth", block: "start" });
  }
}

function renderSearchDropdown() {
  const box = document.getElementById("pd-search-results");
  if (!box) return;
  if (!searchOpen || !searchQuery.trim()) {
    box.hidden = true;
    box.innerHTML = "";
    return;
  }
  const hits = runSearch(searchQuery);
  box.hidden = false;
  if (hits.length === 0) {
    box.innerHTML = `<div class="pd-search-empty">No docs matched "${escapeHtml(searchQuery)}".</div>`;
    return;
  }
  if (searchHighlight >= hits.length) searchHighlight = 0;
  box.innerHTML = hits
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

function bindGlobalEvents() {
  const root = document.getElementById("docs-root")!;
  const searchInput = document.getElementById("pd-search") as HTMLInputElement | null;

  root.addEventListener("click", async (ev) => {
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
      document.getElementById(id)?.scrollIntoView({ behavior: "smooth", block: "start" });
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

    if (target.id === "pd-theme-toggle") {
      setTheme(currentTheme() === "dark" ? "light" : "dark", true);
    }
  });

  if (searchInput) {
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
  }

  document.addEventListener("click", (e) => {
    const t = e.target as HTMLElement | null;
    if (!t?.closest(".pd-search-wrap")) {
      searchOpen = false;
      renderSearchDropdown();
    }
  });

  window.addEventListener("keydown", (e) => {
    if (e.key === "/" && document.activeElement?.tagName !== "INPUT" && document.activeElement?.tagName !== "TEXTAREA") {
      e.preventDefault();
      searchInput?.focus();
    }
  });

  window.addEventListener("hashchange", () => {
    const clean = location.hash.replace(/^#\/?/, "");
    const [pageId, secId] = clean.split("/");
    if (pageId && DOC_PAGES.some((p) => p.id === pageId)) {
      navigateTo(pageId, secId);
    }
  });

  // Sync theme seamlessly when embedded inside Atlas (`Tools -> Docs`)
  window.addEventListener("message", (ev) => {
    const data = ev.data as { type?: string; theme?: string } | null;
    if (!data || data.type !== "atlas-theme") return;
    if (data.theme === "dark" || data.theme === "light") {
      setTheme(data.theme, false);
    }
  });
}

renderShell();
