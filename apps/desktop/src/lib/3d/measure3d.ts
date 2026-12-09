import type * as THREE_NS from "./three";

export type MeasureSnapKind =
  | "tag"
  | "robot"
  | "camera"
  | "cad"
  | "floor"
  | "cloud"
  | "origin";

/**
 * A 3D anchor in the scene's Three.js world coordinate frame (meters),
 * paired with a concise human label and snap category.
 */
export type MeasureAnchor = {
  x: number;
  y: number;
  z: number;
  label: string;
  kind: MeasureSnapKind;
};

/**
 * Completed 2-point 3D measurement with total Euclidean distance,
 * horizontal (floor-plane) distance, and signed semantic axis deltas.
 */
export type MeasureEntry = {
  id: number;
  a: MeasureAnchor;
  b: MeasureAnchor;
  dist3d: number;
  dist2d: number;
  /** Semantic forward/length delta (m). */
  dx: number;
  /** Semantic lateral delta (m). */
  dy: number;
  /** Semantic vertical/height delta (m). */
  dz: number;
};

export type ProjectedLabel = {
  id: string;
  xPx: number;
  yPx: number;
  text: string;
  sub?: string;
  kind: "locked" | "preview" | "hover";
  snapKind?: MeasureSnapKind;
  visible: boolean;
};

const INCHES_PER_METER = 39.37007874;

export function formatMeters(m: number): string {
  return `${m.toFixed(2)} m`;
}

export function formatInches(m: number): string {
  return `${(m * INCHES_PER_METER).toFixed(1)}"`;
}

export function formatDualDistance(m: number): string {
  return `${formatMeters(m)} · ${formatInches(m)}`;
}

export function formatSignedMeters(v: number): string {
  const s = v >= 0 ? "+" : "";
  return `${s}${v.toFixed(2)} m`;
}

/**
 * Compute distances & semantic deltas between two Three.js world anchors.
 * - `mode === "field"`: Three.js (x, y, z) -> WPILib (X = x, Y = -z, Z = y)
 * - `mode === "optical"`: Three.js (x, y, z) -> Optical (X = x right, Y = y up, Z = -z forward)
 */
export function computeMeasurement(
  id: number,
  a: MeasureAnchor,
  b: MeasureAnchor,
  mode: "field" | "optical",
): MeasureEntry {
  const rawDx = b.x - a.x;
  const rawDy = b.y - a.y;
  const rawDz = b.z - a.z;
  const dist3d = Math.hypot(rawDx, rawDy, rawDz);
  const dist2d = Math.hypot(rawDx, rawDz);
  if (mode === "field") {
    return { id, a, b, dist3d, dist2d, dx: rawDx, dy: -rawDz, dz: rawDy };
  }
  return { id, a, b, dist3d, dist2d, dx: rawDx, dy: rawDy, dz: -rawDz };
}

export function snapColorHex(kind: MeasureSnapKind): number {
  switch (kind) {
    case "tag":
      return 0x10b981; // emerald
    case "robot":
    case "camera":
    case "origin":
      return 0xf43f5e; // rose
    case "cad":
    case "cloud":
      return 0x38bdf8; // sky
    case "floor":
      return 0xf59e0b; // amber
  }
}

export function snapColorCss(kind: MeasureSnapKind): string {
  switch (kind) {
    case "tag":
      return "#10b981";
    case "robot":
    case "camera":
    case "origin":
      return "#f43f5e";
    case "cad":
    case "cloud":
      return "#38bdf8";
    case "floor":
      return "#f59e0b";
  }
}

/**
 * Lightweight Three.js scene overlay that renders:
 * - Hover snap reticle ring (color-coded by snap target)
 * - Live rubber-band 3D ruler line + endpoint pin A while placing point B
 * - Locked 3D rulers with glowing pins and subtle orthogonal horizontal+vertical drop guides
 */
export class MeasureOverlay3D {
  readonly group: InstanceType<typeof THREE_NS.Group>;
  private readonly THREE: typeof THREE_NS;
  private readonly reticleGroup: InstanceType<typeof THREE_NS.Group>;
  private readonly reticleRingMat: InstanceType<typeof THREE_NS.MeshBasicMaterial>;
  private readonly reticleDotMat: InstanceType<typeof THREE_NS.MeshBasicMaterial>;
  private readonly pinGeo: InstanceType<typeof THREE_NS.SphereGeometry>;
  private readonly previewGroup: InstanceType<typeof THREE_NS.Group>;
  private readonly previewPinA: InstanceType<typeof THREE_NS.Mesh>;
  private readonly previewPinAMat: InstanceType<typeof THREE_NS.MeshBasicMaterial>;
  private readonly previewLineGeo: THREE_NS.BufferGeometry;
  private readonly previewLinePos: Float32Array;
  private readonly previewLine: InstanceType<typeof THREE_NS.Line>;
  private readonly previewGuideGeo: THREE_NS.BufferGeometry;
  private readonly previewGuidePos: Float32Array;
  private readonly previewGuide: InstanceType<typeof THREE_NS.Line>;
  private readonly lockedGroup: InstanceType<typeof THREE_NS.Group>;
  private readonly tmpVec: InstanceType<typeof THREE_NS.Vector3>;
  private readonly baseScale: number;

  constructor(THREE: typeof THREE_NS, opts?: { scale?: number }) {
    this.THREE = THREE;
    this.baseScale = opts?.scale ?? 1;
    this.group = new THREE.Group();
    this.group.renderOrder = 990;
    this.tmpVec = new THREE.Vector3();

    this.pinGeo = new THREE.SphereGeometry(0.042 * this.baseScale, 14, 12);

    // Hover snap reticle (billboards toward camera during update)
    this.reticleGroup = new THREE.Group();
    this.reticleGroup.visible = false;
    this.reticleRingMat = new THREE.MeshBasicMaterial({
      color: 0x38bdf8,
      side: THREE.DoubleSide,
      transparent: true,
      opacity: 0.92,
      depthTest: false,
    });
    this.reticleDotMat = new THREE.MeshBasicMaterial({
      color: 0xffffff,
      side: THREE.DoubleSide,
      transparent: true,
      opacity: 0.96,
      depthTest: false,
    });
    const ring = new THREE.Mesh(
      new THREE.RingGeometry(0.055 * this.baseScale, 0.082 * this.baseScale, 28),
      this.reticleRingMat,
    );
    ring.renderOrder = 995;
    const dot = new THREE.Mesh(
      new THREE.SphereGeometry(0.024 * this.baseScale, 10, 8),
      this.reticleDotMat,
    );
    dot.renderOrder = 996;
    this.reticleGroup.add(ring, dot);
    this.group.add(this.reticleGroup);

    // Live rubber-band preview (Anchor A -> hover cursor)
    this.previewGroup = new THREE.Group();
    this.previewGroup.visible = false;
    this.previewPinAMat = new THREE.MeshBasicMaterial({ color: 0x38bdf8, depthTest: false });
    this.previewPinA = new THREE.Mesh(this.pinGeo, this.previewPinAMat);
    this.previewPinA.renderOrder = 994;

    this.previewLinePos = new Float32Array(6);
    this.previewLineGeo = new THREE.BufferGeometry();
    this.previewLineGeo.setAttribute("position", new THREE.BufferAttribute(this.previewLinePos, 3));
    this.previewLine = new THREE.Line(
      this.previewLineGeo,
      new THREE.LineBasicMaterial({ color: 0xfbbf24, transparent: true, opacity: 0.96, depthTest: false }),
    );
    this.previewLine.renderOrder = 993;

    // Subtle orthogonal horizontal + vertical L-guide (A -> (B.x, A.y, B.z) -> B)
    this.previewGuidePos = new Float32Array(9);
    this.previewGuideGeo = new THREE.BufferGeometry();
    this.previewGuideGeo.setAttribute("position", new THREE.BufferAttribute(this.previewGuidePos, 3));
    this.previewGuide = new THREE.Line(
      this.previewGuideGeo,
      new THREE.LineBasicMaterial({ color: 0x94a3b8, transparent: true, opacity: 0.45, depthTest: false }),
    );
    this.previewGuide.renderOrder = 992;

    this.previewGroup.add(this.previewPinA, this.previewLine, this.previewGuide);
    this.group.add(this.previewGroup);

    // Locked measurements container
    this.lockedGroup = new THREE.Group();
    this.group.add(this.lockedGroup);
  }

  /** Rebuild locked 3D ruler meshes whenever the entries list changes. */
  syncLocked(entries: MeasureEntry[]): void {
    this.clearLockedChildren();
    const THREE = this.THREE;
    for (const entry of entries) {
      const { a, b } = entry;
      const pinA = new THREE.Mesh(
        this.pinGeo,
        new THREE.MeshBasicMaterial({ color: snapColorHex(a.kind), depthTest: false }),
      );
      pinA.position.set(a.x, a.y, a.z);
      pinA.renderOrder = 994;

      const pinB = new THREE.Mesh(
        this.pinGeo,
        new THREE.MeshBasicMaterial({ color: snapColorHex(b.kind), depthTest: false }),
      );
      pinB.position.set(b.x, b.y, b.z);
      pinB.renderOrder = 994;

      const lineGeo = new THREE.BufferGeometry();
      lineGeo.setAttribute(
        "position",
        new THREE.BufferAttribute(new Float32Array([a.x, a.y, a.z, b.x, b.y, b.z]), 3),
      );
      const line = new THREE.Line(
        lineGeo,
        new THREE.LineBasicMaterial({ color: 0x38bdf8, transparent: true, opacity: 0.96, depthTest: false }),
      );
      line.renderOrder = 993;

      // Subtle orthogonal drop-line guide (horizontal leg + vertical ΔZ leg)
      const guideGeo = new THREE.BufferGeometry();
      guideGeo.setAttribute(
        "position",
        new THREE.BufferAttribute(
          new Float32Array([
            a.x, a.y, a.z,
            b.x, a.y, b.z,
            b.x, b.y, b.z,
          ]),
          3,
        ),
      );
      const guide = new THREE.Line(
        guideGeo,
        new THREE.LineBasicMaterial({ color: 0x94a3b8, transparent: true, opacity: 0.42, depthTest: false }),
      );
      guide.renderOrder = 991;

      this.lockedGroup.add(pinA, pinB, line, guide);
    }
  }

  /** Update hover reticle & rubber-band preview each frame (zero allocations). */
  updateFrame(
    camera: InstanceType<typeof THREE_NS.PerspectiveCamera>,
    active: boolean,
    pendingA: MeasureAnchor | null,
    hover: MeasureAnchor | null,
  ): void {
    // Billboard reticle + scale pins subtly with camera distance so rulers stay legible from overview or close-up
    if (active && hover) {
      this.reticleGroup.visible = true;
      this.reticleGroup.position.set(hover.x, hover.y, hover.z);
      this.reticleGroup.quaternion.copy(camera.quaternion);
      const camDist = camera.position.distanceTo(this.reticleGroup.position);
      const s = Math.max(0.55, Math.min(2.6, camDist * 0.22));
      this.reticleGroup.scale.setScalar(s);
      this.reticleRingMat.color.setHex(snapColorHex(hover.kind));
    } else {
      this.reticleGroup.visible = false;
    }

    if (active && pendingA) {
      this.previewGroup.visible = true;
      this.previewPinA.position.set(pendingA.x, pendingA.y, pendingA.z);
      this.previewPinAMat.color.setHex(snapColorHex(pendingA.kind));
      const pDist = camera.position.distanceTo(this.previewPinA.position);
      this.previewPinA.scale.setScalar(Math.max(0.55, Math.min(2.4, pDist * 0.2)));

      if (hover) {
        this.previewLine.visible = true;
        this.previewGuide.visible = true;
        this.previewLinePos[0] = pendingA.x;
        this.previewLinePos[1] = pendingA.y;
        this.previewLinePos[2] = pendingA.z;
        this.previewLinePos[3] = hover.x;
        this.previewLinePos[4] = hover.y;
        this.previewLinePos[5] = hover.z;
        (this.previewLineGeo.attributes.position as InstanceType<typeof THREE_NS.BufferAttribute>).needsUpdate = true;

        this.previewGuidePos[0] = pendingA.x;
        this.previewGuidePos[1] = pendingA.y;
        this.previewGuidePos[2] = pendingA.z;
        this.previewGuidePos[3] = hover.x;
        this.previewGuidePos[4] = pendingA.y;
        this.previewGuidePos[5] = hover.z;
        this.previewGuidePos[6] = hover.x;
        this.previewGuidePos[7] = hover.y;
        this.previewGuidePos[8] = hover.z;
        (this.previewGuideGeo.attributes.position as InstanceType<typeof THREE_NS.BufferAttribute>).needsUpdate = true;
      } else {
        this.previewLine.visible = false;
        this.previewGuide.visible = false;
      }
    } else {
      this.previewGroup.visible = false;
    }

    // Distance-compensate locked endpoint pin spheres
    for (const child of this.lockedGroup.children) {
      if ((child as InstanceType<typeof THREE_NS.Mesh>).isMesh) {
        const d = camera.position.distanceTo(child.position);
        child.scale.setScalar(Math.max(0.55, Math.min(2.4, d * 0.2)));
      }
    }
  }

  /** Project locked + preview + hover 3D anchors into crisp screen-space pill positions. */
  projectLabels(
    camera: InstanceType<typeof THREE_NS.PerspectiveCamera>,
    width: number,
    height: number,
    entries: MeasureEntry[],
    active: boolean,
    pendingA: MeasureAnchor | null,
    hover: MeasureAnchor | null,
  ): ProjectedLabel[] {
    if (width <= 0 || height <= 0) return [];
    const out: ProjectedLabel[] = [];
    const proj = (x: number, y: number, z: number) => {
      this.tmpVec.set(x, y, z).project(camera);
      const visible =
        this.tmpVec.z >= -1 &&
        this.tmpVec.z <= 1 &&
        this.tmpVec.x >= -1.05 &&
        this.tmpVec.x <= 1.05 &&
        this.tmpVec.y >= -1.05 &&
        this.tmpVec.y <= 1.05;
      return {
        xPx: (this.tmpVec.x * 0.5 + 0.5) * width,
        yPx: (-this.tmpVec.y * 0.5 + 0.5) * height,
        visible,
      };
    };

    for (const entry of entries) {
      const mx = (entry.a.x + entry.b.x) * 0.5;
      const my = (entry.a.y + entry.b.y) * 0.5;
      const mz = (entry.a.z + entry.b.z) * 0.5;
      const p = proj(mx, my, mz);
      if (p.visible) {
        out.push({
          id: `m-${entry.id}`,
          xPx: p.xPx,
          yPx: p.yPx,
          text: `${formatMeters(entry.dist3d)} (${formatInches(entry.dist3d)})`,
          sub: `${entry.a.label} → ${entry.b.label}`,
          kind: "locked",
          visible: true,
        });
      }
    }

    if (active && pendingA && hover) {
      const d = Math.hypot(hover.x - pendingA.x, hover.y - pendingA.y, hover.z - pendingA.z);
      const p = proj(
        (pendingA.x + hover.x) * 0.5,
        (pendingA.y + hover.y) * 0.5,
        (pendingA.z + hover.z) * 0.5,
      );
      if (p.visible) {
        out.push({
          id: "m-preview",
          xPx: p.xPx,
          yPx: p.yPx,
          text: `${formatMeters(d)} · ${formatInches(d)}`,
          sub: `${pendingA.label} → ${hover.label}`,
          kind: "preview",
          visible: true,
        });
      }
    }

    if (active && hover) {
      const p = proj(hover.x, hover.y, hover.z);
      if (p.visible) {
        out.push({
          id: "m-hover",
          xPx: p.xPx,
          yPx: p.yPx - 22,
          text: hover.label,
          kind: "hover",
          snapKind: hover.kind,
          visible: true,
        });
      }
    }

    return out;
  }

  private clearLockedChildren(): void {
    while (this.lockedGroup.children.length > 0) {
      const c = this.lockedGroup.children[0]!;
      this.lockedGroup.remove(c);
      const mesh = c as InstanceType<typeof THREE_NS.Mesh>;
      if (mesh.geometry && mesh.geometry !== this.pinGeo) {
        mesh.geometry.dispose();
      }
      const mat = mesh.material as InstanceType<typeof THREE_NS.Material> | undefined;
      mat?.dispose();
    }
  }

  dispose(): void {
    this.clearLockedChildren();
    this.pinGeo.dispose();
    this.reticleRingMat.dispose();
    this.reticleDotMat.dispose();
    this.previewPinAMat.dispose();
    this.previewLineGeo.dispose();
    (this.previewLine.material as InstanceType<typeof THREE_NS.Material>).dispose();
    this.previewGuideGeo.dispose();
    (this.previewGuide.material as InstanceType<typeof THREE_NS.Material>).dispose();
    for (const c of this.reticleGroup.children) {
      (c as InstanceType<typeof THREE_NS.Mesh>).geometry?.dispose();
    }
  }
}
