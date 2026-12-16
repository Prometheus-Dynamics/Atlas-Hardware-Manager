<script lang="ts" module>
  import type { BoardCamera } from "../board/types";

  export type ResultsMode = "field";
  export type CameraStream = BoardCamera;
</script>

<script lang="ts">
  // Unified Pipeline Results Workspace (`ResultsWorkspace.svelte`):
  // Single fast Three.js scene (`Field3DWorkspace.svelte`) combining Field/Robot/Tag/Camera POV
  // viewpoints, Field/3D Map/Depth/Trail layers, and the Live Detections drawer with zero tab-switch lag.
  import Lazy from "../ui/Lazy.svelte";

  const loadField3D = () => import("./Field3DWorkspace.svelte");

  let {
    boardId,
    boardName = "",
    cameras = [],
    active = true,
    onNavigate,
  }: {
    boardId: string;
    boardName?: string;
    cameras?: CameraStream[];
    active?: boolean;
    initialMode?: string;
    onNavigate?: (ws: any) => void;
  } = $props();

  const displayBoardName = $derived(boardName || boardId || "Board");

  function handleChildNavigate(ws: string) {
    if (ws === "field" || ws === "depth3d" || ws === "depth" || ws === "results") {
      return;
    }
    onNavigate?.(ws);
  }
</script>

<section class="panel fill results-ws" data-workspace="results">
  <div class="results-pane" data-results-pane="field">
    <Lazy
      load={loadField3D}
      {boardId}
      boardName={displayBoardName}
      {cameras}
      {active}
      embedded={true}
      onNavigate={handleChildNavigate}
    />
  </div>
</section>

<style>
  .results-ws {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
  }
  .results-pane {
    flex: 1 1 0%;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .results-pane > :global(*) {
    flex: 1;
    min-height: 0;
  }
</style>
