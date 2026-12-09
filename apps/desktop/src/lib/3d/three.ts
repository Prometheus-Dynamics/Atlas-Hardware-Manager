// The part of three.js the 3D views use, by name. The views load this module (load.ts), not "three" itself:
// loading the whole library as one object keeps every export in the build, used or not, and the web build is
// also stored in a board's flash. A name a view uses and this list lacks is a type error at `THREE.<name>`
// (svelte-check), so the list cannot fall behind unseen. The studio scene and three's own controls and loader
// import what they need from "three" directly.
export {
  ArrowHelper, AxesHelper, BoxGeometry, BufferAttribute, BufferGeometry, CanvasTexture, Color, ConeGeometry,
  CylinderGeometry, DoubleSide, EdgesGeometry, ExtrudeGeometry, Group, InstancedMesh, Line, LineBasicMaterial,
  LineSegments, Material, Matrix4, Mesh, MeshBasicMaterial, MeshPhysicalMaterial, MeshStandardMaterial, NearestFilter,
  Object3D, PerspectiveCamera, PlaneGeometry, Points, PointsMaterial, Quaternion, Raycaster, RepeatWrapping,
  RingGeometry, SRGBColorSpace, Scene, Shape, SphereGeometry, Sprite, SpriteMaterial, TextureLoader, TorusGeometry,
  Vector2, Vector3, WebGLRenderer,
} from "three";
