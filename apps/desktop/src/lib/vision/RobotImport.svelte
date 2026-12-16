<script lang="ts">
  // A team's robot from its CAD, in three steps: the file is made light (robot_model.import, the converter in
  // its own process, with its progress and a way to stop it); the person says which way is up and forward (a
  // guess first); then which parts are the cameras (named ones offered first, then camera-sized ones), each with
  // a first mount from the part that the person can turn, move, flip or snap to a face they click. A camera's
  // mount can be set on the board's camera (board.camera.mount.set, the rig's own path), and the robot is kept
  // with its cameras (robot_model.import_keep) and drawn wherever Atlas draws the robot.
  import { watchGlContext } from "./glContext";
  import { onDestroy } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import { call } from "../api/client";
  import { logUiError, topic } from "../stores/app.svelte";
  import { syncRigEntryToBoard, upsertRigEntry } from "../stores/rig.svelte";
  import { loadGltfLoader, loadOrbitControls, loadThree } from "../3d/load";
  import type { Mount } from "./calibrationMath";
  import { mountFacing } from "./cadCameras";
  import { lensFromAnswer, viewCone, type Lens } from "./lensModel";
  import {
    AXES,
    GUESS,
    cameraParts,
    flipped,
    frameMatrix,
    mountFromPart,
    perpendicular,
    type Axis,
    type CadPart,
    type Frame,
    type Vec3,
  } from "./robotFrame";

  let {
    boardId = "",
    boardName = "",
    boardCameras = [],
  }: { boardId?: string; boardName?: string; boardCameras?: { camera: string; label: string }[] } = $props();

  type Import = {
    job: number;
    state: "running" | "ready" | "failed" | "cancelled";
    name: string;
    step?: string;
    percent?: number;
    error?: string;
    triangles?: number;
    bytes?: number;
  };
  const STEP_WORDS: Record<string, string> = {
    start: "Starting",
    read: "Reading the file",
    parts: "Reading the parts",
    mesh: "Making the surfaces",
    write: "Writing the model",
    simplify: "Making it light",
  };

  const imp = $derived(topic<Import | null>("robot_import") ?? null);
  let closedJob = $state(0);
  const shown = $derived(imp && imp.job !== closedJob && imp.state !== "cancelled" ? imp : null);

  let step = $state<"frame" | "cameras">("frame");
  let loadedJob = $state(0);
  let glb = $state.raw<ArrayBuffer | null>(null);
  let parts = $state.raw<CadPart[]>([]);
  let up = $state<Axis>(GUESS.up);
  let forward = $state<Axis>(GUESS.forward);
  let selected = $state<number | null>(null);
  type Chosen = { node: number; name: string; mount: Mount; camera: string; sent: string };
  let chosen = $state<Chosen[]>([]);
  let faceFor = $state<number | null>(null);
  let busy = $state(false);
  let note = $state("");

  const robotBox = $derived(parts.find((p) => p.parent === null) ?? null);
  const frame = $derived<Frame | null>(robotBox ? { up, forward, box: { min: robotBox.min, max: robotBox.max } } : null);
  const offered = $derived(cameraParts(parts));
  const sizeMm = $derived.by(() => {
    if (!robotBox) return "";
    const span = (a: Axis) => {
      const k = "xyz".indexOf(a[1]!);
      return Math.round((robotBox.max[k]! - robotBox.min[k]!) * 1000);
    };
    const left = AXES.find((a) => a[1] !== up[1] && a[1] !== forward[1])!;
    return `${span(forward)} × ${span(left)} × ${span(up)} mm`;
  });

  // The converted robot, once per import.
  $effect(() => {
    const now = shown;
    if (!now || now.state !== "ready" || loadedJob === now.job) return;
    loadedJob = now.job;
    step = "frame";
    chosen = [];
    selected = null;
    up = GUESS.up;
    forward = GUESS.forward;
    void call<{ glb_b64: string; parts: CadPart[] }>("robot_model.import_get")
      .then((got) => {
        const bin = atob(got.glb_b64);
        const bytes = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
        parts = got.parts;
        glb = bytes.buffer;
      })
      .catch((e) => (note = words(e)));
  });

  const words = (e: unknown) => (e instanceof Error ? e.message : String(e));

  function setUp(a: Axis) {
    up = a;
    if (forward[1] === a[1]) forward = perpendicular(a)[0]!;
    chosen = [];
  }

  function close() {
    if (shown) closedJob = shown.job;
    glb = null;
    parts = [];
  }

  async function cancel() {
    try {
      await call("robot_model.import_cancel");
    } catch (e) {
      logUiError("robot import", e);
    }
  }

  /** On to the cameras: the camera cases are used at once, each at its first mount, when none is chosen yet. */
  function toCameras() {
    step = "cameras";
    if (chosen.length === 0) for (const o of offered) if (o.why === "case") useAsCamera(o.part.node);
  }

  function useAsCamera(node: number) {
    const part = parts.find((p) => p.node === node);
    if (!part || !frame || chosen.some((c) => c.node === node)) return;
    chosen = [...chosen, { node, name: part.name, mount: mountFromPart(part, frame), camera: "", sent: "" }];
  }

  function setField(i: number, key: keyof Mount, value: number) {
    if (!Number.isFinite(value)) return;
    const v = key === "forward" || key === "left" || key === "up" ? value / 1000 : value;
    chosen = chosen.map((c, at) => (at === i ? { ...c, mount: { ...c.mount, [key]: v }, sent: "" } : c));
  }

  async function setOnBoard(i: number) {
    const c = chosen[i];
    if (!c || !c.camera || !boardId) return;
    busy = true;
    const entry = upsertRigEntry({
      boardId,
      boardName: boardName || boardId,
      cameraId: c.camera,
      label: `${boardName || boardId} · ${c.camera}`,
      kind: "other",
      ...c.mount,
      linked: true,
    });
    const res = await syncRigEntryToBoard(entry);
    busy = false;
    chosen = chosen.map((x, at) => (at === i ? { ...x, sent: res.ok && res.sent ? "set" : res.message } : x));
  }

  async function keep() {
    if (!frame || !shown) return;
    busy = true;
    try {
      await call("robot_model.import_keep", {
        name: shown.name,
        matrix: frameMatrix(frame),
        // The part's node too: the 3D views draw our board in its place and hide it.
        cameras: chosen.map((c) => ({ name: c.name, mount: c.mount, node: c.node })),
      });
      close();
    } catch (e) {
      note = words(e);
    } finally {
      busy = false;
    }
  }

  // ---- The preview: the model in the robot's frame, the picked part boxed, each camera's sight cone. ----
  let hostEl = $state<HTMLDivElement | null>(null);
  let view: {
    place: (m: number[]) => void;
    mark: (node: number | null) => void;
    cones: (list: { mount: Mount; lens: Lens | null }[]) => string;
    dispose: () => void;
  } | null = null;
  let drawn = $state("");

  $effect(() => {
    const host = hostEl;
    const bytes = glb;
    if (!host || !bytes) return;
    let gone = false;
    void (async () => {
      try {
        const THREE = await loadThree();
        const { OrbitControls } = await loadOrbitControls();
        const { GLTFLoader } = await loadGltfLoader();
        const gltf = await new GLTFLoader().parseAsync(bytes.slice(0), "");
        if (gone) return;
        const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
        const glCtx = renderer.getContext();
        const glRenderer = String(glCtx?.getParameter(glCtx.RENDERER) ?? "");
        const isSoftGl = /swiftshader|llvmpipe|software|mesa offscreen/i.test(glRenderer);
        renderer.setPixelRatio(Math.min(devicePixelRatio || 1, isSoftGl ? 1 : 2));
        host.appendChild(renderer.domElement);
        const scene = new THREE.Scene();
        const cam = new THREE.PerspectiveCamera(40, 1, 0.01, 50);
        cam.position.set(1.6, 1.3, 1.6);
        const controls = new OrbitControls(cam, renderer.domElement);
        controls.target.set(0, 0.2, 0);
        scene.add(new THREE.AxesHelper(0.25));
        const grid = new THREE.LineSegments(
          (() => {
            const g = new THREE.BufferGeometry();
            const pts: number[] = [];
            for (let i = -10; i <= 10; i++) {
              pts.push(i * 0.1, 0, -1, i * 0.1, 0, 1, -1, 0, i * 0.1, 1, 0, i * 0.1);
            }
            g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(pts), 3));
            return g;
          })(),
          new THREE.LineBasicMaterial({ color: 0x64748b, transparent: true, opacity: 0.35 }),
        );
        scene.add(grid);
        // The light model has no normals: its loader draws its faces flat, in the CAD's colours.
        const placedGroup = new THREE.Group();
        placedGroup.matrixAutoUpdate = false;
        placedGroup.add(gltf.scene);
        scene.add(placedGroup);
        const nodeOf = new Map<object, number>();
        for (const [obj, at] of gltf.parser.associations) {
          if (at?.nodes !== undefined) nodeOf.set(obj, at.nodes);
        }
        const objOf = new Map<number, InstanceType<typeof THREE.Object3D>>();
        for (const [obj, n] of nodeOf) objOf.set(n, obj as InstanceType<typeof THREE.Object3D>);
        const markGroup = new THREE.Group();
        const coneGroup = new THREE.Group();
        scene.add(markGroup, coneGroup);
        // A soft ambient and two lamps (the studio rig's shadows and ground would hide the floor grid here).
        scene.add(new THREE.AmbientLight(0xffffff, 1.4));
        const lamp = new THREE.DirectionalLight(0xffffff, 2.2);
        lamp.position.set(2, 3, 1.5);
        const fill = new THREE.DirectionalLight(0xffffff, 0.8);
        fill.position.set(-2, 1.5, -2);
        scene.add(lamp, fill);

        let raf = 0;
        let lastRenderMs = 0;
        const minRenderGapMs = isSoftGl ? 60 : 0;
        // Nothing is drawn while the context is lost; once it is back, the view draws again (`glContext.ts`).
        let glLost = false;
        let disposed = false;
        const scheduleRender = () => {
          if (disposed || glLost || document.hidden || raf) return;
          const run = () => {
            raf = 0;
            if (disposed || glLost || document.hidden) return;
            const now = performance.now();
            if (minRenderGapMs > 0 && now - lastRenderMs < minRenderGapMs) {
              raf = requestAnimationFrame(run);
              return;
            }
            lastRenderMs = now;
            renderer.render(scene, cam);
          };
          raf = requestAnimationFrame(run);
        };
        const onVis = () => {
          if (!document.hidden) scheduleRender();
        };
        document.addEventListener("visibilitychange", onVis);
        const resize = () => {
          const w = host.clientWidth || 1;
          const h = host.clientHeight || 1;
          renderer.setSize(w, h, false);
          cam.aspect = w / h;
          cam.updateProjectionMatrix();
          scheduleRender();
        };
        const ro = new ResizeObserver(resize);
        ro.observe(host);
        resize();
        controls.addEventListener("change", scheduleRender);
        const unwatchGl = watchGlContext(renderer.domElement, host, {
          lost: () => (glLost = true),
          restored: () => {
            glLost = false;
            scheduleRender();
          },
        });
        scheduleRender();

        // A click picks a part (its node), or, when a camera is waiting for a face, places it there.
        const ray = new THREE.Raycaster();
        let downAt: [number, number] | null = null;
        const onDown = (e: PointerEvent) => (downAt = [e.clientX, e.clientY]);
        const onUp = (e: PointerEvent) => {
          if (!downAt || Math.hypot(e.clientX - downAt[0], e.clientY - downAt[1]) > 4) return;
          const r = renderer.domElement.getBoundingClientRect();
          ray.setFromCamera(new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1), cam);
          const hit = ray.intersectObject(gltf.scene, true)[0];
          if (!hit) return;
          let o: InstanceType<typeof THREE.Object3D> | null = hit.object;
          while (o && !nodeOf.has(o)) o = o.parent;
          const node = o ? nodeOf.get(o)! : null;
          if (faceFor !== null && hit.face && frame) {
            // The hit in the robot model's frame (glTF: x forward, y up, -z left) is the robot's (forward, left, up).
            const n = hit.face.normal.clone().transformDirection(hit.object.matrixWorld);
            const p = hit.point;
            const robot: Vec3 = [p.x, -p.z, p.y];
            const normal: Vec3 = [n.x, -n.z, n.y];
            const at = faceFor;
            const m = mountFacing(robot, normal);
            chosen = chosen.map((c, i) => (i === at ? { ...c, mount: m, sent: "" } : c));
            faceFor = null;
            return;
          }
          if (node === null) return;
          // A part inside an offered camera picks that camera; any other part is picked itself.
          let pick: number | null = node;
          for (let at: number | null = node; at !== null; at = parts.find((p) => p.node === at)?.parent ?? null) {
            if (offered.some((x) => x.part.node === at)) {
              pick = at;
              break;
            }
          }
          selected = pick;
        };
        renderer.domElement.addEventListener("pointerdown", onDown);
        renderer.domElement.addEventListener("pointerup", onUp);

        view = {
          place: (m) => {
            placedGroup.matrix.fromArray(m);
            placedGroup.updateMatrixWorld(true);
            scheduleRender();
          },
          mark: (node) => {
            markGroup.clear();
            const o = node === null ? undefined : objOf.get(node);
            if (o) {
              const box = new THREE.Box3().setFromObject(o);
              markGroup.add(new THREE.Box3Helper(box, 0xf59e0b));
            }
            scheduleRender();
          },
          cones: (list) => {
            coneGroup.traverse((o) => {
              const m = o as InstanceType<typeof THREE.Mesh>;
              m.geometry?.dispose();
              (m.material as { dispose?: () => void } | undefined)?.dispose?.();
            });
            coneGroup.clear();
            const said: string[] = [];
            list.forEach(({ mount: m, lens }, i) => {
              // The mount as the 3D field draws it (Field3DWorkspace): at (forward, up, -left), turned by turn + 90°
              // about up, then tilted and rolled, so its +z is where the camera looks.
              const at = new THREE.Group();
              at.position.set(m.forward, m.up, -m.left);
              at.rotation.order = "YXZ";
              at.rotation.y = ((m.turn + 90) * Math.PI) / 180;
              at.rotation.x = (-m.tilt * Math.PI) / 180;
              at.rotation.z = (m.roll * Math.PI) / 180;
              if (lens) {
                // The view cone from the board camera's own lens (its calibration, else its nominal lens), as in the
                // 3D field; drawn 0.4 m out, a length to see it by, not a reach.
                const cone = viewCone(lens, 0.4, 12);
                const fan = new THREE.BufferGeometry();
                fan.setAttribute("position", new THREE.BufferAttribute(new Float32Array(cone.fan), 3));
                const lines = new THREE.BufferGeometry();
                lines.setAttribute("position", new THREE.BufferAttribute(new Float32Array(cone.lines), 3));
                at.add(
                  new THREE.Mesh(fan, new THREE.MeshBasicMaterial({ color: 0x06b6d4, transparent: true, opacity: 0.18, side: THREE.DoubleSide, depthWrite: false })),
                  new THREE.LineSegments(lines, new THREE.LineBasicMaterial({ color: 0x06b6d4, transparent: true, opacity: 0.85 })),
                );
                // Its diagonal as drawn: the angle between opposite corners (the apex lines 0 and 2).
                const corner = (k: number) => new THREE.Vector3(cone.lines[k * 6 + 3], cone.lines[k * 6 + 4], cone.lines[k * 6 + 5]);
                const d = (corner(0).angleTo(corner(2)) * 180) / Math.PI;
                said.push(`${i}=${d.toFixed(1)}${lens.nominal ? ":nominal" : ""}`);
              } else {
                // No board camera picked: which way it faces, and no angle guessed.
                at.add(new THREE.ArrowHelper(new THREE.Vector3(0, 0, 1), new THREE.Vector3(), 0.25, 0x06b6d4, 0.06, 0.035));
                said.push(`${i}=facing`);
              }
              coneGroup.add(at);
            });
            scheduleRender();
            return said.join(" ");
          },
          dispose: () => {
            disposed = true;
            document.removeEventListener("visibilitychange", onVis);
            unwatchGl();
            if (raf) cancelAnimationFrame(raf);
            ro.disconnect();
            renderer.domElement.removeEventListener("pointerdown", onDown);
            renderer.domElement.removeEventListener("pointerup", onUp);
            controls.dispose();
            renderer.dispose();
            renderer.domElement.remove();
          },
        };
        drawn = String(loadedJob);
      } catch (e) {
        logUiError("robot import preview", e);
        note = words(e);
      }
    })();
    return () => {
      gone = true;
      view?.dispose();
      view = null;
      drawn = "";
    };
  });

  $effect(() => {
    if (drawn && frame) view?.place(frameMatrix(frame));
  });
  $effect(() => {
    if (drawn) view?.mark(selected);
  });
  // Each picked board camera's lens (`board.calibration.get`: its calibration, else its nominal lens), for its cone.
  let lenses = $state.raw<Record<string, Lens>>({});
  const lensKey = $derived([...new Set(chosen.map((c) => c.camera).filter(Boolean))].sort().join("\n"));
  $effect(() => {
    const bid = boardId;
    const list = lensKey ? lensKey.split("\n") : [];
    if (!bid || list.length === 0) return;
    let alive = true;
    void (async () => {
      const next: Record<string, Lens> = {};
      for (const camera of list) {
        try {
          const lens = lensFromAnswer(await call<unknown>("board.calibration.get", { id: bid, camera, width: 0, height: 0 }));
          if (lens) next[camera] = lens;
        } catch {
          // No calibration and no nominal lens: that camera faces its way, no cone.
        }
      }
      if (alive) lenses = next;
    })();
    return () => {
      alive = false;
    };
  });
  // The cones as drawn, for the page's tests: `index=diagonal°[:nominal]`, or `index=facing` with no lens.
  let drawnCones = $state("");
  $effect(() => {
    if (drawn && view) drawnCones = view.cones(chosen.map((c) => ({ mount: c.mount, lens: (c.camera && lenses[c.camera]) || null })));
  });

  onDestroy(() => view?.dispose());

  const mm = (m: number) => Math.round(m * 10000) / 10;
  const deg = (d: number) => Math.round(d * 10) / 10;
  const FIELDS: { key: keyof Mount; label: string; unit: "mm" | "°" }[] = [
    { key: "forward", label: "Forward", unit: "mm" },
    { key: "left", label: "Left", unit: "mm" },
    { key: "up", label: "Up", unit: "mm" },
    { key: "turn", label: "Turn", unit: "°" },
    { key: "tilt", label: "Tilt", unit: "°" },
    { key: "roll", label: "Roll", unit: "°" },
  ];
</script>

{#if shown}
  <div
    class="ri-bg"
    role="dialog"
    aria-modal="true"
    aria-label="Robot from CAD"
    tabindex="-1"
    data-robot-import-dialog={shown.state}
    onkeydown={(e) => {
      if (e.key === "Escape" && shown.state !== "running") close();
    }}
  >
    <div class="ri">
      <div class="ri-head">
        <h2>Robot from CAD · <span class="mono">{shown.name}</span></h2>
        <div class="ri-steps">
          <span class:on={shown.state === "running"}>1 File</span>
          <span class:on={shown.state === "ready" && step === "frame"}>2 Up &amp; forward</span>
          <span class:on={shown.state === "ready" && step === "cameras"}>3 Cameras</span>
        </div>
        <span class="sp"></span>
        {#if shown.state === "running"}
          <button type="button" class="btn sm" data-import-cancel onclick={cancel}>Cancel</button>
        {:else}
          <button type="button" class="btn sm quiet" data-import-close onclick={close}>Close</button>
        {/if}
      </div>

      {#if shown.state === "running"}
        <div class="ri-run" data-import-progress={shown.percent ?? 0}>
          <b>{STEP_WORDS[shown.step ?? "start"] ?? shown.step}</b>
          <div class="ri-bar"><i style="width:{Math.max(0, Math.min(100, shown.percent ?? 0))}%"></i></div>
          <span class="mono">{shown.percent ?? 0}%</span>
        </div>
      {:else if shown.state === "failed"}
        <div class="ri-run ri-err" data-import-error>{shown.error}</div>
      {:else}
        <div class="ri-body">
          <div class="ri-view" bind:this={hostEl} data-import-drawn={drawn} data-import-cones={drawnCones} data-frame="{up},{forward}" data-selected-part={selected === null ? "" : (parts.find((p) => p.node === selected)?.name ?? "")}></div>
          <div class="ri-side">
            {#if step === "frame"}
              <div class="ri-field">
                <span>Up</span>
                <div class="seg" role="radiogroup" aria-label="Up" data-up-axis>
                  {#each AXES as a (a)}
                    <button type="button" class:on={up === a} data-up={a} onclick={() => setUp(a)}>{a.toUpperCase()}</button>
                  {/each}
                </div>
              </div>
              <div class="ri-field">
                <span>Forward</span>
                <div class="seg" role="radiogroup" aria-label="Forward" data-forward-axis>
                  {#each perpendicular(up) as a (a)}
                    <button type="button" class:on={forward === a} data-forward={a} onclick={() => ((forward = a), (chosen = []))}>{a.toUpperCase()}</button>
                  {/each}
                </div>
              </div>
              <div class="ri-field"><span>Size</span><b class="mono" data-robot-size>{sizeMm}</b></div>
              <span class="sp"></span>
              <button type="button" class="btn pri" data-frame-ok disabled={!frame} onclick={toCameras}>Up and forward are right</button>
            {:else}
              <div class="ri-list" data-camera-parts>
                {#each offered as o (o.part.node)}
                  <button
                    type="button"
                    class="ri-part"
                    class:on={selected === o.part.node}
                    data-camera-part={o.part.name}
                    data-why={o.why}
                    data-used={chosen.some((c) => c.node === o.part.node) ? "1" : "0"}
                    onclick={() => (selected = o.part.node)}
                  >
                    <span>{o.part.name}</span>
                    <span class="faint mono">{chosen.some((c) => c.node === o.part.node) ? "camera" : o.why}</span>
                  </button>
                {:else}
                  <div class="faint">No part is named or sized like a camera: click one in the view.</div>
                {/each}
              </div>
              <button
                type="button"
                class="btn"
                data-use-camera
                disabled={selected === null || chosen.some((c) => c.node === selected)}
                onclick={() => selected !== null && useAsCamera(selected)}
              >
                <Icon name="plus" />Use as camera
              </button>
              {#each chosen as c, i (c.node)}
                <div class="ri-cam" data-chosen-camera={c.name}>
                  <div class="ri-cam-head">
                    <b>{c.name}</b>
                    <span class="sp"></span>
                    <button type="button" class="btn sm" data-flip onclick={() => (chosen = chosen.map((x, at) => (at === i ? { ...x, mount: flipped(x.mount), sent: "" } : x)))}>Flip</button>
                    <button type="button" class="btn sm" class:pri={faceFor === i} data-pick-face onclick={() => (faceFor = faceFor === i ? null : i)}>Snap to face</button>
                    <button type="button" class="btn sm quiet" data-remove-camera aria-label="Remove {c.name}" onclick={() => (chosen = chosen.filter((_, at) => at !== i))}><Icon name="trash" /></button>
                  </div>
                  <div class="ri-nums">
                    {#each FIELDS as f (f.key)}
                      <label>
                        <span>{f.label} ({f.unit})</span>
                        <input
                          type="number"
                          step={f.unit === "mm" ? 1 : 1}
                          data-mount-field={f.key}
                          value={f.unit === "mm" ? mm(c.mount[f.key]) : deg(c.mount[f.key])}
                          onchange={(e) => setField(i, f.key, Number((e.currentTarget as HTMLInputElement).value))}
                        />
                      </label>
                    {/each}
                  </div>
                  {#if boardId && boardCameras.length > 0}
                    <div class="ri-board">
                      <select
                        data-board-camera
                        value={c.camera}
                        onchange={(e) => (chosen = chosen.map((x, at) => (at === i ? { ...x, camera: (e.currentTarget as HTMLSelectElement).value, sent: "" } : x)))}
                      >
                        <option value="">{boardName || boardId}: which camera</option>
                        {#each boardCameras as bc (bc.camera)}
                          <option value={bc.camera}>{bc.label}</option>
                        {/each}
                      </select>
                      <button type="button" class="btn sm" data-set-on-board disabled={!c.camera || busy} onclick={() => setOnBoard(i)}>Set on board</button>
                      {#if c.sent}<span class="mono" data-set-result>{c.sent === "set" ? "set" : c.sent}</span>{/if}
                    </div>
                  {/if}
                </div>
              {/each}
              <span class="sp"></span>
              <div class="ri-foot">
                <button type="button" class="btn" data-frame-back onclick={() => (step = "frame")}>Back</button>
                <button type="button" class="btn pri" data-import-keep disabled={busy} onclick={keep}>Keep robot</button>
              </div>
            {/if}
            {#if note}<div class="ri-err" data-import-note>{note}</div>{/if}
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .ri-bg {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.45);
    display: grid;
    place-items: center;
    z-index: 60;
  }
  .ri {
    width: min(1040px, 94vw);
    height: min(640px, 90vh);
    background: var(--glass);
    border: 1px solid var(--glass-border-strong);
    border-radius: var(--r);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .ri-head {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--glass-border);
  }
  .ri-head h2 {
    font-size: 13px;
    margin: 0;
  }
  .ri-steps {
    display: flex;
    gap: 10px;
    font-size: 11.5px;
    color: var(--fg-faint);
  }
  .ri-steps .on {
    color: var(--fg);
    font-weight: 600;
  }
  .sp {
    flex: 1;
  }
  .ri-run {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 24px;
  }
  .ri-bar {
    flex: 1;
    height: 6px;
    background: var(--glass);
    border-radius: 3px;
    overflow: hidden;
  }
  .ri-bar i {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  .ri-err {
    color: var(--err-fg);
    font-size: 12px;
  }
  .ri-body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 1fr 340px;
  }
  .ri-view {
    position: relative;
    min-height: 0;
    background: var(--glass);
  }
  .ri-view :global(canvas) {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .ri-side {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    border-left: 1px solid var(--glass-border);
    min-height: 0;
    overflow: hidden;
  }
  .ri-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11.5px;
  }
  .ri-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 132px;
    overflow: auto;
  }
  .ri-part {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    padding: 3px 6px;
    border: 1px solid transparent;
    border-radius: var(--r);
    background: transparent;
    color: var(--fg);
    font-size: 11.5px;
    text-align: left;
  }
  .ri-part.on {
    border-color: #f59e0b;
    background: var(--glass-hover);
  }
  .ri-cam {
    border: 1px solid var(--glass-border);
    border-radius: var(--r);
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ri-cam-head {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 11.5px;
  }
  .ri-nums {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 4px;
  }
  .ri-nums label {
    display: flex;
    flex-direction: column;
    font-size: 10.5px;
    color: var(--fg-muted);
  }
  .ri-nums input {
    width: 100%;
    font: inherit;
    font-size: 11.5px;
  }
  .ri-board {
    display: flex;
    gap: 4px;
    align-items: center;
    font-size: 11.5px;
  }
  .ri-board select {
    flex: 1;
    min-width: 0;
  }
  .ri-foot {
    display: flex;
    justify-content: space-between;
  }
</style>
