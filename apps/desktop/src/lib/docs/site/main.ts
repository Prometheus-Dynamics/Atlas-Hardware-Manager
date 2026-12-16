import "./style.css";
import { DOC_PAGES, DOC_SECTIONS } from "./content";
import { highlightCode } from "./highlight";
import type { DocMediaFigure, DocSectionGroupId } from "./types";
import { VISUALS } from "./visuals";
import { mountWidgets, renderWidgetPlaceholder } from "./interactive";

export type DocsMountOptions = {
  embed?: boolean;
  theme?: "dark" | "light";
  initialPage?: string;
  flameSrc?: string;
  mediaBase?: string;
  /** Where a walkthrough GIF is fetched from when `mediaBase` has none (see `onlineDocs.ts`); empty turns it off. */
  onlineBase?: string;
  /** `false` where `mediaBase` holds the stills but not the GIFs (the app), so no GIF is asked of it. */
  gifsShipped?: boolean;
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
    const pageMeta = `${titleLow} ${page.lead.toLowerCase()} ${kwLow} ${page.subgroup ?? ""}`.toLowerCase();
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
  return hits.slice(0, 16);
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
  const mediaBase = (opts.mediaBase ?? "./media").replace(/\/$/, "");
  const onlineBase = (opts.onlineBase ?? "").trim().replace(/\/$/, "");
  const gifsShipped = opts.gifsShipped ?? true;

  let theme: "dark" | "light" = opts.theme ?? "dark";
  let activePageId = resolveInitialPage();
  let activeLang = loadSavedLang();
  let searchQuery = "";
  let searchOpen = false;
  let searchHighlight = 0;
  let cleanupWidgets: () => void = () => {};

  // Single hierarchical collapsible tree: keep Start + active section expanded initially
  const activeSec = DOC_PAGES.find((p) => p.id === activePageId)?.section ?? "start";
  const openSections = new Set<DocSectionGroupId>(["start", "hardware", activeSec]);
  const collapsedSubgroups = new Set<string>();

  root.classList.add("pd-docs-app");
  root.setAttribute("data-docs-theme", theme);
  if (isEmbed) root.setAttribute("data-embed", "1");
  else root.removeAttribute("data-embed");

  function mediaUrl(file: string): string {
    return `${mediaBase}/${file}`;
  }

  /** The small still shipped for a walkthrough GIF: its last frame, the result it ends on. */
  function posterUrl(file: string): string {
    return `${mediaBase}/posters/${file.replace(/\.gif$/i, ".webp")}`;
  }

  /** Shows a walkthrough's still at once, then plays its GIF from the first place that has it: beside the page (the
   *  web docs), else the online docs. When neither answers, the still stays and the card says it plays online. The
   *  GIF is fetched only once its card is near the view. */
  function startWalkthrough(img: HTMLImageElement, file: string, observer: IntersectionObserver | null) {
    const card = img.closest<HTMLElement>("figure.pd-media-card");
    const zoom = card?.querySelector<HTMLElement>("[data-zoom-src]") ?? null;
    img.src = posterUrl(file);
    card?.setAttribute("data-walkthrough-state", "still");
    const sources = gifsShipped ? [mediaUrl(file)] : [];
    if (onlineBase) sources.push(`${onlineBase}/media/${file}`);
    const load = () => {
      const tryFrom = (i: number) => {
        if (i >= sources.length) {
          card?.setAttribute("data-walkthrough-state", "offline");
          return;
        }
        const probe = new Image();
        probe.onload = () => {
          if (!img.isConnected) return;
          img.src = sources[i]!;
          if (zoom) zoom.dataset.zoomSrc = sources[i]!;
          card?.setAttribute("data-walkthrough-state", "playing");
        };
        probe.onerror = () => tryFrom(i + 1);
        probe.src = sources[i]!;
      };
      tryFrom(0);
    };
    if (observer) {
      (img as HTMLImageElement & { _pdLoad?: () => void })._pdLoad = load;
      observer.observe(img);
    } else {
      load();
    }
  }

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

  function renderCalloutOverlay(fig: DocMediaFigure): string {
    if (!fig.callouts || fig.callouts.length === 0) return "";
    const items = fig.callouts
      .map((c) => {
        const tx = c.x * 10;
        const ty = c.y * 6.25;
        const lx = c.lx * 10;
        const ly = c.ly * 6.25;
        const w = Math.max(88, c.label.length * 7.2 + 20);
        const rx = Math.max(8, Math.min(1000 - w - 8, lx - w / 2));
        const ry = Math.max(8, Math.min(625 - 26, ly - 13));
        const toneCls = c.tone === "ok" ? " pd-co-ok" : c.tone === "warn" ? " pd-co-warn" : "";
        return `
          <g class="pd-co-item${toneCls}">
            <line class="pd-co-line" x1="${tx}" y1="${ty}" x2="${rx + w / 2}" y2="${ry + 13}" />
            <circle class="pd-co-dot" cx="${tx}" cy="${ty}" r="5.5" />
            <rect class="pd-co-pill" x="${rx}" y="${ry}" width="${w}" height="24" rx="2" />
            <text class="pd-co-txt" x="${rx + w / 2}" y="${ry + 15.5}" text-anchor="middle">${escapeHtml(c.label)}</text>
          </g>`;
      })
      .join("");
    return `<svg class="pd-callout-svg" viewBox="0 0 1000 625" preserveAspectRatio="none" aria-hidden="true">${items}</svg>`;
  }

  function renderMediaCards(figures: DocMediaFigure[]): string {
    const single = figures.length === 1 ? " single" : "";
    const isGallery = figures.length > 2 && figures.every((f) => /\.(mp4|webm|gif)$/i.test(f.file));
    return `<div class="pd-media-grid${single}${isGallery ? " walkthrough-grid" : ""}">
      ${figures
        .map((fig) => {
          const isVideo = /\.(mp4|webm)$/i.test(fig.file);
          const isGif = /\.gif$/i.test(fig.file);
          const isWalkthrough = isVideo || isGif;
          const src = escapeHtml(isGif ? posterUrl(fig.file) : mediaUrl(fig.file));
          const badgeText = fig.badge ?? (isVideo ? "Walkthrough · 30 FPS" : isGif ? "Walkthrough · GIF" : "");
          const topBadge = !isWalkthrough && badgeText ? `<span class="pd-media-badge">${escapeHtml(badgeText)}</span>` : "";
          const capBadge =
            isWalkthrough && badgeText
              ? `<span class="pd-gif-cap-badge"><span class="pd-gif-dot" aria-hidden="true"></span>${escapeHtml(badgeText)}</span>`
              : "";
          const overlay = renderCalloutOverlay(fig);
          const zoomLabel = isWalkthrough ? "Expand walkthrough" : "Click to zoom";
          const guideLink = fig.guidePage
            ? `<a class="pd-media-guide-link" href="#${escapeHtml(fig.guidePage)}" data-nav-page="${escapeHtml(fig.guidePage)}">Open guide →</a>`
            : "";
          const mediaEl = isVideo
            ? `<video class="pd-media-video" src="${src}" autoplay loop muted playsinline preload="metadata" aria-label="${escapeHtml(fig.alt)}" data-walkthrough-video></video>`
            : isGif
              ? `<img class="pd-media-img" data-walkthrough="${escapeHtml(fig.file)}" alt="${escapeHtml(fig.alt)}" />`
              : `<img class="pd-media-img" src="${src}" alt="${escapeHtml(fig.alt)}" loading="eager" />`;
          const stillNote = isGif
            ? `<span class="pd-walkthrough-note" data-walkthrough-note>Still image · the walkthrough plays online</span>`
            : "";
          const kindCls = isVideo ? " is-video" : isGif ? " is-gif" : "";
          const kindAttr = isVideo ? "video" : isGif ? "gif" : "img";
          return `<figure class="pd-media-card${kindCls}">
            <button type="button" class="pd-media-btn" data-zoom-src="${src}" data-zoom-cap="${escapeHtml(fig.caption)}" data-zoom-kind="${kindAttr}" aria-label="${zoomLabel}: ${escapeHtml(fig.alt)}">
              ${topBadge}
              ${mediaEl}
              ${stillNote}
              ${overlay}
              <span class="pd-media-zoom">${zoomLabel}</span>
            </button>
            <figcaption class="pd-media-cap${guideLink || capBadge ? " has-guide" : ""}"><span class="pd-media-cap-main">${capBadge}<span>${escapeHtml(fig.caption)}</span></span>${guideLink}</figcaption>
          </figure>`;
        })
        .join("")}
    </div>`;
  }

  root.innerHTML = `
    <header class="pd-header">
      <a class="pd-brand" href="#overview" data-nav-page="overview">
        <img class="pd-flame" src="${escapeHtml(flameSrc)}" alt="" aria-hidden="true" draggable="false" />
        <span>Prometheus Dynamics</span>
        <span class="pd-badge">Docs</span>
      </a>
      <div class="pd-search-wrap">
        ${searchBoxHtml("pd-search", "pd-search-results", "Search Raze, Bootloader, SystemCore, Eidos nodes, PDLib…")}
      </div>
      <button class="pd-theme-btn" data-theme-toggle type="button" title="Switch color theme">${theme === "dark" ? "Light" : "Dark"}</button>
    </header>
    <div class="pd-shell">
      <div class="pd-rail-col">
        <div class="pd-rail-search">
          ${searchBoxHtml("pd-rail-search-input", "pd-rail-search-results", `Search ${DOC_PAGES.length} docs pages…`)}
        </div>
        <nav class="pd-sidebar" data-pd-sidebar aria-label="Documentation tree"></nav>
      </div>
      <main class="pd-main" data-pd-main tabindex="-1"></main>
      <aside class="pd-toc" data-pd-toc aria-label="On this page"></aside>
    </div>
    <div class="pd-lightbox" data-pd-lightbox role="dialog" aria-modal="true" aria-label="Zoomed documentation media" hidden>
      <div class="pd-lightbox-box">
        <div class="pd-lightbox-bar">
          <span data-lb-caption></span>
          <button type="button" class="pd-lightbox-close" data-lb-close>Esc · Close</button>
        </div>
        <img class="pd-lightbox-img" data-lb-img alt="" />
        <video class="pd-lightbox-video" data-lb-video autoplay loop muted playsinline controls hidden></video>
      </div>
    </div>
  `;

  applyTheme(theme, false);

  function renderSidebar() {
    const nav = root.querySelector<HTMLElement>("[data-pd-sidebar]");
    if (!nav) return;

    let html = "";
    for (const sec of DOC_SECTIONS) {
      const pages = DOC_PAGES.filter((p) => p.section === sec.id);
      const isOpen = openSections.has(sec.id);
      const hasActive = pages.some((p) => p.id === activePageId);

      html += `<button type="button" class="pd-sec-hdr${hasActive ? " has-active" : ""}" data-sec-hdr="${sec.id}" aria-expanded="${isOpen}">
        <span>${escapeHtml(sec.label)}</span>
        <span class="pd-sec-meta"><span class="pd-sec-cnt">${pages.length}</span><span class="pd-sub-chev">▸</span></span>
      </button>`;

      if (isOpen) {
        html += `<div class="pd-sec-list">`;
        const topPages = pages.filter((p) => !p.subgroup);
        for (const page of topPages) {
          const active = page.id === activePageId ? " active" : "";
          html += `<a class="pd-nav-item${active}" href="#${page.id}" data-nav-page="${page.id}"><span>${escapeHtml(page.title)}</span></a>`;
        }

        const subgroupOrder: string[] = [];
        for (const page of pages) {
          if (page.subgroup && !subgroupOrder.includes(page.subgroup)) {
            subgroupOrder.push(page.subgroup);
          }
        }
        for (const sg of subgroupOrder) {
          const key = `${sec.id}:${sg}`;
          const sgOpen = !collapsedSubgroups.has(key);
          const subPages = pages.filter((p) => p.subgroup === sg);
          html += `<button type="button" class="pd-sub-hdr" data-sub-hdr="${escapeHtml(key)}" aria-expanded="${sgOpen}">
            <span>${escapeHtml(sg)}</span>
            <span class="pd-sub-chev">▸</span>
          </button>`;
          if (sgOpen) {
            html += `<div class="pd-sub-list">`;
            for (const page of subPages) {
              const active = page.id === activePageId ? " active" : "";
              html += `<a class="pd-nav-item${active}" href="#${page.id}" data-nav-page="${page.id}"><span>${escapeHtml(page.title)}</span></a>`;
            }
            html += `</div>`;
          }
        }
        html += `</div>`;
      }
    }

    nav.innerHTML = html;
  }

  function openLightbox(src: string, caption: string, kind: "img" | "gif" | "video" = "img") {
    const lb = root.querySelector<HTMLElement>("[data-pd-lightbox]");
    const img = root.querySelector<HTMLImageElement>("[data-lb-img]");
    const vid = root.querySelector<HTMLVideoElement>("[data-lb-video]");
    const cap = root.querySelector<HTMLElement>("[data-lb-caption]");
    if (!lb || !img || !vid || !cap) return;
    const isVideo = kind === "video";
    const isGif = kind === "gif";
    lb.classList.toggle("is-video", isVideo);
    lb.classList.toggle("is-gif", isGif);
    if (isVideo) {
      img.hidden = true;
      img.removeAttribute("src");
      vid.hidden = false;
      vid.src = src;
      vid.muted = true;
      vid.currentTime = 0;
      void vid.play().catch(() => {});
    } else {
      vid.pause();
      vid.hidden = true;
      vid.removeAttribute("src");
      img.hidden = false;
      img.src = src;
      img.alt = caption;
    }
    cap.textContent = caption;
    lb.hidden = false;
  }

  function closeLightbox() {
    const lb = root.querySelector<HTMLElement>("[data-pd-lightbox]");
    const vid = root.querySelector<HTMLVideoElement>("[data-lb-video]");
    if (vid) {
      vid.pause();
      vid.removeAttribute("src");
      vid.load();
    }
    if (lb) lb.hidden = true;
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
    const secLabel = DOC_SECTIONS.find((s) => s.id === page.section)?.label ?? page.section;
    const eyebrow = page.subgroup ? `${secLabel} · ${page.subgroup}` : secLabel;

    const heroHtml = page.heroMedia ? renderMediaCards([page.heroMedia]) : "";

    let sectionsHtml = "";
    for (const sec of page.sections) {
      const mediaHtml = sec.media && sec.media.length > 0 ? renderMediaCards(sec.media) : "";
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
                  `<pre data-code-panel="${i}"${i === selectedIdx ? "" : " hidden"}><code data-lang="${escapeHtml(t.lang)}">${highlightCode(t.code, t.lang)}</code></pre>`,
              )
              .join("")}
          </div>`;
      }

      sectionsHtml += `
        <section data-sec-id="${sec.id}">
          <h2>${escapeHtml(sec.heading)}</h2>
          ${sec.html}
          ${mediaHtml}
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
        <div class="pd-eyebrow">${escapeHtml(eyebrow)}</div>
        <h1>${escapeHtml(page.title)}</h1>
        <p class="pd-lead">${escapeHtml(page.lead)}</p>
        ${heroHtml}
        ${sectionsHtml}
        ${pagerHtml}
      </article>`;

    const walkObserver =
      typeof IntersectionObserver !== "undefined"
        ? new IntersectionObserver(
            (entries, obs) => {
              for (const entry of entries) {
                if (!entry.isIntersecting) continue;
                obs.unobserve(entry.target);
                (entry.target as HTMLImageElement & { _pdLoad?: () => void })._pdLoad?.();
              }
            },
            { root: main, rootMargin: "240px 0px" },
          )
        : null;
    main.querySelectorAll<HTMLImageElement | HTMLVideoElement>("img[data-media], video[data-media]").forEach((el) => {
      const file = el.dataset.media!;
      if (el instanceof HTMLImageElement && /\.gif$/i.test(file)) startWalkthrough(el, file, walkObserver);
      else el.src = mediaUrl(file);
    });
    main.querySelectorAll<HTMLImageElement>("img[data-walkthrough]").forEach((img) => {
      startWalkthrough(img, img.dataset.walkthrough!, walkObserver);
    });

    toc.innerHTML = `
      <div class="pd-toc-title">On This Page</div>
      ${page.sections
        .map(
          (sec, i) =>
            `<a class="pd-toc-link${i === 0 ? " active" : ""}" href="#${page.id}/${sec.id}" data-toc-id="${sec.id}">${escapeHtml(sec.heading)}</a>`,
        )
        .join("")}`;

    const stopWidgets = mountWidgets(main);
    const videos = Array.from(main.querySelectorAll<HTMLVideoElement>("video[data-walkthrough-video]"));
    let vidObserver: IntersectionObserver | null = null;
    if (videos.length > 0 && typeof IntersectionObserver !== "undefined") {
      vidObserver = new IntersectionObserver(
        (entries) => {
          for (const entry of entries) {
            const v = entry.target as HTMLVideoElement;
            if (entry.isIntersecting) {
              void v.play().catch(() => {});
            } else {
              v.pause();
            }
          }
        },
        { root: main, rootMargin: "120px 0px", threshold: 0.08 },
      );
      for (const v of videos) vidObserver.observe(v);
    }
    cleanupWidgets = () => {
      walkObserver?.disconnect();
      stopWidgets();
      if (vidObserver) {
        vidObserver.disconnect();
        vidObserver = null;
      }
      for (const v of videos) v.pause();
    };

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
    const page = DOC_PAGES.find((p) => p.id === pageId);
    if (!page) return;
    const changed = activePageId !== pageId;
    activePageId = pageId;
    openSections.add(page.section);
    if (page.subgroup) collapsedSubgroups.delete(`${page.section}:${page.subgroup}`);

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

    const secBtn = target.closest<HTMLElement>("[data-sec-hdr]");
    if (secBtn) {
      const id = secBtn.dataset.secHdr as DocSectionGroupId;
      if (openSections.has(id)) openSections.delete(id);
      else openSections.add(id);
      renderSidebar();
      return;
    }

    const subBtn = target.closest<HTMLElement>("[data-sub-hdr]");
    if (subBtn) {
      const key = subBtn.dataset.subHdr!;
      if (collapsedSubgroups.has(key)) collapsedSubgroups.delete(key);
      else collapsedSubgroups.add(key);
      renderSidebar();
      return;
    }

    const zoomBtn = target.closest<HTMLElement>("[data-zoom-src]");
    if (zoomBtn) {
      const k = (zoomBtn.dataset.zoomKind as "img" | "gif" | "video" | undefined) ?? "img";
      openLightbox(zoomBtn.dataset.zoomSrc!, zoomBtn.dataset.zoomCap ?? "", k);
      return;
    }

    if (target.closest("[data-lb-close]") || target.matches("[data-pd-lightbox]")) {
      closeLightbox();
      return;
    }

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
    if (e.key === "Escape") {
      closeLightbox();
      return;
    }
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
