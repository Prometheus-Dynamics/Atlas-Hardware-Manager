<script lang="ts">
  // Blender Geometry-Nodes-Grade Vision Pipeline Graph Editor:
  // - Infinite Pan & Zoom viewport (drag background / middle-mouse pan, cursor-anchored wheel zoom, Fit-to-View)
  // - Right-click context menu on canvas (searchable categorized Add Node) & on nodes/wires (Duplicate/Bypass/Delete)
  // - ZERO hardcoded toolbar clutter (`+ Eidos Undistort`, `+ Eidos Filter`, `Cancel Wire` removed)
  // - Fixed node geometry + exact socket-anchored Bezier wires inside shared world transform (zero shrink/drift)
  // - Blender-style drag-from-socket live preview wire with compatible-port highlight & Esc/right-click cancel
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import type { BoardDevice } from "../board/types";

  let {
    boardName,
    online = true,
    hardware = [],
  }: {
    boardName: string;
    online?: boolean;
    hardware?: BoardDevice[];
  } = $props();

  type PortType = "frame" | "gray" | "tags" | "pose" | "telemetry";
  type Port = { id: string; label: string; type: PortType };
  type NodeCategory = "Styx Capture" | "Eidos Ops" | "AprilTag & Vision" | "Pose & Output";
  type NodeTemplate = {
    kind: string;
    label: string;
    category: NodeCategory;
    accent: string;
    inputs: Port[];
    outputs: Port[];
    params: Record<string, string | number | boolean>;
  };

  type GraphNode = {
    id: string;
    kind: string;
    label: string;
    category: NodeCategory;
    accent: string;
    x: number;
    y: number;
    bypass: boolean;
    inputs: Port[];
    outputs: Port[];
    params: Record<string, string | number | boolean>;
  };

  type Wire = {
    id: string;
    fromNode: string;
    fromPort: string;
    toNode: string;
    toPort: string;
  };

  // Fixed deterministic node geometry so Bezier endpoints match socket centers 100% at every zoom!
  const NODE_W = 216;
  const HEADER_H = 30;
  const PORT_PAD_TOP = 6;
  const PORT_ROW_H = 26;

  const PORT_COLOR: Record<PortType, string> = {
    frame: "#ef4444",
    gray: "#a1a1aa",
    tags: "#10b981",
    pose: "#f59e0b",
    telemetry: "#c084fc",
  };

  const CATALOG: NodeTemplate[] = [
    {
      kind: "styx.capture",
      label: "Styx Camera Source",
      category: "Styx Capture",
      accent: "#ef4444",
      inputs: [],
      outputs: [{ id: "frame", label: "Frame (NV12)", type: "frame" }],
      params: { sensor: "cam0", resolution: "1280x800", fps: 120, exposure_us: 2400 },
    },
    {
      kind: "eidos.undistort",
      label: "Eidos Undistort",
      category: "Eidos Ops",
      accent: "#fb923c",
      inputs: [{ id: "in", label: "Raw Frame", type: "frame" }],
      outputs: [{ id: "out", label: "Rectified", type: "frame" }],
      params: { calibration: "active", alpha: 0.0, backend: "neon" },
    },
    {
      kind: "eidos.gray",
      label: "Eidos Luma / Grayscale",
      category: "Eidos Ops",
      accent: "#fb923c",
      inputs: [{ id: "in", label: "Frame", type: "frame" }],
      outputs: [{ id: "gray", label: "Luma Y8", type: "gray" }],
      params: { clahe: false, decimate: 1 },
    },
    {
      kind: "eidos.blur",
      label: "Eidos Gaussian Filter",
      category: "Eidos Ops",
      accent: "#fb923c",
      inputs: [{ id: "in", label: "Luma Y8", type: "gray" }],
      outputs: [{ id: "out", label: "Filtered", type: "gray" }],
      params: { kernel: 3, sigma: 0.8 },
    },
    {
      kind: "eidos.apriltag",
      label: "AprilTag Detector",
      category: "AprilTag & Vision",
      accent: "#10b981",
      inputs: [{ id: "gray", label: "Luma Y8", type: "gray" }],
      outputs: [{ id: "tags", label: "Detections", type: "tags" }],
      params: { family: "tag36h11", decimate: 2, threads: 4, refine_edges: true },
    },
    {
      kind: "eidos.tag_filter",
      label: "Tag Ambiguity Filter",
      category: "AprilTag & Vision",
      accent: "#10b981",
      inputs: [{ id: "in", label: "Detections", type: "tags" }],
      outputs: [{ id: "out", label: "Valid Tags", type: "tags" }],
      params: { max_ambiguity: 0.2, min_margin: 35, max_dist_m: 6.5 },
    },
    {
      kind: "daedalus.solvepnp",
      label: "Multi-Tag Pose Solver",
      category: "Pose & Output",
      accent: "#f59e0b",
      inputs: [{ id: "tags", label: "Valid Tags", type: "tags" }],
      outputs: [{ id: "pose", label: "Robot Pose3d", type: "pose" }],
      params: { layout: "2026-field", multi_tag: true, imu_assist: true },
    },
    {
      kind: "orion.publish",
      label: "Orion / NT4 Publisher",
      category: "Pose & Output",
      accent: "#c084fc",
      inputs: [
        { id: "pose", label: "Robot Pose3d", type: "pose" },
        { id: "tags", label: "Detections", type: "tags" },
      ],
      outputs: [],
      params: { topic: "daedalus.pose", nt4_bridge: true, preview_jpeg: true },
    },
  ];

  let nextId = 10;
  let nodes = $state<GraphNode[]>([
    { ...structuredClone(CATALOG[0]!), id: "n1", x: 48, y: 120, bypass: false },
    { ...structuredClone(CATALOG[2]!), id: "n2", x: 316, y: 120, bypass: false },
    { ...structuredClone(CATALOG[4]!), id: "n3", x: 584, y: 120, bypass: false },
    { ...structuredClone(CATALOG[6]!), id: "n4", x: 852, y: 74, bypass: false },
    { ...structuredClone(CATALOG[7]!), id: "n5", x: 1120, y: 120, bypass: false },
  ]);

  let wires = $state<Wire[]>([
    { id: "w1", fromNode: "n1", fromPort: "frame", toNode: "n2", toPort: "in" },
    { id: "w2", fromNode: "n2", fromPort: "gray", toNode: "n3", toPort: "gray" },
    { id: "w3", fromNode: "n3", fromPort: "tags", toNode: "n4", toPort: "tags" },
    { id: "w4", fromNode: "n4", fromPort: "pose", toNode: "n5", toPort: "pose" },
    { id: "w5", fromNode: "n3", fromPort: "tags", toNode: "n5", toPort: "tags" },
  ]);

  let selectedNodeId = $state<string>("n3");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  // Viewport Pan & Zoom
  let viewportEl = $state<HTMLDivElement | null>(null);
  let panX = $state(24);
  let panY = $state(40);
  let zoom = $state(0.92);
  let panning = $state(false);
  let panStart = { mx: 0, my: 0, px: 0, py: 0 };

  // Node dragging
  let draggingNode = $state<{ id: string; startX: number; startY: number; origX: number; origY: number } | null>(null);

  // Blender-style drag-from-socket live wire
  let draftWire = $state<{
    fromNode: string;
    fromPort: string;
    type: PortType;
    curX: number;
    curY: number;
  } | null>(null);

  // Right-click context menu
  type CtxMenu =
    | { kind: "canvas"; screenX: number; screenY: number; worldX: number; worldY: number }
    | { kind: "node"; screenX: number; screenY: number; nodeId: string }
    | { kind: "wire"; screenX: number; screenY: number; wireId: string };
  let ctxMenu = $state<CtxMenu | null>(null);
  let menuSearch = $state("");

  const selectedNode = $derived(nodes.find((n) => n.id === selectedNodeId) ?? null);
  const styxCount = $derived(hardware.filter((d) => d.name.toLowerCase().includes("cam") || d.name.toLowerCase().includes("styx")).length);

  function screenToWorld(clientX: number, clientY: number): { x: number; y: number } {
    const rect = viewportEl?.getBoundingClientRect();
    if (!rect) return { x: 0, y: 0 };
    return {
      x: (clientX - rect.left - panX) / zoom,
      y: (clientY - rect.top - panY) / zoom,
    };
  }

  function portPos(node: GraphNode, portId: string, side: "in" | "out"): { x: number; y: number } {
    const list = side === "in" ? node.inputs : node.outputs;
    const idx = Math.max(0, list.findIndex((p) => p.id === portId));
    return {
      x: side === "in" ? node.x : node.x + NODE_W,
      y: node.y + HEADER_H + PORT_PAD_TOP + idx * PORT_ROW_H + PORT_ROW_H / 2,
    };
  }

  function bezierPath(x1: number, y1: number, x2: number, y2: number): string {
    const dx = Math.max(48, Math.abs(x2 - x1) * 0.52);
    return `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
  }

  function wireGeom(w: Wire): { d: string; color: string } | null {
    const fn = nodes.find((n) => n.id === w.fromNode);
    const tn = nodes.find((n) => n.id === w.toNode);
    if (!fn || !tn) return null;
    const p1 = portPos(fn, w.fromPort, "out");
    const p2 = portPos(tn, w.toPort, "in");
    const port = fn.outputs.find((p) => p.id === w.fromPort);
    return { d: bezierPath(p1.x, p1.y, p2.x, p2.y), color: PORT_COLOR[port?.type ?? "frame"] };
  }

  const draftGeom = $derived.by(() => {
    if (!draftWire) return null;
    const fn = nodes.find((n) => n.id === draftWire!.fromNode);
    if (!fn) return null;
    const p1 = portPos(fn, draftWire.fromPort, "out");
    return { d: bezierPath(p1.x, p1.y, draftWire.curX, draftWire.curY), color: PORT_COLOR[draftWire.type] };
  });

  function onWheel(event: WheelEvent) {
    event.preventDefault();
    const rect = viewportEl?.getBoundingClientRect();
    if (!rect) return;
    const mx = event.clientX - rect.left;
    const my = event.clientY - rect.top;
    const factor = event.deltaY < 0 ? 1.1 : 1 / 1.1;
    const nextZoom = Math.max(0.35, Math.min(2.0, zoom * factor));
    const ratio = nextZoom / zoom;
    panX = mx - (mx - panX) * ratio;
    panY = my - (my - panY) * ratio;
    zoom = nextZoom;
  }

  function onCanvasPointerDown(event: PointerEvent) {
    ctxMenu = null;
    if (event.button === 1 || (event.button === 0 && event.target === viewportEl)) {
      panning = true;
      panStart = { mx: event.clientX, my: event.clientY, px: panX, py: panY };
      (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    }
  }

  function onCanvasPointerMove(event: PointerEvent) {
    if (panning) {
      panX = panStart.px + (event.clientX - panStart.mx);
      panY = panStart.py + (event.clientY - panStart.my);
      return;
    }
    if (draggingNode) {
      const dx = (event.clientX - draggingNode.startX) / zoom;
      const dy = (event.clientY - draggingNode.startY) / zoom;
      const target = nodes.find((n) => n.id === draggingNode!.id);
      if (target) {
        target.x = Math.round(draggingNode.origX + dx);
        target.y = Math.round(draggingNode.origY + dy);
      }
      return;
    }
    if (draftWire) {
      const w = screenToWorld(event.clientX, event.clientY);
      draftWire.curX = w.x;
      draftWire.curY = w.y;
    }
  }

  function onCanvasPointerUp() {
    panning = false;
    draggingNode = null;
    draftWire = null;
  }

  function startNodeDrag(event: PointerEvent, node: GraphNode) {
    if (event.button !== 0) return;
    event.stopPropagation();
    ctxMenu = null;
    selectedNodeId = node.id;
    draggingNode = { id: node.id, startX: event.clientX, startY: event.clientY, origX: node.x, origY: node.y };
  }

  function startWireDrag(event: PointerEvent, node: GraphNode, port: Port) {
    if (event.button !== 0) return;
    event.stopPropagation();
    ctxMenu = null;
    const p = portPos(node, port.id, "out");
    draftWire = { fromNode: node.id, fromPort: port.id, type: port.type, curX: p.x, curY: p.y };
  }

  function completeWireDrop(event: PointerEvent, targetNode: GraphNode, targetPort: Port) {
    event.stopPropagation();
    if (!draftWire) return;
    if (draftWire.fromNode === targetNode.id) {
      draftWire = null;
      return;
    }
    if (draftWire.type !== targetPort.type) {
      notice = { tone: "err", text: `Incompatible socket types: ${draftWire.type} cannot connect to ${targetPort.type}.` };
      draftWire = null;
      return;
    }
    // Replace any existing wire feeding this input socket (standard Blender single-input behavior).
    wires = [
      ...wires.filter((w) => !(w.toNode === targetNode.id && w.toPort === targetPort.id)),
      {
        id: `w${++nextId}`,
        fromNode: draftWire.fromNode,
        fromPort: draftWire.fromPort,
        toNode: targetNode.id,
        toPort: targetPort.id,
      },
    ];
    draftWire = null;
  }

  function openCanvasMenu(event: MouseEvent) {
    event.preventDefault();
    draftWire = null;
    const rect = viewportEl?.getBoundingClientRect();
    if (!rect) return;
    const w = screenToWorld(event.clientX, event.clientY);
    menuSearch = "";
    ctxMenu = {
      kind: "canvas",
      screenX: Math.min(rect.width - 230, Math.max(8, event.clientX - rect.left)),
      screenY: Math.min(rect.height - 260, Math.max(8, event.clientY - rect.top)),
      worldX: Math.round(w.x),
      worldY: Math.round(w.y),
    };
  }

  function openNodeMenu(event: MouseEvent, nodeId: string) {
    event.preventDefault();
    event.stopPropagation();
    draftWire = null;
    selectedNodeId = nodeId;
    const rect = viewportEl?.getBoundingClientRect();
    if (!rect) return;
    ctxMenu = {
      kind: "node",
      screenX: Math.min(rect.width - 180, Math.max(8, event.clientX - rect.left)),
      screenY: Math.min(rect.height - 140, Math.max(8, event.clientY - rect.top)),
      nodeId,
    };
  }

  function openWireMenu(event: MouseEvent, wireId: string) {
    event.preventDefault();
    event.stopPropagation();
    const rect = viewportEl?.getBoundingClientRect();
    if (!rect) return;
    ctxMenu = {
      kind: "wire",
      screenX: Math.min(rect.width - 160, Math.max(8, event.clientX - rect.left)),
      screenY: Math.min(rect.height - 60, Math.max(8, event.clientY - rect.top)),
      wireId,
    };
  }

  function addNode(tpl: NodeTemplate, x: number, y: number) {
    const id = `n${++nextId}`;
    nodes = [...nodes, { ...structuredClone(tpl), id, x, y, bypass: false }];
    selectedNodeId = id;
    ctxMenu = null;
  }

  function duplicateNode(nodeId: string) {
    const src = nodes.find((n) => n.id === nodeId);
    if (!src) return;
    const id = `n${++nextId}`;
    nodes = [...nodes, { ...structuredClone(src), id, x: src.x + 36, y: src.y + 36 }];
    selectedNodeId = id;
    ctxMenu = null;
  }

  function toggleBypass(nodeId: string) {
    const n = nodes.find((x) => x.id === nodeId);
    if (n) n.bypass = !n.bypass;
    ctxMenu = null;
  }

  function disconnectNode(nodeId: string) {
    wires = wires.filter((w) => w.fromNode !== nodeId && w.toNode !== nodeId);
    ctxMenu = null;
  }

  function deleteNode(nodeId: string) {
    nodes = nodes.filter((n) => n.id !== nodeId);
    wires = wires.filter((w) => w.fromNode !== nodeId && w.toNode !== nodeId);
    if (selectedNodeId === nodeId) selectedNodeId = nodes[0]?.id ?? "";
    ctxMenu = null;
  }

  function deleteWire(wireId: string) {
    wires = wires.filter((w) => w.id !== wireId);
    ctxMenu = null;
  }

  function fitToView() {
    if (!viewportEl || nodes.length === 0) return;
    const rect = viewportEl.getBoundingClientRect();
    let minX = Infinity,
      minY = Infinity,
      maxX = -Infinity,
      maxY = -Infinity;
    for (const n of nodes) {
      const h = HEADER_H + PORT_PAD_TOP * 2 + Math.max(n.inputs.length, n.outputs.length, 1) * PORT_ROW_H;
      minX = Math.min(minX, n.x);
      minY = Math.min(minY, n.y);
      maxX = Math.max(maxX, n.x + NODE_W);
      maxY = Math.max(maxY, n.y + h);
    }
    const pad = 48;
    const w = Math.max(100, maxX - minX);
    const h = Math.max(100, maxY - minY);
    const nextZoom = Math.max(0.4, Math.min(1.25, Math.min((rect.width - pad * 2) / w, (rect.height - pad * 2) / h)));
    zoom = nextZoom;
    panX = (rect.width - w * nextZoom) / 2 - minX * nextZoom;
    panY = (rect.height - h * nextZoom) / 2 - minY * nextZoom;
  }

  const filteredCatalog = $derived.by(() => {
    const q = menuSearch.trim().toLowerCase();
    if (!q) return CATALOG;
    return CATALOG.filter(
      (t) => t.label.toLowerCase().includes(q) || t.category.toLowerCase().includes(q) || t.kind.toLowerCase().includes(q),
    );
  });

  function onWindowKeyDown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      draftWire = null;
      ctxMenu = null;
    } else if ((event.key === "Delete" || event.key === "Backspace") && selectedNodeId && document.activeElement?.tagName !== "INPUT") {
      deleteNode(selectedNodeId);
    }
  }
</script>

<svelte:window onkeydown={onWindowKeyDown} />

<div class="pipe-shell" data-workspace="pipelines">
  <!-- Main Infinite Canvas -->
  <section class="panel fill" style="min-height:0;overflow:hidden">
    <div class="ph">
      <h2>Vision Pipeline Graph</h2>
      <span class="chip ok mono">{nodes.length} nodes · {wires.length} links</span>
      {#if styxCount > 0}<span class="chip neu">{styxCount} Styx stream{styxCount === 1 ? "" : "s"}</span>{/if}
      <span class="sp"></span>
      <span class="faint" style="font-size:10.5px">Right-click to add nodes · Drag background to pan · Scroll to zoom</span>
      <span class="chip neu mono">{Math.round(zoom * 100)}%</span>
      <button type="button" class="btn sm quiet" onclick={fitToView}>Fit</button>
      <button
        type="button"
        class="btn sm pri"
        disabled={!online}
        onclick={() => (notice = { tone: "ok", text: `Pipeline graph (${nodes.length} ops, ${wires.length} links) staged for ${boardName}.` })}
      >
        <Icon name="check" />Apply Graph
      </button>
    </div>

    {#if notice}
      <Notice tone={notice.tone} text={notice.text} style="margin:6px 10px 0" ondismiss={() => (notice = null)} />
    {/if}

    <div
      bind:this={viewportEl}
      class="graph-viewport"
      class:panning
      role="application"
      aria-label="Pipeline node graph canvas"
      style="background-position:{panX}px {panY}px; background-size:{24 * zoom}px {24 * zoom}px"
      onwheel={onWheel}
      onpointerdown={onCanvasPointerDown}
      onpointermove={onCanvasPointerMove}
      onpointerup={onCanvasPointerUp}
      oncontextmenu={openCanvasMenu}
    >
      <!-- Shared World Container: Wires & Nodes share the EXACT same pan/zoom coordinate space -->
      <div class="graph-world" style="transform:translate({panX}px, {panY}px) scale({zoom})">
        <svg class="wire-svg" width="1" height="1" overflow="visible">
          {#each wires as wire (wire.id)}
            {@const geom = wireGeom(wire)}
            {#if geom}
              <path
                d={geom.d}
                fill="none"
                stroke={geom.color}
                stroke-width="2.4"
                stroke-linecap="round"
                class="wire-path"
                role="button"
                tabindex="0"
                oncontextmenu={(e) => openWireMenu(e, wire.id)}
              />
            {/if}
          {/each}
          {#if draftGeom}
            <path
              d={draftGeom.d}
              fill="none"
              stroke={draftGeom.color}
              stroke-width="2.4"
              stroke-dasharray="6 4"
              stroke-linecap="round"
              pointer-events="none"
            />
          {/if}
        </svg>

        {#each nodes as node (node.id)}
          <div
            class="gnode"
            class:sel={selectedNodeId === node.id}
            class:bypass={node.bypass}
            data-node={node.id}
            style="left:{node.x}px; top:{node.y}px; width:{NODE_W}px"
            role="group"
            onpointerdown={(e) => startNodeDrag(e, node)}
            oncontextmenu={(e) => openNodeMenu(e, node.id)}
          >
            <div class="gn-head" style="height:{HEADER_H}px; border-left:3px solid {node.accent}">
              <span class="ell"><b>{node.label}</b></span>
              {#if node.bypass}<span class="chip warn" style="font-size:9px;padding:0 4px">muted</span>{/if}
            </div>
            <div class="gn-ports" style="padding:{PORT_PAD_TOP}px 0">
              {#each { length: Math.max(node.inputs.length, node.outputs.length, 1) } as _, rowIdx (rowIdx)}
                {@const inp = node.inputs[rowIdx]}
                {@const outp = node.outputs[rowIdx]}
                {@const compat = Boolean(draftWire && inp && draftWire.type === inp.type && draftWire.fromNode !== node.id)}
                <div class="gn-row" style="height:{PORT_ROW_H}px">
                  {#if inp}
                    <div
                      class="port in"
                      class:compat
                      role="button"
                      tabindex="0"
                      title="Input: {inp.label} ({inp.type})"
                      onpointerup={(e) => completeWireDrop(e, node, inp)}
                    >
                      <span class="sock" style="background:{PORT_COLOR[inp.type]}"></span>
                      <span class="ell">{inp.label}</span>
                    </div>
                  {:else}
                    <div></div>
                  {/if}
                  {#if outp}
                    <div
                      class="port out"
                      role="button"
                      tabindex="0"
                      title="Drag to connect: {outp.label} ({outp.type})"
                      onpointerdown={(e) => startWireDrag(e, node, outp)}
                    >
                      <span class="ell">{outp.label}</span>
                      <span class="sock" style="background:{PORT_COLOR[outp.type]}"></span>
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          </div>
        {/each}
      </div>

      <!-- Right-Click Context Menu -->
      {#if ctxMenu}
        <div
          class="ctx-menu"
          style="left:{ctxMenu.screenX}px; top:{ctxMenu.screenY}px"
          role="menu"
          tabindex="-1"
          onpointerdown={(e) => e.stopPropagation()}
        >
          {#if ctxMenu.kind === "canvas"}
            {@const pos = { x: ctxMenu.worldX, y: ctxMenu.worldY }}
            <div class="ctx-head">Add Node</div>
            <input class="inp" style="height:24px;margin:4px 6px" placeholder="Search Styx / Eidos / Orion…" bind:value={menuSearch} />
            <div class="ctx-list">
              {#each filteredCatalog as tpl (tpl.kind)}
                <button type="button" class="ctx-item" onclick={() => addNode(tpl, pos.x, pos.y)}>
                  <span class="ctx-dot" style="background:{tpl.accent}"></span>
                  <span class="ell">{tpl.label}</span>
                  <span class="faint" style="font-size:9.5px;margin-left:auto">{tpl.category.split(" ")[0]}</span>
                </button>
              {:else}
                <div class="faint" style="padding:8px;font-size:11px">No matching nodes.</div>
              {/each}
            </div>
          {:else if ctxMenu.kind === "node"}
            {@const nid = ctxMenu.nodeId}
            <div class="ctx-head">Node Actions</div>
            <button type="button" class="ctx-item" onclick={() => duplicateNode(nid)}>Duplicate</button>
            <button type="button" class="ctx-item" onclick={() => toggleBypass(nid)}>Toggle Bypass</button>
            <button type="button" class="ctx-item" onclick={() => disconnectNode(nid)}>Disconnect Wires</button>
            <button type="button" class="ctx-item danger-item" onclick={() => deleteNode(nid)}>Delete Node</button>
          {:else}
            {@const wid = ctxMenu.wireId}
            <button type="button" class="ctx-item danger-item" onclick={() => deleteWire(wid)}>Disconnect Wire</button>
          {/if}
        </div>
      {/if}
    </div>
  </section>

  <!-- Right: Clean Node Parameter Inspector -->
  <section class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>Node Inspector</h2>
      {#if selectedNode}<span class="chip neu mono">{selectedNode.kind}</span>{/if}
    </div>
    <div class="pb fill" style="gap:10px;overflow-y:auto">
      {#if selectedNode}
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px">
          <b>{selectedNode.label}</b>
          <div style="display:flex;gap:4px">
            <button type="button" class="btn sm quiet" onclick={() => toggleBypass(selectedNode.id)}>
              {selectedNode.bypass ? "Enable" : "Bypass"}
            </button>
            <button type="button" class="btn sm danger" onclick={() => deleteNode(selectedNode.id)}>
              <Icon name="trash" />
            </button>
          </div>
        </div>

        <div class="param-list">
          {#each Object.entries(selectedNode.params) as [key, val] (key)}
            <label class="param-row">
              <span class="faint mono">{key}</span>
              {#if typeof val === "boolean"}
                <button
                  type="button"
                  class="sw {val ? 'on' : ''}"
                  role="switch"
                  aria-checked={val}
                  aria-label={key}
                  onclick={() => (selectedNode.params[key] = !val)}
                ></button>
              {:else if typeof val === "number"}
                <input
                  type="number"
                  class="inp mono"
                  style="width:110px"
                  value={val}
                  oninput={(e) => (selectedNode.params[key] = Number(e.currentTarget.value))}
                />
              {:else}
                <input
                  type="text"
                  class="inp mono"
                  style="width:140px"
                  value={val}
                  oninput={(e) => (selectedNode.params[key] = e.currentTarget.value)}
                />
              {/if}
            </label>
          {/each}
        </div>
      {:else}
        <div class="empty-box" style="margin:0">
          <div>Select a node to inspect parameters, or right-click the canvas to add a new Styx / Eidos node.</div>
        </div>
      {/if}
    </div>
  </section>
</div>

<style>
  .pipe-shell {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 272px;
    gap: 10px;
  }
  @media (max-width: 960px) {
    .pipe-shell {
      grid-template-columns: 1fr;
    }
  }
  .graph-viewport {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    background-color: var(--inset);
    background-image: radial-gradient(var(--hairline) 1.25px, transparent 1.25px);
    cursor: grab;
    user-select: none;
  }
  .graph-viewport.panning {
    cursor: grabbing;
  }
  .graph-world {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
    will-change: transform;
  }
  .wire-svg {
    position: absolute;
    left: 0;
    top: 0;
    pointer-events: none;
    z-index: 1;
  }
  .wire-path {
    pointer-events: stroke;
    cursor: pointer;
    transition: stroke-width 100ms ease;
  }
  .wire-path:hover {
    stroke-width: 3.8;
  }
  .gnode {
    position: absolute;
    z-index: 2;
    border-radius: 7px;
    border: 1px solid var(--glass-border);
    background: var(--glass-strong);
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.32);
    cursor: move;
    box-sizing: border-box;
  }
  .gnode.sel {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent), 0 8px 22px rgba(0, 0, 0, 0.42);
  }
  .gnode.bypass {
    opacity: 0.55;
  }
  .gn-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 0 10px;
    border-bottom: 1px solid var(--hairline);
    border-radius: 6px 6px 0 0;
    background: var(--glass);
    font-size: 11px;
    box-sizing: border-box;
  }
  .gn-ports {
    display: flex;
    flex-direction: column;
  }
  .gn-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    font-size: 10.5px;
    color: var(--fg-muted);
    position: relative;
  }
  .port {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: crosshair;
    max-width: 50%;
    height: 100%;
  }
  .port.in {
    margin-left: -6px;
    padding-right: 4px;
  }
  .port.out {
    margin-right: -6px;
    margin-left: auto;
    padding-left: 4px;
  }
  .sock {
    width: 11px;
    height: 11px;
    border-radius: 50%;
    border: 2px solid var(--inset);
    flex: none;
    transition: transform 100ms ease, box-shadow 100ms ease;
  }
  .port:hover .sock,
  .port.compat .sock {
    transform: scale(1.3);
    box-shadow: 0 0 0 3px var(--accent-tint);
  }
  .ctx-menu {
    position: absolute;
    z-index: 20;
    width: 224px;
    border-radius: 7px;
    border: 1px solid var(--glass-border);
    background: var(--glass-strong);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.48);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .ctx-head {
    padding: 6px 10px;
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--fg-muted);
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
  }
  .ctx-list {
    max-height: 220px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
  }
  .ctx-item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 10px;
    border: 0;
    background: transparent;
    color: var(--fg);
    font-size: 11.5px;
    text-align: left;
    cursor: pointer;
  }
  .ctx-item:hover {
    background: var(--accent-tint);
    color: var(--accent-text);
  }
  .ctx-item.danger-item:hover {
    color: var(--err-fg);
  }
  .ctx-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex: none;
  }
  .param-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .param-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
  }
</style>
