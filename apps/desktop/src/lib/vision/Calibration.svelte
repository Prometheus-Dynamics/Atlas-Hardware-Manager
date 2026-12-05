<script lang="ts">
  // The board's Calibration tab. Calibrating a camera runs on the board, in Eidos: it captures the views, solves the
  // lens, and stores the values where every pipeline reads them. No board offers those steps over Orion yet (Eidos
  // next b8e26359 has calibration pipeline nodes, not calibration actions), so the tab says so and shows no numbers.
  // The page that was here made its numbers up (six invented views, invented errors, fixed focal lengths) and called
  // nothing on the board; it was removed (coordinator ruling 2026-12-05). The flow returns, built on Eidos's actions,
  // when they exist (docs/mockups: the calibration mock-up of 2026-12-05).
  import Icon from "../ui/Icon.svelte";

  let { boardName }: { boardName: string } = $props();
</script>

<section class="panel fill" style="min-height:0" data-workspace="calibration">
  <div class="ph"><h2>Calibration</h2></div>
  <div class="cal-off" data-calibration="unavailable">
    <Icon name="camera" />
    <h3>Calibration is not available on {boardName} yet</h3>
    <p>Calibration runs on the board, in Eidos, and no board offers it yet. When it does, this tab captures views of a target, shows the lens values and stores them on the board.</p>
  </div>
</section>

<style>
  .cal-off {
    margin: auto;
    max-width: 520px;
    display: grid;
    justify-items: center;
    gap: 8px;
    text-align: center;
    padding: 24px;
    color: var(--fg-muted);
  }
  .cal-off h3 {
    margin: 4px 0 0;
    font-size: 15px;
    font-weight: 600;
    color: var(--fg);
  }
  .cal-off p {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
  }
</style>
