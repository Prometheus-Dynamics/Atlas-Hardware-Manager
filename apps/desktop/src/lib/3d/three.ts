// The part of three.js the 3D views use, by name. The views load this module (load.ts), not "three" itself:
// loading the whole library as one object keeps every export in the build, used or not, and the web build is
// also stored in a board's flash. A name a view uses and this list lacks is a type error at `THREE.<name>`
// (svelte-check), so the list cannot fall behind unseen. The studio scene and three's own controls and loader
// import what they need from "three" directly.
export {
  AmbientLight, ArrowHelper, AxesHelper, Box3, Box3Helper, BoxGeometry, BufferAttribute, BufferGeometry, CanvasTexture, ClampToEdgeWrapping, Color, ConeGeometry,
  CylinderGeometry, DirectionalLight, DoubleSide, EdgesGeometry, Euler, FogExp2, GridHelper, Group, HemisphereLight, InstancedMesh, Line, LineBasicMaterial, LineSegments, LinearFilter, Material,
  LineLoop, Matrix4, Mesh, MeshBasicMaterial, MeshPhysicalMaterial, MeshStandardMaterial, NearestFilter, Object3D, OrthographicCamera,
  PerspectiveCamera, Plane, PlaneGeometry, Points, PointsMaterial, Quaternion, Raycaster, RepeatWrapping, RingGeometry,
  SRGBColorSpace, Scene, ShaderMaterial, ShapeUtils, SphereGeometry, Sprite, SpriteMaterial, TextureLoader, TorusGeometry, Vector2, Vector3, Vector4, WebGLRenderTarget, WebGLRenderer,
} from "three";
