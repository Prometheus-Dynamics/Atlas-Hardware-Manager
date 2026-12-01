<script lang="ts">
  // Board-agnostic USB-serial MCU management screen: passive port list & host health (`esp.ports`,
  // `esp.health`), ROM probe (`esp.probe`), DTR/RTS-safe live serial watch & FPS / AVG-P50-P90-P99-MAX
  // telemetry scorecard (`esp.watch.*` + `esp-watch:<device>` topic, strictly omitting min), and
  // fail-closed Gaia manifest single/fleet flashing (`esp.flash`, `esp.recover`, `esp.fleet_verify`,
  // `esp.fleet_flash`) coordinated under atlas-jobs DeviceClaim.
  import { onMount } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import { call } from "../api/client";
  import { app, breadcrumb, inventory, topic } from "../stores/app.svelte";
  import { go } from "../stores/route.svelte";
  import { clock, count } from "../ui/format";
  import { isUsbSerialMcu } from "../devices/state";
  import {
    CANONICAL_ROLLUP_SUBSYSTEMS,
    espDeviceIdForPort,
    formatUsbId,
    type EspBenchTableReport,
    type EspBenchTableResult,
    type EspDiagnosticsResult,
    type EspFleetVerifyResult,
    type EspFloatDelta,
    type EspGaiaExportResult,
    type EspHealthReport,
    type EspIntDelta,
    type EspPort,
    type EspProofArchiveExtractResult,
    type EspProofArchiveResult,
    type EspProofArchiveVerifyResult,
    type EspProofBundleListEntry,
    type EspProofBundleSummary,
    type EspProofDiffReport,
    type EspProofDiffResult,
    type EspProofHtmlReportResult,
    type EspProofListResult,
    type EspProofVerifyResult,
    type EspReleasePreflightResult,
    type EspDeviceMetricsSnapshot,
    type EspDirectUiTarget,
    type EspDirectUiTargetRemoveResult,
    type EspDirectUiTargetResult,
    type EspDiscoveredUiEndpoint,
    type EspTopic,
    type EspUiFleetBenchResult,
    type EspUiFleetCalibrationReadResult,
    type EspUiFleetCalibrationResult,
    type EspUiFleetCaptureSnapshotResult,
    type EspUiFleetControlResult,
    type EspUiAlertSeverity,
    type EspUiAlertsResult,
    type EspUiBenchDiffResult,
    type EspUiCalibSessionResult,
    type EspUiDoctorResult,
    type EspUiExportGatesResult,
    type EspUiMetricDelta,
    type EspUiPowerRailHealth,
    type EspUiPowerRailsResult,
    type EspUiFramePacerResult,
    type EspUiFramePacerSource,
    type EspUiFramePacingVerdict,
    type EspUiMemoryHeadroomResult,
    type EspUiMemoryHeadroomSource,
    type EspUiMemoryHealth,
    type EspUiExposureHealth,
    type EspUiExposureResult,
    type EspUiExposureSource,
    type EspUiLatencySlaAction,
    type EspUiLatencySlaVerdict,
    type EspUiMaxLatencySlaResult,
    type EspUiMaxLatencySlaSource,
    type EspUiCoreBalanceHealth,
    type EspUiCoreBalanceResult,
    type EspUiCoreBalanceSource,
    type EspUiHealthRollupResult,
    type EspUiHealthRollupSource,
    type EspUiRollupVerdict,
    type EspUiDmaBusHealth,
    type EspUiDmaContentionResult,
    type EspUiDmaContentionSource,
    type EspUiWorkSchedulerHealth,
    type EspUiWorkSchedulerResult,
    type EspUiWorkSchedulerSource,
    type EspUiFleetBeaconsResult,
    type EspUiFleetBeaconsSource,
    type EspUiVisionComplianceResult,
    type EspUiVisionComplianceSource,
    type EspUiVisionComplianceVerdict,
    type EspUiVisionBudgetDistWindow,
    type EspUiVisionBudgetResult,
    type EspUiVisionBudgetSource,
    type EspUiVisionBudgetStage,
    type EspUiVisionBudgetVerdict,
    type EspUiCameraIntegrityResult,
    type EspUiCameraIntegritySource,
    type EspUiCameraIntegrityVerdict,
    type EspUiRelayLinkResult,
    type EspUiRelayLinkSource,
    type EspUiRelayLinkVerdict,
    type EspUiDisplayHealthResult,
    type EspUiDisplayHealthSource,
    type EspUiDisplayHealthVerdict,
    type EspUiMediaReceiptResult,
    type EspUiMediaReceiptSource,
    type EspUiMediaReceiptVerdict,
    type EspUiMediaStageEntry,
    type EspUiMediaStages,
    type EspUiNodeExecutiveDomainEntry,
    type EspUiNodeExecutiveDomains,
    type EspUiNodeExecutiveResult,
    type EspUiNodeExecutiveSource,
    type EspUiNodeExecutiveVerdict,
    type EspUiFleetExecutiveResult,
    type EspUiFleetExecutiveSource,
    type EspUiFleetExecutiveVerdict,
    type EspUiOpsHealthResult,
    type EspUiOpsHealthSource,
    type EspUiOpsHealthVerdict,
    type EspUiReliabilityResult,
    type EspUiReliabilitySource,
    type EspUiReliabilityVerdict,
    type EspUiPeripheralsHealthResult,
    type EspUiPeripheralsHealthSource,
    type EspUiPeripheralsHealthVerdict,
    type EspUiFullNodeHealthResult,
    type EspUiFullNodeHealthSource,
    type EspUiFullNodeHealthVerdict,
    type EspUiFullFleetHealthResult,
    type EspUiFullFleetHealthSource,
    type EspUiFullFleetHealthVerdict,
    type EspUiVisionPacingAction,
    type EspUiVisionPacingResult,
    type EspUiVisionPacingSource,
    type EspUiVisionPacingVerdict,
    type EspUiComputeBottleneckTag,
    type EspUiComputeEfficiencyResult,
    type EspUiComputeEfficiencySource,
    type EspUiComputeEfficiencyVerdict,
    type EspUiStageProfilerResult,
    type EspUiStageProfilerSource,
    type EspUiSoakResult,
    type EspUiFleetRecordResult,
    type EspUiFleetReportResult,
    type EspUiFleetSmokeResult,
    type EspUiFleetSnapshotResult,
    type EspUiNetDiscoverResult,
    type EspUiProbeAllResult,
    type EspUiProbeResult,
    type EspUiTunnelStartResult,
    type EspUiTunnelStatus,
    type EspUiTunnelStopResult,
    type EspWatchSnapshot,
  } from "./types";

  let { id = "" }: { id?: string } = $props();

  let ports = $state<EspPort[]>([]);
  let health = $state<EspHealthReport | null>(null);
  let loading = $state(false);
  let busy = $state(false);
  let feedback = $state<{ tone: "ok" | "warn" | "err"; text: string } | null>(null);

  let manifestPath = $state("");
  let imageName = $state("");
  let bindingsPath = $state("");
  let requireSha256Sums = $state(true);
  let fleetVerify = $state<EspFleetVerifyResult | null>(null);

  let captureDir = $state("");
  let captureSecs = $state("10");
  let minDurationSecs = $state("5");
  let maxGapMs = $state("6000");
  let maxResets = $state("0");
  let minFps = $state("");
  let proofOutDir = $state("");
  let benchTable = $state<EspBenchTableReport | null>(null);

  let proofBundles = $state<EspProofBundleListEntry[]>([]);
  let baselineBundle = $state("");
  let candidateBundle = $state("");
  let maxFpsDropPct = $state("5");
  let maxP99GrowthPct = $state("10");
  let proofVerifyResult = $state<EspProofVerifyResult | null>(null);
  let proofDiffResult = $state<EspProofDiffReport | null>(null);
  let gaiaExportResult = $state<EspGaiaExportResult | null>(null);
  let htmlReportResult = $state<EspProofHtmlReportResult | null>(null);
  let archiveResult = $state<EspProofArchiveResult | null>(null);
  let archivePath = $state("");
  let extractOutDir = $state("");
  let archiveVerifyResult = $state<EspProofArchiveVerifyResult | null>(null);
  let archiveExtractResult = $state<EspProofArchiveExtractResult | null>(null);

  let tunnelTransport = $state<"serial" | "unix" | "direct">("serial");
  let tunnelBaud = $state("115200");
  let tunnelUnixSocket = $state("");
  let tunnelBindPort = $state("");
  let directUrl = $state("");
  let directLabel = $state("");
  let selectedUiTabKey = $state("");
  let tunnelFrameNonce = $state(0);
  let fleetReportOutPath = $state("");
  let fleetReportResult = $state<EspUiFleetReportResult | null>(null);

  let ctrlScope = $state<"all" | "active">("all");
  let ctrlAe = $state<"" | "true" | "false">("");
  let ctrlExposureUs = $state("");
  let ctrlGain = $state("");
  let ctrlDictionary = $state("");
  let ctrlTagSizeMm = $state("");
  let ctrlEnabled = $state<"" | "true" | "false">("");
  let ctrlResult = $state<EspUiFleetControlResult | null>(null);

  let calibOpen = $state(false);
  let calibWidth = $state("640");
  let calibHeight = $state("480");
  let calibFx = $state("550.0");
  let calibFy = $state("550.0");
  let calibCx = $state("320.0");
  let calibCy = $state("240.0");
  let calibHfovDeg = $state<number | null>(null);
  let calibResult = $state<EspUiFleetCalibrationResult | null>(null);

  let uiBenchOpen = $state(false);
  let uiBenchSamples = $state("20");
  let uiBenchIntervalMs = $state("100");
  let uiBenchMaxMs = $state("33.3");
  let uiBenchResult = $state<EspUiFleetBenchResult | null>(null);

  let uiSnapOpen = $state(false);
  let uiSnapResult = $state<EspUiFleetCaptureSnapshotResult | null>(null);

  let uiSmokeOpen = $state(false);
  let uiSmokeResult = $state<EspUiFleetSmokeResult | null>(null);
  let uiRecordOpen = $state(false);
  let uiRecordResult = $state<EspUiFleetRecordResult | null>(null);
  let uiDoctorOpen = $state(false);
  let uiDoctorResult = $state<EspUiDoctorResult | null>(null);
  let pinnedDoctorBaseline = $state<EspUiDoctorResult | null>(null);
  let pinnedBaselineAtMs = $state<number | null>(null);
  let uiBenchDiffOpen = $state(false);
  let uiBenchDiffResult = $state<EspUiBenchDiffResult | null>(null);
  let uiSoakOpen = $state(false);
  let uiSoakResult = $state<EspUiSoakResult | null>(null);
  let uiAlertsOpen = $state(false);
  let uiAlertsResult = $state<EspUiAlertsResult | null>(null);
  let uiCalibSessionOpen = $state(false);
  let uiCalibSessionCameraId = $state("");
  let uiCalibSessionResult = $state<EspUiCalibSessionResult | null>(null);
  let uiPowerRailsOpen = $state(false);
  let uiPowerRailsResult = $state<EspUiPowerRailsResult | null>(null);
  let uiStageProfilerOpen = $state(false);
  let uiStageProfilerResult = $state<EspUiStageProfilerResult | null>(null);
  let uiFramePacerOpen = $state(false);
  let uiFramePacerResult = $state<EspUiFramePacerResult | null>(null);
  let uiMemoryHeadroomOpen = $state(false);
  let uiMemoryHeadroomResult = $state<EspUiMemoryHeadroomResult | null>(null);
  let uiExposureOpen = $state(false);
  let uiExposureResult = $state<EspUiExposureResult | null>(null);
  let uiMaxLatencySlaOpen = $state(false);
  let uiMaxLatencySlaResult = $state<EspUiMaxLatencySlaResult | null>(null);
  let uiCoreBalanceOpen = $state(false);
  let uiCoreBalanceResult = $state<EspUiCoreBalanceResult | null>(null);
  let uiHealthRollupOpen = $state(false);
  let uiHealthRollupResult = $state<EspUiHealthRollupResult | null>(null);
  let uiDmaContentionOpen = $state(false);
  let uiDmaContentionResult = $state<EspUiDmaContentionResult | null>(null);
  let uiWorkSchedulerOpen = $state(false);
  let uiWorkSchedulerResult = $state<EspUiWorkSchedulerResult | null>(null);
  let uiFleetBeaconsOpen = $state(false);
  let uiFleetBeaconsResult = $state<EspUiFleetBeaconsResult | null>(null);
  let uiVisionComplianceOpen = $state(false);
  let uiVisionComplianceResult = $state<EspUiVisionComplianceResult | null>(null);
  let uiVisionBudgetOpen = $state(false);
  let uiVisionBudgetResult = $state<EspUiVisionBudgetResult | null>(null);
  let uiCameraIntegrityOpen = $state(false);
  let uiCameraIntegrityResult = $state<EspUiCameraIntegrityResult | null>(null);
  let uiRelayLinkOpen = $state(false);
  let uiRelayLinkResult = $state<EspUiRelayLinkResult | null>(null);
  let uiDisplayHealthOpen = $state(false);
  let uiDisplayHealthResult = $state<EspUiDisplayHealthResult | null>(null);
  let uiMediaReceiptOpen = $state(false);
  let uiMediaReceiptResult = $state<EspUiMediaReceiptResult | null>(null);
  let uiNodeExecutiveOpen = $state(false);
  let uiNodeExecutiveResult = $state<EspUiNodeExecutiveResult | null>(null);
  let uiFleetExecutiveOpen = $state(false);
  let uiFleetExecutiveResult = $state<EspUiFleetExecutiveResult | null>(null);
  let uiOpsHealthOpen = $state(false);
  let uiOpsHealthResult = $state<EspUiOpsHealthResult | null>(null);
  let uiReliabilityOpen = $state(false);
  let uiReliabilityResult = $state<EspUiReliabilityResult | null>(null);
  let uiPeripheralsHealthOpen = $state(false);
  let uiPeripheralsHealthResult = $state<EspUiPeripheralsHealthResult | null>(null);
  let uiFullNodeHealthOpen = $state(false);
  let uiFullNodeHealthResult = $state<EspUiFullNodeHealthResult | null>(null);
  let uiFullFleetHealthOpen = $state(false);
  let uiFullFleetHealthResult = $state<EspUiFullFleetHealthResult | null>(null);
  let uiVisionPacingOpen = $state(false);
  let uiVisionPacingResult = $state<EspUiVisionPacingResult | null>(null);
  let uiComputeEfficiencyOpen = $state(false);
  let uiComputeEfficiencyResult = $state<EspUiComputeEfficiencyResult | null>(null);
  let uiExportGatesResult = $state<EspUiExportGatesResult | null>(null);
  let fleetMaxAlertMs = $state("33.3");
  let releaseVerifyOpen = $state(false);
  let releaseSealPath = $state("");
  let releaseExpectedRoot = $state("");
  let releasePreflight = $state<EspReleasePreflightResult | null>(null);
  let releasePreflightError = $state<string | null>(null);

  const espState = $derived(topic<EspTopic>("esp"));
  const invUsbSerial = $derived(inventory().devices.filter(isUsbSerialMcu));

  const deviceEntries = $derived.by(() => {
    const byId = new Map<string, { id: string; port: string; usbId: string; serial: string; product: string }>();
    for (const p of ports) {
      const devId = espDeviceIdForPort(p);
      byId.set(devId, {
        id: devId,
        port: p.path,
        usbId: formatUsbId(p.vid, p.pid),
        serial: p.serial ?? p.path,
        product: p.product ?? "USB-serial MCU",
      });
    }
    for (const d of invUsbSerial) {
      if (!byId.has(d.id)) {
        byId.set(d.id, {
          id: d.id,
          port: d.identity.address,
          usbId: d.identity.attributes["usb-id"] ?? "303a",
          serial: d.identity.attributes["usb-serial"] ?? d.id,
          product: d.identity.attributes["product"] ?? "USB-serial MCU",
        });
      }
    }
    return [...byId.values()];
  });

  const selectedId = $derived(
    id && deviceEntries.some((d) => d.id === id)
      ? id
      : (id || deviceEntries[0]?.id || ""),
  );
  const selectedEntry = $derived(deviceEntries.find((d) => d.id === selectedId) ?? null);
  const selectedOp = $derived(selectedId ? espState?.devices[selectedId]?.last_op ?? null : null);
  const selectedWatch = $derived(
    selectedId ? topic<EspWatchSnapshot>(`esp-watch:${selectedId}`) ?? null : null,
  );
  const isWatching = $derived(
    selectedWatch?.status === "watching" || selectedWatch?.status === "paused",
  );
  const telemetry = $derived(selectedWatch?.telemetry ?? null);
  const watchLines = $derived(selectedWatch ? [...selectedWatch.lines].reverse() : []);
  const fleetStatus = $derived(espState?.fleet ?? null);
  const captureStatus = $derived(espState?.capture ?? null);
  const soakGate = $derived(espState?.soak_gate ?? null);
  const proofBundle = $derived(espState?.proof_bundle ?? null);
  const diagnostics = $derived(espState?.diagnostics ?? null);
  const tunnels = $derived(espState?.tunnels ?? []);
  const uiProbes = $derived(espState?.ui_probes ?? {});
  const uiTargets = $derived(espState?.ui_targets ?? []);
  const uiMetrics = $derived(espState?.ui_metrics ?? {});
  const uiNetDiscover = $derived(espState?.ui_net_discover ?? null);
  const selectedProbe = $derived(selectedId ? uiProbes[selectedId] ?? null : null);

  type UnifiedUiTab =
    | { key: string; kind: "tunnel"; id: string; label: string; url: string; tunnel: EspUiTunnelStatus }
    | { key: string; kind: "direct"; id: string; label: string; url: string; target: EspDirectUiTarget };

  const unifiedUiTabs = $derived.by<UnifiedUiTab[]>(() => {
    const tabs: UnifiedUiTab[] = [];
    for (const t of tunnels) {
      tabs.push({
        key: `tunnel:${t.id}`,
        kind: "tunnel",
        id: t.id,
        label: t.id,
        url: t.url,
        tunnel: t,
      });
    }
    for (const d of uiTargets) {
      tabs.push({
        key: `direct:${d.id}`,
        kind: "direct",
        id: d.id,
        label: d.label,
        url: d.url,
        target: d,
      });
    }
    return tabs;
  });

  const activeUiTab = $derived(
    unifiedUiTabs.find((tab) => tab.key === selectedUiTabKey) ??
      unifiedUiTabs.find((tab) => tab.kind === "tunnel" && tab.id === selectedId) ??
      unifiedUiTabs[0] ??
      null,
  );
  const activeTunnel = $derived(activeUiTab?.kind === "tunnel" ? activeUiTab.tunnel : null);
  const activeDirectTarget = $derived(activeUiTab?.kind === "direct" ? activeUiTab.target : null);
  const activeMetrics = $derived(activeUiTab ? uiMetrics[activeUiTab.key] ?? null : null);
  const diagIssueCount = $derived(diagnostics ? diagnostics.warn_count + diagnostics.fail_count : 0);
  const soakPassedBoards = $derived(soakGate ? soakGate.boards.filter((b) => b.pass).length : 0);
  const effectiveCaptureDir = $derived(captureDir.trim() || captureStatus?.out_dir || "");

  const allDiffRegressions = $derived.by(() => {
    if (!proofDiffResult) return [];
    const list: string[] = [...(proofDiffResult.regressions ?? [])];
    for (const row of proofDiffResult.rows) {
      if (row.regressions) list.push(...row.regressions);
    }
    return list;
  });

  async function loadProofHistory() {
    try {
      const res = await call<EspProofListResult>("esp.proof_list", {});
      proofBundles = res.list.bundles;
      const paths = new Set(proofBundles.map((b) => b.path));
      if (!candidateBundle || !paths.has(candidateBundle)) {
        candidateBundle = proofBundles[0]?.path ?? "";
      }
      if (!baselineBundle || !paths.has(baselineBundle)) {
        baselineBundle = proofBundles[1]?.path ?? proofBundles[0]?.path ?? "";
      }
    } catch {
      // Proof history directory is optional until the first bundle is exported.
    }
  }

  async function refresh() {
    if (loading) return;
    loading = true;
    try {
      const [pRes, hRes] = await Promise.all([
        call<{ ports: EspPort[] }>("esp.ports", {}),
        call<EspHealthReport>("esp.health", {}),
      ]);
      ports = pRes.ports;
      health = hRes;
      await loadProofHistory();
    } catch (error) {
      feedback = { tone: "err", text: error instanceof Error ? error.message : String(error) };
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void refresh();
  });

  async function runCall(name: string, args: Record<string, unknown>, okText: string) {
    if (busy) return;
    busy = true;
    feedback = null;
    breadcrumb(name);
    try {
      const res = await call(name, args);
      feedback = { tone: "ok", text: okText };
      return res;
    } catch (error) {
      feedback = { tone: "err", text: error instanceof Error ? error.message : String(error) };
      return undefined;
    } finally {
      busy = false;
    }
  }

  async function probeSelected() {
    if (!selectedId) return;
    await runCall("esp.probe", { device: selectedId }, `Probe queued for ${selectedId}`);
  }

  async function toggleWatch() {
    if (!selectedId) return;
    if (isWatching) {
      await runCall("esp.watch.stop", { device: selectedId }, `Watch stopped for ${selectedId}`);
    } else {
      await runCall("esp.watch.start", { device: selectedId, reattach: true }, `Watch started for ${selectedId}`);
    }
  }

  async function flashOrRecover(recover: boolean) {
    if (!selectedId || !manifestPath.trim()) return;
    const args: Record<string, unknown> = {
      device: selectedId,
      manifest: manifestPath.trim(),
      require_sha256sums: requireSha256Sums,
    };
    if (imageName.trim()) args.image = imageName.trim();
    const verb = recover ? "esp.recover" : "esp.flash";
    await runCall(verb, args, `${recover ? "Recovery" : "Flash"} queued for ${selectedId}`);
  }

  async function verifyFleet() {
    if (!manifestPath.trim()) return;
    const args: Record<string, unknown> = {
      manifest: manifestPath.trim(),
      require_sha256sums: requireSha256Sums,
    };
    if (bindingsPath.trim()) args.bindings_file = bindingsPath.trim();
    const res = (await runCall(
      "esp.fleet_verify",
      args,
      "Fleet manifest verified",
    )) as EspFleetVerifyResult | undefined;
    if (res) {
      fleetVerify = res;
      if (!res.ready) {
        feedback = {
          tone: "warn",
          text: `Fleet plan not ready: ${res.plan.matched_count}/${res.plan.image_count} matched (${res.plan.ambiguous_count} ambiguous, ${res.plan.unmatched_count} unmatched)`,
        };
      }
    }
  }

  async function runFleetFlash() {
    if (!manifestPath.trim() || !fleetVerify?.ready) return;
    const args: Record<string, unknown> = {
      manifest: manifestPath.trim(),
      require_sha256sums: requireSha256Sums,
    };
    if (bindingsPath.trim()) args.bindings_file = bindingsPath.trim();
    await runCall("esp.fleet_flash", args, "Fleet flash queued under DeviceClaim");
  }

  async function verifyReleaseSeal() {
    const seal = releaseSealPath.trim();
    if (!seal || busy) return;
    busy = true;
    feedback = null;
    releasePreflightError = null;
    breadcrumb("esp.release_preflight");
    try {
      const args: Record<string, unknown> = { seal };
      if (releaseExpectedRoot.trim()) {
        args.expected_root = releaseExpectedRoot.trim();
      }
      const res = (await call("esp.release_preflight", args)) as EspReleasePreflightResult;
      releasePreflight = res;
      const s = res.preflight.seal;
      feedback = {
        tone: res.ok ? "ok" : "err",
        text: `Release seal PASS: ${count(s.leaf_count, "leaf", "leaves")} · root ${s.merkle_root_sha256.slice(0, 12)}…`,
      };
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      releasePreflight = null;
      releasePreflightError = msg;
      feedback = { tone: "err", text: msg };
    } finally {
      busy = false;
    }
  }

  async function runFleetCapture() {
    const secs = Number.parseInt(captureSecs.trim(), 10);
    const args: Record<string, unknown> = {
      timeout_secs: Number.isFinite(secs) && secs > 0 ? secs : 10,
      reattach: true,
    };
    if (captureDir.trim()) args.out_dir = captureDir.trim();
    if (bindingsPath.trim()) args.bindings_file = bindingsPath.trim();
    const res = (await runCall(
      "esp.fleet_capture",
      args,
      "Fleet capture queued under DeviceClaim",
    )) as { out_dir?: string } | undefined;
    if (res?.out_dir && !captureDir.trim()) {
      captureDir = res.out_dir;
    }
  }

  async function runSoakGate() {
    const dir = effectiveCaptureDir;
    if (!dir) return;
    const args: Record<string, unknown> = { capture_dir: dir };
    const minS = Number.parseInt(minDurationSecs.trim(), 10);
    if (Number.isFinite(minS) && minS >= 0) args.min_duration_secs = minS;
    const gap = Number.parseInt(maxGapMs.trim(), 10);
    if (Number.isFinite(gap) && gap > 0) args.max_gap_ms = gap;
    const res = (await runCall("esp.soak_gate", args, "Soak gate evaluated")) as
      | { ok?: boolean; report?: { board_count: number; pass: boolean } }
      | undefined;
    if (res?.report) {
      feedback = {
        tone: res.report.pass ? "ok" : "err",
        text: res.report.pass
          ? `Soak gate PASS (${res.report.board_count} board(s))`
          : `Soak gate FAIL (${res.report.board_count} board(s))`,
      };
    }
  }

  async function runBenchTable() {
    const dir = effectiveCaptureDir;
    if (!dir) return;
    const res = (await runCall(
      "esp.bench_table",
      { capture_dir: dir, format: "md" },
      "Bench table built",
    )) as EspBenchTableResult | undefined;
    if (res?.table) {
      benchTable = res.table;
    }
  }

  async function runProofBundle() {
    const dir = effectiveCaptureDir;
    if (!dir) return;
    const args: Record<string, unknown> = { capture_dir: dir };
    if (proofOutDir.trim()) args.out_dir = proofOutDir.trim();
    if (manifestPath.trim()) args.manifest = manifestPath.trim();
    const minS = Number.parseInt(minDurationSecs.trim(), 10);
    if (Number.isFinite(minS) && minS >= 0) args.min_duration_secs = minS;
    const gap = Number.parseInt(maxGapMs.trim(), 10);
    if (Number.isFinite(gap) && gap > 0) args.max_gap_ms = gap;
    const resets = Number.parseInt(maxResets.trim(), 10);
    if (Number.isFinite(resets) && resets >= 0) args.max_resets = resets;
    const fps = Number.parseFloat(minFps.trim());
    if (Number.isFinite(fps) && fps >= 0) args.min_fps = fps;
    const res = (await runCall(
      "esp.proof_bundle",
      args,
      "Proof bundle exported and SHA-256 verified",
    )) as { ok?: boolean; out_dir?: string; summary?: EspProofBundleSummary } | undefined;
    if (res?.summary) {
      feedback = {
        tone: res.summary.pass ? "ok" : "err",
        text: res.summary.pass
          ? `Proof bundle PASS (${res.summary.files.length} files verified)`
          : `Proof bundle FAIL (${res.summary.failures?.[0] ?? "gate failed"})`,
      };
      await loadProofHistory();
    }
  }

  async function runProofVerify() {
    if (!candidateBundle) return;
    proofVerifyResult = null;
    const res = (await runCall(
      "esp.proof_verify",
      { bundle_dir: candidateBundle },
      "Proof bundle SHA-256 verified",
    )) as EspProofVerifyResult | undefined;
    if (res?.summary) {
      proofVerifyResult = res;
      feedback = {
        tone: res.summary.pass ? "ok" : "err",
        text: res.summary.pass
          ? `Verified PASS (${res.summary.files.length} files SHA-256 ok)`
          : `Verified FAIL (${res.summary.failures?.[0] ?? "soak/gate failed"})`,
      };
    }
  }

  async function runProofDiff() {
    if (!baselineBundle || !candidateBundle) return;
    const args: Record<string, unknown> = {
      baseline: baselineBundle,
      candidate: candidateBundle,
      format: "md",
    };
    const fpsDrop = Number.parseFloat(maxFpsDropPct.trim());
    if (Number.isFinite(fpsDrop) && fpsDrop >= 0) args.max_fps_drop_pct = fpsDrop;
    const p99Growth = Number.parseFloat(maxP99GrowthPct.trim());
    if (Number.isFinite(p99Growth) && p99Growth >= 0) args.max_p99_growth_pct = p99Growth;

    const res = (await runCall("esp.proof_diff", args, "Proof diff computed")) as
      | EspProofDiffResult
      | undefined;
    if (res?.diff) {
      proofDiffResult = res.diff;
      feedback = {
        tone: res.diff.pass ? "ok" : "err",
        text: res.diff.pass
          ? `Proof diff PASS (${res.diff.matched_count} matched)`
          : `Proof diff REGRESSION (${res.diff.matched_count} matched)`,
      };
    }
  }

  async function runExportGaia() {
    if (!candidateBundle) return;
    gaiaExportResult = null;
    const res = (await runCall(
      "esp.proof_export_gaia",
      { bundle_dir: candidateBundle },
      "Gaia hardware proof exported",
    )) as EspGaiaExportResult | undefined;
    if (res?.gaia_proof) {
      gaiaExportResult = res;
      feedback = {
        tone: res.gaia_proof.pass ? "ok" : "warn",
        text: `Gaia proof exported (${count(res.gaia_proof.device_count, "device")}) → ${res.out_file}`,
      };
    }
  }

  async function runHtmlReport() {
    if (!candidateBundle) return;
    htmlReportResult = null;
    const res = (await runCall(
      "esp.proof_report",
      { bundle_dir: candidateBundle },
      "HTML proof report generated",
    )) as EspProofHtmlReportResult | undefined;
    if (res?.report) {
      htmlReportResult = res;
      feedback = {
        tone: res.report.pass ? "ok" : "warn",
        text: `HTML report ${res.report.pass ? "PASS" : "FAIL"} (${fmtHeap(res.report.size_bytes)}) → ${res.out_file}`,
      };
    }
  }

  async function runArchive() {
    if (!candidateBundle) return;
    archiveResult = null;
    const res = (await runCall(
      "esp.proof_archive",
      { bundle_dir: candidateBundle, include_report: true, include_gaia: true },
      "Deterministic POSIX ustar archive created",
    )) as EspProofArchiveResult | undefined;
    if (res?.archive) {
      archiveResult = res;
      archivePath = res.out_file;
      if (!extractOutDir.trim()) {
        extractOutDir = `${res.out_file.replace(/\.tar$/, "")}-extracted`;
      }
      feedback = {
        tone: res.archive.pass ? "ok" : "warn",
        text: `Archive sha256:${res.archive.sha256.slice(0, 16)} (${fmtHeap(res.archive.size_bytes)}) → ${res.out_file}`,
      };
    }
  }

  async function runArchiveVerify() {
    const path = archivePath.trim();
    if (!path) return;
    archiveVerifyResult = null;
    const res = (await runCall(
      "esp.proof_archive_verify",
      { archive: path },
      "Archive ustar checksums & SHA-256s verified",
    )) as EspProofArchiveVerifyResult | undefined;
    if (res?.archive) {
      archiveVerifyResult = res;
      feedback = {
        tone: res.archive.pass ? "ok" : "err",
        text: `Archive verify ${res.archive.pass ? "PASS" : "FAIL"} (${count(res.archive.entry_count, "entry")}, sha256:${res.archive.sha256.slice(0, 16)})`,
      };
    }
  }

  async function runArchiveExtract() {
    const path = archivePath.trim();
    const outDir = extractOutDir.trim();
    if (!path || !outDir) return;
    archiveExtractResult = null;
    const res = (await runCall(
      "esp.proof_extract",
      { archive: path, out_dir: outDir },
      "Archive extracted and SHA-256 verified",
    )) as EspProofArchiveExtractResult | undefined;
    if (res?.extraction) {
      archiveExtractResult = res;
      feedback = {
        tone: res.extraction.pass ? "ok" : "err",
        text: `Extracted ${count(res.extraction.extracted_count, "file")} (${res.extraction.pass ? "PASS" : "FAIL"}) → ${res.extraction.out_dir}`,
      };
      await loadProofHistory();
    }
  }

  async function runDiagnostics() {
    const dir = effectiveCaptureDir;
    if (!dir) return;
    const res = (await runCall(
      "esp.diagnostics",
      { capture_dir: dir },
      "Capture diagnostics complete",
    )) as EspDiagnosticsResult | undefined;
    if (res?.report) {
      const sev = res.report.severity;
      feedback = {
        tone: sev === "ok" ? "ok" : sev === "warn" ? "warn" : "err",
        text: `Diagnostics ${sev.toUpperCase()} (${res.report.warn_count} warn, ${res.report.fail_count} fail)`,
      };
    }
  }

  const fmtNum = (value: number | undefined, unit = "") =>
    value === undefined ? "·" : `${value.toFixed(2)}${unit}`;

  const fmtHeap = (bytes: number | undefined) => {
    if (bytes === undefined) return "·";
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)}MB`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)}KB`;
    return `${bytes}B`;
  };

  const fmtFloatDelta = (d: EspFloatDelta) => {
    if (d.baseline !== undefined && d.candidate !== undefined) {
      if (d.delta_pct !== undefined) {
        const sign = d.delta_pct >= 0 ? "+" : "";
        return `${d.candidate.toFixed(1)} (${sign}${d.delta_pct.toFixed(1)}%)`;
      }
      const delta = d.delta ?? d.candidate - d.baseline;
      const sign = delta >= 0 ? "+" : "";
      return `${d.candidate.toFixed(1)} (${sign}${delta.toFixed(1)})`;
    }
    if (d.candidate !== undefined) return `${d.candidate.toFixed(1)}`;
    if (d.baseline !== undefined) return `${d.baseline.toFixed(1)}→·`;
    return "·";
  };

  const fmtFloatDeltaTitle = (d: EspFloatDelta, unit = "") => {
    const b = d.baseline !== undefined ? `${d.baseline.toFixed(2)}${unit}` : "·";
    const c = d.candidate !== undefined ? `${d.candidate.toFixed(2)}${unit}` : "·";
    return `Baseline ${b} → Candidate ${c}`;
  };

  const fmtIntDelta = (d: EspIntDelta) => {
    if (d.baseline !== undefined && d.candidate !== undefined) {
      const delta = d.delta ?? d.candidate - d.baseline;
      const sign = delta >= 0 ? "+" : "";
      return `${d.candidate} (${sign}${delta})`;
    }
    if (d.candidate !== undefined) return `${d.candidate}`;
    if (d.baseline !== undefined) return `${d.baseline}→·`;
    return "·";
  };

  const fmtHeapDelta = (d: EspIntDelta) => {
    if (d.baseline !== undefined && d.candidate !== undefined) {
      const delta = d.delta ?? d.candidate - d.baseline;
      const sign = delta >= 0 ? "+" : "-";
      return `${fmtHeap(d.candidate)} (${sign}${fmtHeap(Math.abs(delta))})`;
    }
    if (d.candidate !== undefined) return fmtHeap(d.candidate);
    if (d.baseline !== undefined) return `${fmtHeap(d.baseline)}→·`;
    return "·";
  };

  const bundleOptionLabel = (b: EspProofBundleListEntry) => {
    const state = !b.verified ? "UNVERIFIED" : b.pass ? "PASS" : "FAIL";
    const fps = b.aggregate_fps !== undefined ? ` · ${b.aggregate_fps.toFixed(1)}fps` : "";
    return `${b.name} (${state} · ${b.device_count}d${fps})`;
  };

  async function probeUiTunnel() {
    const args: Record<string, unknown> = { timeout_ms: 300 };
    if (tunnelTransport === "unix") {
      if (!tunnelUnixSocket.trim()) return;
      args.unix_socket = tunnelUnixSocket.trim();
    } else if (tunnelTransport === "serial") {
      if (!selectedId) return;
      args.device = selectedId;
      const baudVal = Number.parseInt(tunnelBaud.trim(), 10);
      if (Number.isFinite(baudVal) && baudVal > 0) {
        args.baud = baudVal;
      }
    } else {
      return;
    }
    const res = (await runCall(
      "esp.ui_tunnel_probe",
      args,
      "HMCU probe finished",
    )) as EspUiProbeResult | undefined;
    if (res) {
      if (res.responsive) {
        const rttText = res.rtt_ms !== null ? `${res.rtt_ms.toFixed(1)} ms` : "ok";
        feedback = {
          tone: "ok",
          text: `HMCU v1 responsive (${rttText}) — ready to open Device Web UI`,
        };
      } else {
        feedback = {
          tone: "warn",
          text: res.detail ? `HMCU probe: ${res.detail}` : "No HMCU v1 PONG reply",
        };
      }
    }
  }

  async function startUiTunnel() {
    const args: Record<string, unknown> = {};
    if (tunnelTransport === "unix") {
      if (!tunnelUnixSocket.trim()) return;
      args.unix_socket = tunnelUnixSocket.trim();
    } else {
      if (!selectedId) return;
      args.device = selectedId;
      const baudVal = Number.parseInt(tunnelBaud.trim(), 10);
      if (Number.isFinite(baudVal) && baudVal > 0) {
        args.baud = baudVal;
      }
    }
    const portVal = Number.parseInt(tunnelBindPort.trim(), 10);
    if (Number.isFinite(portVal) && portVal >= 0 && portVal <= 65535) {
      args.bind_port = portVal;
    }
    const res = (await runCall(
      "esp.ui_tunnel_start",
      args,
      "Device Web UI tunnel started",
    )) as EspUiTunnelStartResult | undefined;
    if (res?.tunnel) {
      selectedUiTabKey = `tunnel:${res.tunnel.id}`;
      tunnelFrameNonce += 1;
      feedback = {
        tone: "ok",
        text: `Device Web UI tunnel live at ${res.tunnel.url}`,
      };
    }
  }

  async function stopUiTunnel(tunnelId: string) {
    if (!tunnelId) return;
    const res = (await runCall(
      "esp.ui_tunnel_stop",
      { id: tunnelId },
      `Stopped UI tunnel ${tunnelId}`,
    )) as EspUiTunnelStopResult | undefined;
    if (res && selectedUiTabKey === `tunnel:${tunnelId}`) {
      selectedUiTabKey = "";
    }
  }

  async function addDirectUiTarget() {
    if (!directUrl.trim()) return;
    const args: Record<string, unknown> = { url: directUrl.trim() };
    if (directLabel.trim()) {
      args.label = directLabel.trim();
    }
    const res = (await runCall(
      "esp.ui_target_add",
      args,
      "Direct on-device HTTP UI attached",
    )) as EspDirectUiTargetResult | undefined;
    if (res?.target) {
      selectedUiTabKey = `direct:${res.target.id}`;
      tunnelFrameNonce += 1;
      directUrl = "";
      directLabel = "";
      feedback = {
        tone: "ok",
        text: `Attached direct on-device UI at ${res.target.url}`,
      };
    }
  }

  async function removeDirectUiTarget(targetId: string) {
    if (!targetId) return;
    const res = (await runCall(
      "esp.ui_target_remove",
      { id: targetId },
      `Detached direct UI ${targetId}`,
    )) as EspDirectUiTargetRemoveResult | undefined;
    if (res && selectedUiTabKey === `direct:${targetId}`) {
      selectedUiTabKey = "";
    }
  }

  async function probeAllIdlePorts() {
    const args: Record<string, unknown> = { timeout_ms: 300 };
    const baudVal = Number.parseInt(tunnelBaud.trim(), 10);
    if (Number.isFinite(baudVal) && baudVal > 0) {
      args.baud = baudVal;
    }
    const res = (await runCall(
      "esp.ui_tunnel_probe_all",
      args,
      "Probed idle USB-serial ports",
    )) as EspUiProbeAllResult | undefined;
    if (res) {
      const busyNote = res.skipped_busy > 0 ? ` (${res.skipped_busy} busy skipped)` : "";
      feedback = {
        tone: res.responsive_count > 0 ? "ok" : "warn",
        text: `HMCU probe: ${res.responsive_count}/${res.probed} idle port(s) responsive${busyNote}`,
      };
    }
  }

  async function scanUsbNcmLan() {
    const res = (await runCall(
      "esp.ui_net_discover",
      { scan_host_interfaces: true, timeout_ms: 250 },
      "USB-NCM / LAN scan finished",
    )) as EspUiNetDiscoverResult | undefined;
    if (res) {
      feedback = {
        tone: res.report.endpoints.length > 0 ? "ok" : "warn",
        text: `Discovered ${count(res.report.endpoints.length, "on-device UI")} (${res.report.candidates_probed} probed across ${res.report.interfaces_scanned} host iface(s))`,
      };
    }
  }

  async function attachDiscoveredEndpoint(ep: EspDiscoveredUiEndpoint) {
    const labelParts = [ep.service ?? ep.host];
    if (ep.interface) labelParts.push(ep.interface);
    const res = (await runCall(
      "esp.ui_target_add",
      { url: ep.url, label: labelParts.join(" · ") },
      `Attached ${ep.url}`,
    )) as EspDirectUiTargetResult | undefined;
    if (res?.target) {
      selectedUiTabKey = `direct:${res.target.id}`;
      tunnelFrameNonce += 1;
      feedback = {
        tone: "ok",
        text: `Attached discovered Device UI at ${res.target.url}`,
      };
    }
  }

  async function refreshUiFleetSnapshot() {
    const res = (await runCall(
      "esp.ui_fleet_snapshot",
      { timeout_ms: 350 },
      "Refreshed Device UI fleet telemetry",
    )) as EspUiFleetSnapshotResult | undefined;
    if (res) {
      const okCount = Object.values(res.metrics).filter((m) => m.ok).length;
      feedback = {
        tone: okCount > 0 ? "ok" : "warn",
        text: `Fleet telemetry updated: ${okCount}/${res.count} board(s) online`,
      };
    }
  }

  async function copyOrExportFleetReport(exportToFile: boolean) {
    const args: Record<string, unknown> = { timeout_ms: 350, refresh: true };
    if (exportToFile && fleetReportOutPath.trim()) {
      args.out_file = fleetReportOutPath.trim();
    }
    const res = (await runCall(
      "esp.ui_fleet_report",
      args,
      "Generated fleet incident & telemetry report",
    )) as EspUiFleetReportResult | undefined;
    if (res) {
      fleetReportResult = res;
      let copied = false;
      if (!exportToFile && typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
        try {
          await navigator.clipboard.writeText(res.markdown);
          copied = true;
        } catch {
          // Clipboard permission may be unavailable in headless environments; preview card still shows markdown.
        }
      }
      const verdict = res.report.pass ? "PASS" : `FAULTED (${res.report.faulted_count})`;
      feedback = {
        tone: res.report.pass ? "ok" : "warn",
        text: exportToFile && res.out_file
          ? `Fleet report (${verdict}) saved to ${res.out_file}`
          : copied
            ? `Fleet report (${verdict}) copied to clipboard`
            : `Fleet report (${verdict}) generated below`,
      };
    }
  }

  const hasFleetControlValues = $derived(
    ctrlAe !== "" ||
      ctrlExposureUs.trim() !== "" ||
      ctrlGain.trim() !== "" ||
      ctrlDictionary !== "" ||
      ctrlTagSizeMm.trim() !== "" ||
      ctrlEnabled !== "",
  );

  async function applyFleetControl() {
    if (!hasFleetControlValues) return;
    const args: Record<string, unknown> = { timeout_ms: 500 };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    if (ctrlAe === "true") args.ae = true;
    else if (ctrlAe === "false") args.ae = false;
    if (ctrlExposureUs.trim()) {
      const exp = Number.parseInt(ctrlExposureUs.trim(), 10);
      if (Number.isFinite(exp) && exp >= 0) args.exposure_us = exp;
    }
    if (ctrlGain.trim()) {
      const g = Number.parseFloat(ctrlGain.trim());
      if (Number.isFinite(g) && g >= 0) args.gain = g;
    }
    if (ctrlDictionary) args.dictionary = ctrlDictionary;
    if (ctrlTagSizeMm.trim()) {
      const mm = Number.parseInt(ctrlTagSizeMm.trim(), 10);
      if (Number.isFinite(mm) && mm > 0) args.tag_size_mm = mm;
    }
    if (ctrlEnabled === "true") args.enabled = true;
    else if (ctrlEnabled === "false") args.enabled = false;

    const res = (await runCall(
      "esp.ui_fleet_control",
      args,
      "Applied live control broadcast",
    )) as EspUiFleetControlResult | undefined;
    if (res) {
      ctrlResult = res;
      feedback = {
        tone: res.ok ? "ok" : "warn",
        text: `Control applied: ${res.succeeded}/${res.total} board(s) updated${res.failed > 0 ? ` (${res.failed} failed)` : ""}`,
      };
    }
  }

  const parsedCalibration = $derived.by(() => {
    const width = Number.parseInt(calibWidth.trim(), 10);
    const height = Number.parseInt(calibHeight.trim(), 10);
    const fx = Number.parseFloat(calibFx.trim());
    const fy = Number.parseFloat(calibFy.trim());
    const cx = Number.parseFloat(calibCx.trim());
    const cy = Number.parseFloat(calibCy.trim());
    const dimOk = (v: number) => Number.isInteger(v) && v >= 16 && v <= 16384;
    const fltOk = (v: number) => Number.isFinite(v) && v > 0 && v <= 16384;
    if (!dimOk(width) || !dimOk(height) || !fltOk(fx) || !fltOk(fy) || !fltOk(cx) || !fltOk(cy)) {
      return null;
    }
    return { width, height, fx, fy, cx, cy };
  });

  async function pushFleetCalibration() {
    const cal = parsedCalibration;
    if (!cal) return;
    const args: Record<string, unknown> = { ...cal, timeout_ms: 500 };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_fleet_calibration",
      args,
      "Pushed live camera calibration",
    )) as EspUiFleetCalibrationResult | undefined;
    if (res) {
      calibResult = res;
      feedback = {
        tone: res.ok ? "ok" : "warn",
        text: `Calibration pushed: ${res.succeeded}/${res.total} board(s) updated${res.failed > 0 ? ` (${res.failed} failed)` : ""}`,
      };
    }
  }

  async function readActiveCalibration() {
    const target = activeUiTab ?? unifiedUiTabs[0];
    if (!target) return;
    const res = (await runCall(
      "esp.ui_fleet_calibration_read",
      { target_keys: [target.key], timeout_ms: 1500 },
      `Read live camera calibration from ${target.label}`,
    )) as EspUiFleetCalibrationReadResult | undefined;
    const entry = res?.results[target.key];
    if (entry?.ok) {
      if (entry.width !== undefined) calibWidth = String(entry.width);
      if (entry.height !== undefined) calibHeight = String(entry.height);
      if (entry.fx !== undefined) calibFx = entry.fx.toFixed(1);
      if (entry.fy !== undefined) calibFy = entry.fy.toFixed(1);
      if (entry.cx !== undefined) calibCx = entry.cx.toFixed(1);
      if (entry.cy !== undefined) calibCy = entry.cy.toFixed(1);
      calibHfovDeg = entry.hfov_deg ?? null;
      const hfovNote = entry.hfov_deg !== undefined ? ` · H-FoV ${entry.hfov_deg.toFixed(1)}°` : "";
      feedback = {
        tone: "ok",
        text: `Loaded calibration from ${target.label} (${calibWidth}x${calibHeight}${hfovNote})`,
      };
    } else if (res) {
      feedback = {
        tone: "warn",
        text: entry?.error ?? `Could not read calibration from ${target.label}`,
      };
    }
  }

  const parsedUiBench = $derived.by(() => {
    const samples = Number.parseInt(uiBenchSamples.trim(), 10);
    const interval_ms = Number.parseInt(uiBenchIntervalMs.trim(), 10);
    const rawMax = uiBenchMaxMs.trim();
    const max_frame_ms = rawMax === "" ? undefined : Number.parseFloat(rawMax);
    if (!Number.isInteger(samples) || samples < 1 || samples > 500) return null;
    if (!Number.isInteger(interval_ms) || interval_ms < 0 || interval_ms > 5000) return null;
    if (max_frame_ms !== undefined && (!Number.isFinite(max_frame_ms) || max_frame_ms <= 0)) {
      return null;
    }
    return { samples, interval_ms, max_frame_ms };
  });

  async function runUiFleetBench() {
    const cfg = parsedUiBench;
    if (!cfg) return;
    const args: Record<string, unknown> = {
      samples: cfg.samples,
      interval_ms: cfg.interval_ms,
      timeout_ms: 1500,
    };
    if (cfg.max_frame_ms !== undefined) {
      args.max_frame_ms = cfg.max_frame_ms;
    }
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_fleet_bench",
      args,
      "Live MAX latency benchmark finished",
    )) as EspUiFleetBenchResult | undefined;
    if (res) {
      uiBenchResult = res;
      uiBenchOpen = true;
      feedback = {
        tone: res.ok ? "ok" : "warn",
        text: `Bench ${res.ok ? "PASS" : "FAIL"}: ${res.passed}/${res.total} board(s) within MAX latency ceiling`,
      };
    }
  }

  async function captureUiFleetSnapshots() {
    const args: Record<string, unknown> = { timeout_ms: 3000 };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_fleet_capture_snapshot",
      args,
      "Captured live on-chip JPEG snapshot(s)",
    )) as EspUiFleetCaptureSnapshotResult | undefined;
    if (res) {
      uiSnapResult = res;
      uiSnapOpen = true;
      feedback = {
        tone: res.ok ? "ok" : "warn",
        text: `Snapshot captured: ${res.succeeded}/${res.total} board(s)${res.failed > 0 ? ` (${res.failed} failed)` : ""}`,
      };
    }
  }

  async function runUiFleetSmoke() {
    const args: Record<string, unknown> = { timeout_ms: 4000 };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_fleet_smoke",
      args,
      "Browser-grade UI smoke check finished",
    )) as EspUiFleetSmokeResult | undefined;
    if (res) {
      uiSmokeResult = res;
      uiSmokeOpen = true;
      feedback = {
        tone: res.ok ? "ok" : "warn",
        text: `UI Smoke ${res.ok ? "PASS" : "FAIL"}: ${res.passed}/${res.total} board(s) passed browser-header + 4x burst checks`,
      };
    }
  }

  async function runUiFleetQuadAudit() {
    const args: Record<string, unknown> = {
      frames: 25,
      interval_ms: 80,
      timeout_ms: 2000,
      max_skew_pct: 15.0,
      max_jitter_px: 8.0,
      max_pose_flips: 0,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_fleet_record",
      args,
      "Live quad/pose stability audit finished",
    )) as EspUiFleetRecordResult | undefined;
    if (res) {
      uiRecordResult = res;
      uiRecordOpen = true;
      feedback = {
        tone: res.ok ? "ok" : "warn",
        text: `Quad Audit ${res.ok ? "PASS" : "FAIL"}: ${res.passed}/${res.total} board(s) within jitter/skew/flip limits`,
      };
    }
  }

  async function runUiFleetDoctor() {
    const args: Record<string, unknown> = {
      frames: 6,
      interval_ms: 50,
      timeout_ms: 2500,
      max_jitter_px: 12.0,
      max_skew_pct: 20.0,
      max_pose_flips: 0,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_doctor",
      args,
      "MCU fleet readiness doctor finished",
    )) as EspUiDoctorResult | undefined;
    if (res) {
      uiDoctorResult = res;
      uiDoctorOpen = true;
      feedback = {
        tone: res.ok ? "ok" : "warn",
        text: `Doctor ${res.ok ? "PASS" : "FAIL"}: ${res.passed}/${res.total} board(s) passed smoke + calib + stability`,
      };
    }
  }

  function pinDoctorBaseline() {
    if (!uiDoctorResult) return;
    pinnedDoctorBaseline = structuredClone($state.snapshot(uiDoctorResult));
    pinnedBaselineAtMs = Date.now();
    uiBenchDiffResult = null;
    uiBenchDiffOpen = false;
    feedback = {
      tone: "ok",
      text: `Baseline pinned (${count(pinnedDoctorBaseline.total, "board")}) — flash or adjust settings, run Doctor again, then Compare vs Baseline`,
    };
  }

  async function compareDoctorVsBaseline() {
    if (!pinnedDoctorBaseline || !uiDoctorResult) return;
    const res = (await runCall(
      "esp.ui_bench_diff",
      {
        before_json: $state.snapshot(pinnedDoctorBaseline),
        after_json: $state.snapshot(uiDoctorResult),
      },
      "Compared live MCU doctor run against pinned baseline",
    )) as EspUiBenchDiffResult | undefined;
    if (res) {
      uiBenchDiffResult = res;
      uiBenchDiffOpen = true;
      feedback = {
        tone: res.ok ? "ok" : "warn",
        text: `Bench diff ${res.verdict}: ${res.report.passed_boards}/${res.report.total_boards} board(s) within regression budget`,
      };
    }
  }

  function fmtBenchDelta(m: EspUiMetricDelta | undefined, unit = "", digits = 1): string {
    if (!m) return "·";
    const sign = m.delta > 0 ? "+" : "";
    return `${m.before.toFixed(digits)}→${m.after.toFixed(digits)} (${sign}${m.delta.toFixed(digits)}${unit})`;
  }

  function benchDeltaTone(m: EspUiMetricDelta | undefined, higherIsBetter: boolean): "ok" | "err" | "neu" {
    if (!m || Math.abs(m.delta) < 0.05) return "neu";
    const improved = higherIsBetter ? m.delta > 0 : m.delta < 0;
    return improved ? "ok" : "err";
  }

  async function runUiFleetSoak() {
    const args: Record<string, unknown> = {
      duration_s: 10,
      interval_ms: 500,
      timeout_ms: 2000,
      max_faults: 0,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_soak",
      args,
      "MCU 10s live soak finished",
    )) as EspUiSoakResult | undefined;
    if (res) {
      uiSoakResult = res;
      uiSoakOpen = true;
      feedback = {
        tone: res.ok ? "ok" : "warn",
        text: `10s Soak ${res.verdict}: ${res.report.passed_boards}/${res.report.total} board(s) healthy`,
      };
    }
  }

  function alertSeverityChip(sev: EspUiAlertSeverity): "err" | "warn" | "info" {
    if (sev === "fatal" || sev === "critical") return "err";
    if (sev === "warning") return "warn";
    return "info";
  }

  async function runUiFleetAlerts() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_alerts",
      args,
      "Inspected live MCU diagnostic alerts",
    )) as EspUiAlertsResult | undefined;
    if (res) {
      uiAlertsResult = res;
      uiAlertsOpen = true;
      feedback = {
        tone: res.ok ? (res.report.warning_count > 0 ? "warn" : "ok") : "err",
        text: `Alerts ${res.verdict}: ${res.report.fatal_count} fatal · ${res.report.critical_count} critical · ${res.report.warning_count} warn`,
      };
    }
  }

  function calibCellCovered(mask: number, row: number, col: number): boolean {
    if (!Number.isFinite(mask) || mask <= 0) return false;
    const bit = BigInt(row * 8 + col);
    return ((BigInt(Math.trunc(mask)) >> bit) & 1n) === 1n;
  }

  async function runUiCalibSession(action: "status" | "start" | "reset") {
    const tab = activeUiTab ?? unifiedUiTabs[0] ?? null;
    if (!tab) {
      feedback = { tone: "warn", text: "Select or add a Device UI target first" };
      return;
    }
    const args: Record<string, unknown> = {
      target_key: tab.key,
      action,
      timeout_ms: 2000,
    };
    const cid = uiCalibSessionCameraId.trim();
    if (cid.length > 0) {
      args.camera_id = cid;
    }
    const verb = action === "start" ? "Started" : action === "reset" ? "Reset" : "Refreshed";
    const res = (await runCall(
      "esp.ui_calib_session",
      args,
      `${verb} guided calibration session on ${tab.label}`,
    )) as EspUiCalibSessionResult | undefined;
    if (res) {
      uiCalibSessionResult = res;
      uiCalibSessionOpen = true;
      const r = res.report;
      feedback = {
        tone: r.session_supported ? "ok" : "warn",
        text: r.session_supported
          ? `Calibration (${r.camera_id}): ${r.state} · ${r.cells_covered}/${r.cells_total} cells · ${r.accepted_shots} shots (${r.progress_pct.toFixed(0)}%)`
          : `Calibration (${r.camera_id}): session endpoint unavailable (showing active intrinsics)`,
      };
    }
  }

  function powerHealthChip(health: EspUiPowerRailHealth): "ok" | "warn" | "err" {
    if (health === "nominal") return "ok";
    if (health === "undervolt_warn") return "warn";
    return "err";
  }

  function poeMeterToken(pct: number): string {
    if (pct >= 85) return "var(--err)";
    if (pct >= 70) return "var(--warn)";
    return "var(--ok)";
  }

  async function runUiPowerRails() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_power_rails",
      args,
      "Inspected live MCU power rails and PoE budget",
    )) as EspUiPowerRailsResult | undefined;
    if (res) {
      uiPowerRailsResult = res;
      uiPowerRailsOpen = true;
      const r = res.report;
      feedback = {
        tone: res.ok ? (r.verdict === "WARN" ? "warn" : "ok") : "err",
        text: `Power Rails ${r.verdict}: ${r.worst_poe_utilization_pct.toFixed(1)}% PoE · ${r.total_faulted_rails} faulted · ${r.total_brownout_events} brownouts`,
      };
    }
  }

  function stageSourceChip(source: EspUiStageProfilerSource): string {
    if (source === "measured") return "info";
    if (source === "spike_logs") return "warn";
    return "neu";
  }

  const STAGE_SERIES_TOKENS = [
    "var(--series-1)",
    "var(--series-2)",
    "var(--series-3)",
    "var(--series-4)",
    "var(--series-5)",
    "var(--series-6)",
    "var(--series-7)",
  ] as const;

  function stageSegmentToken(idx: number, isDominant: boolean, hasSpikes: boolean): string {
    if (isDominant) return hasSpikes ? "var(--err)" : "var(--accent)";
    return STAGE_SERIES_TOKENS[idx % STAGE_SERIES_TOKENS.length] ?? "var(--series-1)";
  }

  async function runUiStageProfiler() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_stage_profiler",
      args,
      "Inspected live MCU multi-stage pipeline profiler and spike attribution",
    )) as EspUiStageProfilerResult | undefined;
    if (res) {
      uiStageProfilerResult = res;
      uiStageProfilerOpen = true;
      const r = res.report;
      const domPct = (r.worst_dominant_share_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? "ok" : "err",
        text: `Stage Profiler ${r.verdict}: dominant ${r.worst_dominant_stage || "none"} (${domPct}%) · ${r.total_spike_count} spikes · worst MAX ${(r.worst_total_max_us / 1000).toFixed(1)}ms`,
      };
    }
  }

  function pacingVerdictChip(verdict: EspUiFramePacingVerdict): string {
    if (verdict === "locked") return "ok";
    if (verdict === "jittery" || verdict === "slipping") return "warn";
    return "err";
  }

  function pacingVerdictLabel(verdict: EspUiFramePacingVerdict): string {
    if (verdict === "locked") return "Locked";
    if (verdict === "jittery") return "Jittery";
    if (verdict === "slipping") return "Slipping";
    return "Stalled";
  }

  function pacingBarToken(verdict: EspUiFramePacingVerdict): string {
    if (verdict === "locked") return "var(--ok)";
    if (verdict === "jittery" || verdict === "slipping") return "var(--warn)";
    return "var(--err)";
  }

  function pacerSourceChip(source: EspUiFramePacerSource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiFramePacer() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_frame_pacer",
      args,
      "Inspected live MCU camera/display frame pacer discipline and VSYNC slips",
    )) as EspUiFramePacerResult | undefined;
    if (res) {
      uiFramePacerResult = res;
      uiFramePacerOpen = true;
      const r = res.report;
      const onTimePct = (r.floor_on_time_permille / 10).toFixed(1);
      const slips =
        r.total_single_slip_frames + r.total_double_slip_frames + r.total_severe_slip_frames;
      feedback = {
        tone: res.ok ? (r.worst_pacing_verdict === "locked" ? "ok" : "warn") : "err",
        text: `Frame Pacer ${pacingVerdictLabel(r.worst_pacing_verdict)} (${r.verdict}): ${onTimePct}% on-time · ${slips} slips (${r.total_severe_slip_frames} severe) · VSYNC ${r.total_vsync_timeout_count}`,
      };
    }
  }

  function memoryHealthChip(health: EspUiMemoryHealth): string {
    if (health === "nominal") return "ok";
    if (health === "tight" || health === "critical") return "warn";
    return "err";
  }

  function memoryHealthLabel(health: EspUiMemoryHealth): string {
    if (health === "nominal") return "Nominal";
    if (health === "tight") return "Tight";
    if (health === "critical") return "Critical";
    return "Exhausted";
  }

  function memoryBarToken(utilPermille: number, warnAt: number, errAt: number): string {
    if (utilPermille >= errAt) return "var(--err)";
    if (utilPermille >= warnAt) return "var(--warn)";
    return "var(--ok)";
  }

  function memorySourceChip(source: EspUiMemoryHeadroomSource): string {
    return source === "measured" ? "info" : "neu";
  }

  function clampPct(pct: number): number {
    if (pct <= 0) return 0;
    if (pct >= 100) return 100;
    return pct;
  }

  async function runUiMemoryHeadroom() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_memory_headroom",
      args,
      "Inspected live MCU SRAM/PSRAM and stack memory headroom",
    )) as EspUiMemoryHeadroomResult | undefined;
    if (res) {
      uiMemoryHeadroomResult = res;
      uiMemoryHeadroomOpen = true;
      const r = res.report;
      const sramPct = (r.worst_sram_util_permille / 10).toFixed(1);
      const psramText =
        r.psram_present_boards > 0
          ? `PSRAM ${(r.worst_psram_util_permille / 10).toFixed(1)}%`
          : "0-PSRAM";
      feedback = {
        tone: res.ok ? (r.worst_health === "nominal" ? "ok" : "warn") : "err",
        text: `Memory Headroom ${memoryHealthLabel(r.worst_health)} (${r.verdict}): SRAM ${sramPct}% · ${psramText} · Stack ${(r.worst_stack_util_permille / 10).toFixed(1)}% · OOM ${r.total_oom_events}`,
      };
    }
  }

  function exposureHealthChip(health: EspUiExposureHealth): string {
    if (health === "nominal") return "ok";
    if (health === "dim_high_gain" || health === "clipped") return "warn";
    return "err";
  }

  function exposureHealthLabel(health: EspUiExposureHealth): string {
    if (health === "nominal") return "Nominal";
    if (health === "dim_high_gain") return "DimHighGain";
    if (health === "clipped") return "Clipped";
    if (health === "budget_limited") return "BudgetLimited";
    return "Faulted";
  }

  function exposureBarToken(health: EspUiExposureHealth, pct: number): string {
    if (health === "faulted" || health === "budget_limited" || pct >= 100) return "var(--err)";
    if (health === "dim_high_gain" || health === "clipped" || pct >= 80) return "var(--warn)";
    return "var(--ok)";
  }

  function exposureSourceChip(source: EspUiExposureSource): string {
    return source === "measured" ? "info" : "neu";
  }

  function fmtGainQ8(gainQ8: number): string {
    return `${(gainQ8 / 256).toFixed(2)}x`;
  }

  async function runUiExposure() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_exposure",
      args,
      "Inspected live MCU camera exposure, gain, and AE budget health",
    )) as EspUiExposureResult | undefined;
    if (res) {
      uiExposureResult = res;
      uiExposureOpen = true;
      const r = res.report;
      feedback = {
        tone: res.ok ? (r.worst_health === "nominal" ? "ok" : "warn") : "err",
        text: `Exposure / AE ${exposureHealthLabel(r.worst_health)} (${r.verdict}): exp MAX ${(r.worst_exposure_max_us / 1000).toFixed(1)}ms · gain ${fmtGainQ8(r.worst_gain_q8_max)} · budget-ex ${r.total_budget_exceeded_frames} · faults ${r.total_fault_frames}`,
      };
    }
  }

  function slaVerdictChip(verdict: EspUiLatencySlaVerdict): string {
    if (verdict === "compliant") return "ok";
    if (verdict === "margin_tight") return "warn";
    return "err";
  }

  function slaVerdictLabel(verdict: EspUiLatencySlaVerdict): string {
    if (verdict === "compliant") return "Compliant";
    if (verdict === "margin_tight") return "MarginTight";
    if (verdict === "breached") return "Breached";
    return "ChronicBreach";
  }

  function slaBarToken(verdict: EspUiLatencySlaVerdict, pct: number): string {
    if (verdict === "breached" || verdict === "chronic_breach" || pct > 100) return "var(--err)";
    if (verdict === "margin_tight" || pct >= 85) return "var(--warn)";
    return "var(--ok)";
  }

  function slaSourceChip(source: EspUiMaxLatencySlaSource): string {
    return source === "measured" ? "info" : "neu";
  }

  function slaActionLabel(action: EspUiLatencySlaAction): string {
    if (action === "none") return "none";
    if (action === "defer_telemetry") return "defer_telemetry";
    if (action === "skip_preview") return "skip_preview";
    if (action === "shed_auxiliary") return "shed_auxiliary";
    return "step_down_mode";
  }

  async function runUiMaxLatencySla() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_max_latency_sla",
      args,
      "Inspected live MCU hard-MAX latency SLA compliance",
    )) as EspUiMaxLatencySlaResult | undefined;
    if (res) {
      uiMaxLatencySlaResult = res;
      uiMaxLatencySlaOpen = true;
      const r = res.report;
      const compPct = (r.floor_compliance_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_sla_verdict === "compliant" ? "ok" : "warn") : "err",
        text: `MAX SLA ${slaVerdictLabel(r.worst_sla_verdict)} (${r.verdict}): ${compPct}% compliance · loop MAX ${(r.worst_loop_window_max_us / 1000).toFixed(1)}/${(r.loop_max_budget_us / 1000).toFixed(1)}ms · breaches ${r.total_breach_frames}`,
      };
    }
  }

  function coreBalanceHealthChip(health: EspUiCoreBalanceHealth): string {
    if (health === "balanced") return "ok";
    if (health === "skewed") return "warn";
    return "err";
  }

  function coreBalanceHealthLabel(health: EspUiCoreBalanceHealth): string {
    if (health === "balanced") return "Balanced";
    if (health === "skewed") return "Skewed";
    if (health === "starved") return "Starved";
    return "Saturated";
  }

  function coreBalanceBarToken(permille: number, health: EspUiCoreBalanceHealth): string {
    if (permille >= 900 || health === "saturated") return "var(--err)";
    if (permille >= 700 || health === "starved" || health === "skewed") return "var(--warn)";
    return "var(--ok)";
  }

  function coreBalanceSourceChip(source: EspUiCoreBalanceSource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiCoreBalance() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_core_balance",
      args,
      "Inspected live MCU SMP dual-core load balance and parallel efficiency",
    )) as EspUiCoreBalanceResult | undefined;
    if (res) {
      uiCoreBalanceResult = res;
      uiCoreBalanceOpen = true;
      const r = res.report;
      const effPct = (r.floor_parallel_efficiency_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_health === "balanced" ? "ok" : "warn") : "err",
        text: `SMP Core Balance ${coreBalanceHealthLabel(r.worst_health)} (${r.verdict}): eff ${effPct}% · C0 MAX ${(r.worst_core0_max_permille / 10).toFixed(1)}% · C1 MAX ${(r.worst_core1_max_permille / 10).toFixed(1)}% · sat ${r.total_saturated_frames} · starved ${r.total_starved_peer_frames}`,
      };
    }
  }

  function rollupVerdictChip(verdict: EspUiRollupVerdict): string {
    if (verdict === "ok") return "ok";
    if (verdict === "warn") return "warn";
    return "err";
  }

  function rollupVerdictLabel(verdict: EspUiRollupVerdict): string {
    if (verdict === "ok") return "OK";
    if (verdict === "warn") return "Warn";
    if (verdict === "degraded") return "Degraded";
    return "Critical";
  }

  function rollupScoreBarToken(verdict: EspUiRollupVerdict, scorePermille: number): string {
    if (verdict === "critical" || verdict === "degraded" || scorePermille < 700) return "var(--err)";
    if (verdict === "warn" || scorePermille < 950) return "var(--warn)";
    return "var(--ok)";
  }

  function rollupSourceChip(source: EspUiHealthRollupSource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiHealthRollup() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_health_rollup",
      args,
      "Inspected live MCU 16-subsystem health rollup",
    )) as EspUiHealthRollupResult | undefined;
    if (res) {
      uiHealthRollupResult = res;
      uiHealthRollupOpen = true;
      const r = res.report;
      const scorePct = (r.floor_health_score_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_overall === "ok" ? "ok" : "warn") : "err",
        text: `Health Rollup ${rollupVerdictLabel(r.worst_overall)} (${r.verdict}): score ${scorePct}% · active ≥${r.floor_active_subsystems}/16 (${r.common_active_subsystem_mask_hex}) · worst ${r.worst_subsystem_tag || "none"}`,
      };
    }
  }

  function dmaHealthChip(health: EspUiDmaBusHealth): string {
    if (health === "clear") return "ok";
    if (health === "contended") return "warn";
    return "err";
  }

  function dmaHealthLabel(health: EspUiDmaBusHealth): string {
    if (health === "clear") return "Clear";
    if (health === "contended") return "Contended";
    if (health === "saturated") return "Saturated";
    return "Underrun";
  }

  function dmaUtilBarToken(health: EspUiDmaBusHealth, utilPermille: number): string {
    if (health === "underrun" || health === "saturated" || utilPermille >= 850) return "var(--err)";
    if (health === "contended" || utilPermille >= 650) return "var(--warn)";
    return "var(--ok)";
  }

  function dmaSourceChip(source: EspUiDmaContentionSource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiDmaContention() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_dma_contention",
      args,
      "Inspected live MCU DMA bus contention & underrun summary",
    )) as EspUiDmaContentionResult | undefined;
    if (res) {
      uiDmaContentionResult = res;
      uiDmaContentionOpen = true;
      const r = res.report;
      const utilPct = (r.worst_bus_util_max_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_health === "clear" ? "ok" : "warn") : "err",
        text: `DMA Bus ${dmaHealthLabel(r.worst_health)} (${r.verdict}): stall P99 ${r.worst_stall_p99_us}µs / MAX ${r.worst_stall_max_us}µs · util ${utilPct}% · underruns ${r.total_underruns} · timeouts ${r.total_timeouts}`,
      };
    }
  }

  function workSchedHealthChip(health: EspUiWorkSchedulerHealth): string {
    if (health === "balanced") return "ok";
    if (health === "deferred") return "warn";
    return "err";
  }

  function workSchedHealthLabel(health: EspUiWorkSchedulerHealth): string {
    if (health === "balanced") return "Balanced";
    if (health === "deferred") return "Deferred";
    if (health === "starvation_override") return "Override";
    return "Overloaded";
  }

  function workSchedSourceChip(source: EspUiWorkSchedulerSource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiWorkScheduler() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_work_scheduler",
      args,
      "Inspected live MCU anti-collision periodic work scheduler",
    )) as EspUiWorkSchedulerResult | undefined;
    if (res) {
      uiWorkSchedulerResult = res;
      uiWorkSchedulerOpen = true;
      const r = res.report;
      feedback = {
        tone: res.ok ? (r.worst_health === "balanced" ? "ok" : "warn") : "err",
        text: `Work Scheduler ${workSchedHealthLabel(r.worst_health)} (${r.verdict}): headroom P50 ≥${r.floor_headroom_p50_us}µs · defer ${r.total_deferrals} · collisions ${r.total_heavy_collisions_avoided} · overrides ${r.total_deadline_overrides}`,
      };
    }
  }

  const BEACON_TEMP_NA = -32768;

  function fleetBeaconsSourceChip(source: EspUiFleetBeaconsSource): string {
    return source === "measured" ? "info" : "neu";
  }

  function formatBeaconTempCx10(tempCx10: number): string {
    if (tempCx10 === BEACON_TEMP_NA) return "n/a";
    return `${(tempCx10 / 10).toFixed(1)}°C`;
  }

  async function runUiFleetBeacons() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_fleet_beacons",
      args,
      "Inspected live MCU fleet health beacons",
    )) as EspUiFleetBeaconsResult | undefined;
    if (res) {
      uiFleetBeaconsResult = res;
      uiFleetBeaconsOpen = true;
      const r = res.report;
      const scorePct = (r.floor_fleet_health_score_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_overall === "ok" ? "ok" : "warn") : "err",
        text: `Fleet Beacons ${rollupVerdictLabel(r.worst_overall)} (${r.verdict}): ${r.total_online_nodes} online · ${r.total_degraded_nodes} deg · ${r.total_critical_nodes} crit · score ${scorePct}% · loop MAX ${r.worst_loop_max_us}µs`,
      };
    }
  }

  function visionComplianceVerdictChip(verdict: EspUiVisionComplianceVerdict): string {
    if (verdict === "pass") return "ok";
    if (verdict === "warn") return "warn";
    return "err";
  }

  function visionComplianceVerdictLabel(verdict: EspUiVisionComplianceVerdict): string {
    if (verdict === "pass") return "Pass";
    if (verdict === "warn") return "Warn";
    return "Fail";
  }

  function visionComplianceScoreToken(verdict: EspUiVisionComplianceVerdict): string {
    if (verdict === "pass") return "var(--ok)";
    if (verdict === "warn") return "var(--warn)";
    return "var(--err)";
  }

  function visionComplianceSourceChip(source: EspUiVisionComplianceSource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiVisionCompliance() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_vision_compliance",
      args,
      "Inspected live MCU unified 6-check vision compliance",
    )) as EspUiVisionComplianceResult | undefined;
    if (res) {
      uiVisionComplianceResult = res;
      uiVisionComplianceOpen = true;
      const r = res.report;
      const scorePct = (r.floor_vision_score_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_overall === "pass" ? "ok" : "warn") : "err",
        text: `Vision Compliance ${visionComplianceVerdictLabel(r.worst_overall)} (${r.verdict}): score ${scorePct}% · mask ${r.common_active_mask_hex} · P/W/F ${r.total_pass_count}/${r.total_warn_count}/${r.total_fail_count}${r.worst_check ? ` · worst ${r.worst_check}` : ""}`,
      };
    }
  }

  function visionBudgetVerdictChip(verdict: EspUiVisionBudgetVerdict): string {
    if (verdict === "on_budget") return "ok";
    if (verdict === "tight") return "warn";
    return "err";
  }

  function visionBudgetVerdictLabel(verdict: EspUiVisionBudgetVerdict): string {
    if (verdict === "on_budget") return "OnBudget";
    if (verdict === "tight") return "Tight";
    return "Overrun";
  }

  function visionBudgetBarToken(verdict: EspUiVisionBudgetVerdict): string {
    if (verdict === "on_budget") return "var(--ok)";
    if (verdict === "tight") return "var(--warn)";
    return "var(--err)";
  }

  function visionBudgetSourceChip(source: EspUiVisionBudgetSource): string {
    return source === "measured" ? "info" : "neu";
  }

  function visionBudgetStageEntries(stages: {
    detect: EspUiVisionBudgetDistWindow;
    pose: EspUiVisionBudgetDistWindow;
    overlay: EspUiVisionBudgetDistWindow;
    encode: EspUiVisionBudgetDistWindow;
    comms: EspUiVisionBudgetDistWindow;
  }): Array<{ name: EspUiVisionBudgetStage; dist: EspUiVisionBudgetDistWindow }> {
    return [
      { name: "detect", dist: stages.detect },
      { name: "pose", dist: stages.pose },
      { name: "overlay", dist: stages.overlay },
      { name: "encode", dist: stages.encode },
      { name: "comms", dist: stages.comms },
    ];
  }

  async function runUiVisionBudget() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_vision_budget",
      args,
      "Inspected live MCU 5-stage vision pipeline budget",
    )) as EspUiVisionBudgetResult | undefined;
    if (res) {
      uiVisionBudgetResult = res;
      uiVisionBudgetOpen = true;
      const r = res.report;
      const utilPct = (r.worst_loop_utilization_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_verdict === "on_budget" ? "ok" : "warn") : "err",
        text: `Vision Budget ${visionBudgetVerdictLabel(r.worst_verdict)} (${r.verdict}): P99 util ${utilPct}% · dom ${r.dominant_stage} · total P99/MAX ${r.worst_total_p99_us}/${r.worst_total_max_us}µs · overruns ${r.total_overrun_frames}/${r.total_window_frames}`,
      };
    }
  }

  function cameraIntegrityVerdictChip(verdict: EspUiCameraIntegrityVerdict): string {
    if (verdict === "clean") return "ok";
    if (verdict === "degraded") return "warn";
    return "err";
  }

  function cameraIntegrityVerdictLabel(verdict: EspUiCameraIntegrityVerdict): string {
    if (verdict === "clean") return "Clean";
    if (verdict === "degraded") return "Degraded";
    return "Faulted";
  }

  function cameraIntegritySourceChip(source: EspUiCameraIntegritySource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiCameraIntegrity() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_camera_integrity",
      args,
      "Inspected live MCU camera capture & relay frame integrity",
    )) as EspUiCameraIntegrityResult | undefined;
    if (res) {
      uiCameraIntegrityResult = res;
      uiCameraIntegrityOpen = true;
      const r = res.report;
      const dropPct = (r.worst_drop_rate_permille / 10).toFixed(1);
      const crcPct = (r.worst_crc_err_rate_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_verdict === "clean" ? "ok" : "warn") : "err",
        text: `Camera Integrity ${cameraIntegrityVerdictLabel(r.worst_verdict)} (${r.verdict}): drop ${dropPct}% · CRC ${crcPct}% · SOF ${r.worst_sof_skip_count} / DMA ${r.worst_dma_underrun_count} / Stale ${r.worst_stale_frame_count} · jitter P99/MAX ${r.worst_jitter_p99_us}/${r.worst_jitter_max_us}µs`,
      };
    }
  }

  function relayLinkVerdictChip(verdict: EspUiRelayLinkVerdict): string {
    if (verdict === "healthy") return "ok";
    if (verdict === "lossy") return "warn";
    return "err";
  }

  function relayLinkVerdictLabel(verdict: EspUiRelayLinkVerdict): string {
    if (verdict === "healthy") return "Healthy";
    if (verdict === "lossy") return "Lossy";
    return "Stalled";
  }

  function relayLinkSourceChip(source: EspUiRelayLinkSource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiRelayLink() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_relay_link",
      args,
      "Inspected live MCU multi-sink relay link health",
    )) as EspUiRelayLinkResult | undefined;
    if (res) {
      uiRelayLinkResult = res;
      uiRelayLinkOpen = true;
      const r = res.report;
      const crcPct = (r.worst_crc_err_rate_permille / 10).toFixed(1);
      const dropPct = (r.worst_drop_rate_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_verdict === "healthy" ? "ok" : "warn") : "err",
        text: `Relay Link ${relayLinkVerdictLabel(r.worst_verdict)} (${r.verdict}): ${r.total_tx_throughput_kbps} kbps · CRC ${crcPct}% · drop ${dropPct}% · sinks ${r.total_enabled_sinks} (stale ${r.total_stale_sinks}) · TX P99/MAX ${r.worst_tx_p99_us}/${r.worst_tx_max_us}µs`,
      };
    }
  }

  function displayHealthVerdictChip(verdict: EspUiDisplayHealthVerdict): string {
    if (verdict === "smooth") return "ok";
    if (verdict === "tearing_risk") return "warn";
    return "err";
  }

  function displayHealthVerdictLabel(verdict: EspUiDisplayHealthVerdict): string {
    if (verdict === "smooth") return "Smooth";
    if (verdict === "tearing_risk") return "TearingRisk";
    return "Underrun";
  }

  function displayHealthSourceChip(source: EspUiDisplayHealthSource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiDisplayHealth() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_display_health",
      args,
      "Inspected live MCU display pipeline commit & VSYNC health",
    )) as EspUiDisplayHealthResult | undefined;
    if (res) {
      uiDisplayHealthResult = res;
      uiDisplayHealthOpen = true;
      const r = res.report;
      const fps = (r.floor_refresh_fps_x10 / 10).toFixed(1);
      const dirtyPct = (r.worst_dirty_area_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_verdict === "smooth" ? "ok" : "warn") : "err",
        text: `Display Health ${displayHealthVerdictLabel(r.worst_verdict)}: ${fps} FPS · dirty ${dirtyPct}% · underrun ${r.total_underrun_count} · VSYNC TO ${r.total_vsync_timeout_count} · VSYNC/Redraw P99 ${r.worst_vsync_wait_p99_us}/${r.worst_redraw_p99_us}µs`,
      };
    }
  }

  function mediaReceiptVerdictChip(verdict: EspUiMediaReceiptVerdict): string {
    if (verdict === "nominal") return "ok";
    if (verdict === "degraded") return "warn";
    return "err";
  }

  function mediaReceiptVerdictLabel(verdict: EspUiMediaReceiptVerdict): string {
    if (verdict === "nominal") return "Nominal";
    if (verdict === "degraded") return "Degraded";
    return "Critical";
  }

  function mediaReceiptSourceChip(source: EspUiMediaReceiptSource): string {
    return source === "measured" ? "info" : "neu";
  }

  function mediaReceiptStageEntries(
    stages: EspUiMediaStages,
  ): Array<{ name: "vision" | "camera" | "relay" | "display"; entry: EspUiMediaStageEntry; detailText: string }> {
    const fmtLatency = (entry: EspUiMediaStageEntry) =>
      entry.present ? `${(entry.detail / 1000).toFixed(2)}ms` : "absent";
    const fmtRate = (entry: EspUiMediaStageEntry) =>
      entry.present ? `${(entry.detail / 10).toFixed(1)}%` : "absent";
    return [
      { name: "vision", entry: stages.vision, detailText: fmtLatency(stages.vision) },
      { name: "camera", entry: stages.camera, detailText: fmtRate(stages.camera) },
      { name: "relay", entry: stages.relay, detailText: fmtRate(stages.relay) },
      { name: "display", entry: stages.display, detailText: fmtLatency(stages.display) },
    ];
  }

  async function runUiMediaReceipt() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_media_receipt",
      args,
      "Inspected live MCU 4-stage media pipeline receipt",
    )) as EspUiMediaReceiptResult | undefined;
    if (res) {
      uiMediaReceiptResult = res;
      uiMediaReceiptOpen = true;
      const r = res.report;
      const scorePct = (r.floor_media_score_permille / 10).toFixed(1);
      const worstMaxMs = (r.worst_total_max_us / 1000).toFixed(2);
      feedback = {
        tone: res.ok ? (r.worst_overall === "nominal" ? "ok" : "warn") : "err",
        text: `Media Receipt ${mediaReceiptVerdictLabel(r.worst_overall)}: ${scorePct}% · active ${r.floor_active_stages}/4 · worst max ${worstMaxMs}ms · CRC ${r.total_crc_errors} · Underrun ${r.total_underruns}`,
      };
    }
  }

  function nodeExecutiveVerdictChip(verdict: EspUiNodeExecutiveVerdict): string {
    if (verdict === "ready") return "ok";
    if (verdict === "degraded") return "warn";
    return "err";
  }

  function nodeExecutiveVerdictLabel(verdict: EspUiNodeExecutiveVerdict): string {
    if (verdict === "ready") return "Ready";
    if (verdict === "degraded") return "Degraded";
    return "Blocked";
  }

  function nodeExecutiveSourceChip(source: EspUiNodeExecutiveSource): string {
    return source === "measured" ? "info" : "neu";
  }

  function nodeExecutiveDomainEntries(
    domains: EspUiNodeExecutiveDomains,
  ): Array<{ name: "vision" | "media" | "runtime" | "platform"; entry: EspUiNodeExecutiveDomainEntry }> {
    return [
      { name: "vision", entry: domains.vision },
      { name: "media", entry: domains.media },
      { name: "runtime", entry: domains.runtime },
      { name: "platform", entry: domains.platform },
    ];
  }

  async function runUiNodeExecutive() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_node_executive",
      args,
      "Inspected live MCU 4-domain node executive receipt",
    )) as EspUiNodeExecutiveResult | undefined;
    if (res) {
      uiNodeExecutiveResult = res;
      uiNodeExecutiveOpen = true;
      const r = res.report;
      const scorePct = (r.floor_executive_score_permille / 10).toFixed(1);
      const worstLatMs = (r.worst_latency_us / 1000).toFixed(2);
      feedback = {
        tone: res.ok ? (r.worst_overall === "ready" ? "ok" : "warn") : "err",
        text: `Executive ${nodeExecutiveVerdictLabel(r.worst_overall)}: ${scorePct}% · active ${r.floor_active_domains}/4 · worst ${worstLatMs}ms · faults ${r.total_fault_events}`,
      };
    }
  }

  function fleetExecutiveVerdictChip(verdict: EspUiFleetExecutiveVerdict): string {
    if (verdict === "ready") return "ok";
    if (verdict === "degraded") return "warn";
    return "err";
  }

  function fleetExecutiveVerdictLabel(verdict: EspUiFleetExecutiveVerdict): string {
    if (verdict === "ready") return "Ready";
    if (verdict === "degraded") return "Degraded";
    return "Blocked";
  }

  function fleetExecutiveSourceChip(source: EspUiFleetExecutiveSource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiFleetExecutive() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_fleet_executive",
      args,
      "Inspected live MCU multi-node fleet executive rollup",
    )) as EspUiFleetExecutiveResult | undefined;
    if (res) {
      uiFleetExecutiveResult = res;
      uiFleetExecutiveOpen = true;
      const r = res.report;
      const scorePct = (r.floor_fleet_score_permille / 10).toFixed(1);
      const worstLatMs = (r.worst_latency_us / 1000).toFixed(2);
      feedback = {
        tone: res.ok ? (r.worst_verdict === "ready" ? "ok" : "warn") : "err",
        text: `Fleet Executive ${fleetExecutiveVerdictLabel(r.worst_verdict)}: ${scorePct}% · R ${r.total_ready_nodes}/D ${r.total_degraded_nodes}/B ${r.total_blocked_nodes}/S ${r.total_stale_nodes} · worst ${worstLatMs}ms`,
      };
    }
  }

  function opsHealthVerdictChip(verdict: EspUiOpsHealthVerdict): string {
    if (verdict === "ready") return "ok";
    if (verdict === "degraded") return "warn";
    return "err";
  }

  function opsHealthVerdictLabel(verdict: EspUiOpsHealthVerdict): string {
    if (verdict === "ready") return "Ready";
    if (verdict === "degraded") return "Degraded";
    return "Critical";
  }

  function opsHealthSourceChip(source: EspUiOpsHealthSource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiOpsHealth() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_ops_health",
      args,
      "Inspected live MCU 4-monitor operations health receipt",
    )) as EspUiOpsHealthResult | undefined;
    if (res) {
      uiOpsHealthResult = res;
      uiOpsHealthOpen = true;
      const r = res.report;
      const scorePct = (r.floor_ops_score_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_overall === "ready" ? "ok" : "warn") : "err",
        text: `Ops Health ${opsHealthVerdictLabel(r.worst_overall)}: ${scorePct}% · ${r.floor_active_monitors}/4 active · R ${r.total_ready_monitors}/D ${r.total_degraded_monitors}/C ${r.total_critical_monitors} · throttle ${r.worst_throttle_level} · brownouts ${r.total_brownouts}`,
      };
    }
  }

  function reliabilityVerdictChip(verdict: EspUiReliabilityVerdict): string {
    if (verdict === "healthy") return "ok";
    if (verdict === "degraded") return "warn";
    return "err";
  }

  function reliabilityVerdictLabel(verdict: EspUiReliabilityVerdict): string {
    if (verdict === "healthy") return "Healthy";
    if (verdict === "degraded") return "Degraded";
    return "Faulted";
  }

  function reliabilitySourceChip(source: EspUiReliabilitySource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiReliability() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_reliability",
      args,
      "Inspected live MCU 3-monitor persistence & reliability receipt",
    )) as EspUiReliabilityResult | undefined;
    if (res) {
      uiReliabilityResult = res;
      uiReliabilityOpen = true;
      const r = res.report;
      const scorePct = (r.floor_reliability_score_permille / 10).toFixed(1);
      const wearPct = (r.worst_wear_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_overall === "healthy" ? "ok" : "warn") : "err",
        text: `Reliability ${reliabilityVerdictLabel(r.worst_overall)}: ${scorePct}% · ${r.floor_active_monitors}/3 active · H ${r.total_healthy_monitors}/D ${r.total_degraded_monitors}/F ${r.total_faulted_monitors} · wear ${wearPct}% · rollbacks ${r.total_rollbacks} · resets ${r.total_unexpected_resets}`,
      };
    }
  }

  function peripheralsHealthVerdictChip(verdict: EspUiPeripheralsHealthVerdict): string {
    if (verdict === "nominal") return "ok";
    if (verdict === "degraded") return "warn";
    return "err";
  }

  function peripheralsHealthVerdictLabel(verdict: EspUiPeripheralsHealthVerdict): string {
    if (verdict === "nominal") return "Nominal";
    if (verdict === "degraded") return "Degraded";
    return "Faulted";
  }

  function peripheralsHealthSourceChip(source: EspUiPeripheralsHealthSource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiPeripheralsHealth() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_peripherals_health",
      args,
      "Inspected live MCU 3-monitor peripherals health receipt",
    )) as EspUiPeripheralsHealthResult | undefined;
    if (res) {
      uiPeripheralsHealthResult = res;
      uiPeripheralsHealthOpen = true;
      const r = res.report;
      const scorePct = (r.floor_peripherals_score_permille / 10).toFixed(1);
      const blurPct = (r.worst_motion_blur_risk_permille / 10).toFixed(1);
      const touchMs = (r.worst_touch_p99_us / 1000).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_overall === "nominal" ? "ok" : "warn") : "err",
        text: `Peripherals ${peripheralsHealthVerdictLabel(r.worst_overall)}: ${scorePct}% · ${r.floor_active_monitors}/3 active · N ${r.total_nominal_monitors}/D ${r.total_degraded_monitors}/F ${r.total_faulted_monitors} · blur ${blurPct}% · touch ${touchMs}ms · I2C err ${r.total_i2c_errors}`,
      };
    }
  }

  function fullNodeHealthVerdictChip(verdict: EspUiFullNodeHealthVerdict): string {
    if (verdict === "nominal") return "ok";
    if (verdict === "degraded") return "warn";
    return "err";
  }

  function fullNodeHealthVerdictLabel(verdict: EspUiFullNodeHealthVerdict): string {
    if (verdict === "nominal") return "Nominal";
    if (verdict === "degraded") return "Degraded";
    return "Faulted";
  }

  function fullNodeHealthSourceChip(source: EspUiFullNodeHealthSource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiFullNodeHealth() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_full_node_health",
      args,
      "Inspected live MCU 7-domain full-node health crown receipt",
    )) as EspUiFullNodeHealthResult | undefined;
    if (res) {
      uiFullNodeHealthResult = res;
      uiFullNodeHealthOpen = true;
      const r = res.report;
      const scorePct = (r.floor_full_score_permille / 10).toFixed(1);
      const domFloorPct = (r.floor_domain_score_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_overall === "nominal" ? "ok" : "warn") : "err",
        text: `Full Node ${fullNodeHealthVerdictLabel(r.worst_overall)}: ${scorePct}% (dom ${domFloorPct}%) · ${r.floor_active_domains}/7 active · N ${r.total_nominal_domains}/D ${r.total_degraded_domains}/F ${r.total_faulted_domains} · faults ${r.total_faults} · worst ${r.worst_domain}`,
      };
    }
  }

  function fullFleetHealthVerdictChip(verdict: EspUiFullFleetHealthVerdict): string {
    if (verdict === "nominal") return "ok";
    if (verdict === "degraded") return "warn";
    return "err";
  }

  function fullFleetHealthVerdictLabel(verdict: EspUiFullFleetHealthVerdict): string {
    if (verdict === "nominal") return "Nominal";
    if (verdict === "degraded") return "Degraded";
    return "Faulted";
  }

  function fullFleetHealthSourceChip(source: EspUiFullFleetHealthSource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiFullFleetHealth() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_full_fleet_health",
      args,
      "Inspected live MCU 7-domain full-fleet health rollup",
    )) as EspUiFullFleetHealthResult | undefined;
    if (res) {
      uiFullFleetHealthResult = res;
      uiFullFleetHealthOpen = true;
      const r = res.report;
      const scorePct = (r.floor_fleet_full_score_permille / 10).toFixed(1);
      feedback = {
        tone: res.ok ? (r.worst_overall === "nominal" ? "ok" : "warn") : "err",
        text: `Full Fleet ${fullFleetHealthVerdictLabel(r.worst_overall)}: ${scorePct}% · ${r.total_nominal_nodes}N/${r.total_degraded_nodes}D/${r.total_faulted_nodes}F/${r.total_stale_nodes}S of ${r.total_nodes} · ${r.floor_union_active_domains}/7 union · faults ${r.total_fleet_faults} · worst ${r.worst_node_id}/${r.worst_domain}`,
      };
    }
  }

  function visionPacingVerdictChip(verdict: EspUiVisionPacingVerdict): string {
    if (verdict === "locked") return "ok";
    if (verdict === "headroom_tight") return "warn";
    return "err";
  }

  function visionPacingVerdictLabel(verdict: EspUiVisionPacingVerdict): string {
    if (verdict === "locked") return "Locked";
    if (verdict === "headroom_tight") return "Headroom Tight";
    return "Slipping";
  }

  function visionPacingActionChip(action: EspUiVisionPacingAction): string {
    if (action === "hold") return "ok";
    if (action === "speed_up") return "info";
    return "err";
  }

  function visionPacingSourceChip(source: EspUiVisionPacingSource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiVisionPacing() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_vision_pacing",
      args,
      "Inspected live MCU vision pacing receipt",
    )) as EspUiVisionPacingResult | undefined;
    if (res) {
      uiVisionPacingResult = res;
      uiVisionPacingOpen = true;
      const r = res.report;
      feedback = {
        tone: res.ok ? (r.worst_overall === "locked" ? "ok" : "warn") : "err",
        text: `Vision Pacing ${visionPacingVerdictLabel(r.worst_overall)}: headroom ${r.floor_headroom_us} us · loop ${r.worst_loop_p99_us}/${r.worst_loop_max_us} us · det ${r.worst_det_p99_us}/${r.worst_det_max_us} us · action ${r.worst_action} · spikes ${r.total_spike_frames}`,
      };
    }
  }

  function computeEfficiencyVerdictChip(verdict: EspUiComputeEfficiencyVerdict): string {
    if (verdict === "optimal") return "ok";
    if (verdict === "bottlenecked") return "warn";
    return "err";
  }

  function computeEfficiencyVerdictLabel(verdict: EspUiComputeEfficiencyVerdict): string {
    if (verdict === "optimal") return "Optimal";
    if (verdict === "bottlenecked") return "Bottlenecked";
    return "Saturated";
  }

  function computeEfficiencyBottleneckChip(tag: EspUiComputeBottleneckTag): string {
    if (tag === "none") return "ok";
    if (tag === "core_sat") return "err";
    return "warn";
  }

  function computeEfficiencySourceChip(source: EspUiComputeEfficiencySource): string {
    return source === "measured" ? "info" : "neu";
  }

  async function runUiComputeEfficiency() {
    const args: Record<string, unknown> = {
      timeout_ms: 2000,
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_compute_efficiency",
      args,
      "Inspected live MCU compute efficiency receipt",
    )) as EspUiComputeEfficiencyResult | undefined;
    if (res) {
      uiComputeEfficiencyResult = res;
      uiComputeEfficiencyOpen = true;
      const r = res.report;
      feedback = {
        tone: res.ok ? (r.worst_overall === "optimal" ? "ok" : "warn") : "err",
        text: `Compute Eff ${computeEfficiencyVerdictLabel(r.worst_overall)}: ${(r.floor_score_permille / 10).toFixed(1)}% · ${r.floor_bus_mode} @ ${r.floor_flash_mhz} MHz · XIP ${r.worst_xip_stall_p99_us}/${r.worst_xip_stall_max_us} us · core ${(r.worst_core_util_p99_permille / 10).toFixed(1)}% · imb ${(r.worst_imbalance_max_permille / 10).toFixed(1)}% · barrier ${r.worst_barrier_wait_p99_us} us · ${r.primary_bottleneck_tag}`,
      };
    }
  }

  async function exportUiGaiaGates() {
    const args: Record<string, unknown> = {
      frames: 6,
      interval_ms: 50,
      timeout_ms: 2500,
      transport: "ethernet",
    };
    if (ctrlScope === "active" && activeUiTab) {
      args.target_keys = [activeUiTab.key];
    }
    const res = (await runCall(
      "esp.ui_export_gates",
      args,
      "Exported Gaia gate JSON bundle",
    )) as EspUiExportGatesResult | undefined;
    if (res) {
      uiExportGatesResult = res;
      feedback = {
        tone: res.ok ? "ok" : "warn",
        text: `Exported ${count(res.exported_files.length, "file")} (${res.passed}/${res.total} PASS) → ${res.out_dir}`,
      };
    }
  }

  const fmtUsMs = (us: number | undefined) =>
    us !== undefined ? `${(us / 1000).toFixed(1)}ms` : "·";

  const fmtLoopUsTriple = (m: EspDeviceMetricsSnapshot | null | undefined) => {
    if (
      !m?.ok ||
      (m.loop_p50_us === undefined &&
        m.loop_p99_us === undefined &&
        m.loop_max_us === undefined)
    ) {
      return "·";
    }
    const f = (us: number | undefined) =>
      us !== undefined ? (us / 1000).toFixed(1) : "·";
    return `${f(m.loop_p50_us)}/${f(m.loop_p99_us)}/${f(m.loop_max_us)}ms`;
  };

  const fleetMaxAlertValue = $derived.by(() => {
    const raw = fleetMaxAlertMs.trim();
    if (!raw) return null;
    const v = Number.parseFloat(raw);
    return Number.isFinite(v) && v > 0 ? v : null;
  });

  const isMaxBreached = (m: EspDeviceMetricsSnapshot | null | undefined): boolean =>
    fleetMaxAlertValue !== null &&
    Boolean(m?.ok) &&
    m?.det_max_us !== undefined &&
    m.det_max_us / 1000 > fleetMaxAlertValue;

  const maxBreachedCount = $derived(
    unifiedUiTabs.filter((tab) => isMaxBreached(uiMetrics[tab.key])).length,
  );

  const metricsFaultLabel = (
    m: { fault?: string | null; health_status?: string | null } | null | undefined,
  ): string | null => {
    if (!m) return null;
    if (m.fault) return m.fault;
    if (
      m.health_status &&
      ["degraded", "fault", "error"].includes(m.health_status.toLowerCase())
    ) {
      return m.health_status;
    }
    return null;
  };

  const formatTabMetrics = (m: EspDeviceMetricsSnapshot | undefined): string => {
    if (!m?.ok) return "";
    const parts: string[] = [];
    if (m.fps !== undefined) parts.push(`${m.fps.toFixed(1)} FPS`);
    if (m.det_avg_us !== undefined) parts.push(`${(m.det_avg_us / 1000).toFixed(1)} ms`);
    if (m.tags_detected !== undefined) parts.push(count(m.tags_detected, "tag"));
    if (m.temp_c !== undefined) parts.push(`${m.temp_c.toFixed(0)}°C`);
    return parts.join(" · ");
  };

  function reloadTunnelFrame() {
    tunnelFrameNonce += 1;
  }
</script>

<Page
  title="USB-Serial MCUs"
  crumb="Atlas /"
  grid="grid-template-columns:340px minmax(0,1fr); grid-template-rows:minmax(0,1fr);"
>
  {#snippet chips()}
    <span class="chip neu" data-esp-ports-count>{count(deviceEntries.length, "port")}</span>
    {#if unifiedUiTabs.length > 0}
      <span class="chip ok" data-esp-tunnels-count>{count(unifiedUiTabs.length, "Device UI")}</span>
    {/if}
    {#if health}
      <span class="chip {health.espflash_ok ? 'ok' : 'warn'}" data-esp-health>
        <span class="dot {health.espflash_ok ? 'ok' : 'warn'}"></span>
        {health.espflash_ok ? (health.espflash_version ?? "espflash ok") : "espflash missing"}
      </span>
    {/if}
    {#if soakGate}
      <span class="chip {soakGate.pass ? 'ok' : 'err'}" data-esp-soak-pill={soakGate.pass ? "pass" : "fail"}>
        <span class="dot {soakGate.pass ? 'ok' : 'err'}"></span>
        Soak {soakGate.pass ? "PASS" : "FAIL"} · {soakPassedBoards}/{soakGate.board_count}
      </span>
    {/if}
    {#if proofBundle}
      <span class="chip {proofBundle.summary.pass ? 'ok' : 'err'}" data-esp-proof-pill={proofBundle.summary.pass ? "pass" : "fail"}>
        <span class="dot {proofBundle.summary.pass ? 'ok' : 'err'}"></span>
        Proof {proofBundle.summary.pass ? "PASS" : "FAIL"} · {count(proofBundle.summary.files.length, "file")}
      </span>
    {/if}
    {#if diagnostics}
      <span
        class="chip {diagnostics.severity === 'ok' ? 'ok' : diagnostics.severity === 'warn' ? 'warn' : 'err'}"
        data-esp-diag-pill={diagnostics.severity}
      >
        <span class="dot {diagnostics.severity === 'ok' ? 'ok' : diagnostics.severity === 'warn' ? 'warn' : 'err'}"></span>
        Diag {diagnostics.severity.toUpperCase()}{diagIssueCount > 0 ? ` · ${diagIssueCount}` : ""}
      </span>
    {/if}
  {/snippet}
  {#snippet actions()}
    <button class="btn sm quiet" disabled={loading} onclick={refresh}>
      <Icon name="retry" />Refresh
    </button>
  {/snippet}

  <div style="display:grid;grid-template-rows:minmax(0,1fr) auto;gap:8px;min-height:0;min-width:0">
    <section class="panel" data-panel="esp-ports">
      <div class="ph">
        <h2>Approved USB-serial ports</h2>
        <span class="grow"></span>
        <span class="kicker">strict 303a + allowlist</span>
      </div>
      <div class="pb flush tbl" style="padding:0;display:flex;flex-direction:column">
        {#if !app.ready}
          <div class="rows"><Skel rows={3} row="tr dev" cells={2} columns="grid-template-columns:minmax(0,1fr) 72px" /></div>
        {:else if deviceEntries.length === 0}
          <div class="pb faint" style="font-size:12px">
            No approved USB-serial MCU ports detected.
          </div>
        {:else}
          <div class="rows">
            {#each deviceEntries as entry (entry.id)}
              {@const watchSummary = espState?.devices[entry.id]?.watch}
              {@const hBoard = health?.boards.find((b) => b.port === entry.port)}
              {@const uiProbe = uiProbes[entry.id]}
              {@const liveTunnel = tunnels.find((t) => t.id === entry.id && t.running)}
              <div
                class="tr link"
                class:sel={entry.id === selectedId}
                style="grid-template-columns:minmax(0,1fr) auto;min-height:36px"
                role="button"
                tabindex="0"
                data-esp-device={entry.id}
                onclick={() => go("mcu", entry.id)}
                onkeydown={(event) => event.key === "Enter" && go("mcu", entry.id)}
              >
                <div style="min-width:0">
                  <div class="ell"><b>{entry.serial}</b> <span class="faint mono">{entry.port}</span></div>
                  <div class="faint ell" style="font-size:11px">{entry.usbId} · {entry.product}</div>
                </div>
                <div style="display:flex;gap:4px;align-items:center">
                  {#if liveTunnel}
                    <span class="chip ok" data-esp-port-ui-live>UI</span>
                  {:else if uiProbe?.responsive}
                    <span
                      class="chip ok"
                      title={uiProbe.rtt_ms !== null ? `HMCU v1 responsive (${uiProbe.rtt_ms.toFixed(1)} ms)` : "HMCU v1 responsive"}
                      data-esp-port-hmcu-ready
                    >
                      HMCU{uiProbe.rtt_ms !== null ? ` ${uiProbe.rtt_ms.toFixed(0)}ms` : ""}
                    </span>
                  {/if}
                  {#if hBoard}
                    <span class="chip {hBoard.readable && hBoard.writable ? 'ok' : 'warn'}">
                      {hBoard.readable ? "r" : "-"}{hBoard.writable ? "w" : "-"}
                    </span>
                  {/if}
                  {#if watchSummary && watchSummary.status !== "stopped"}
                    <span class="chip {watchSummary.status === 'watching' ? 'info' : 'warn'}">{watchSummary.status}</span>
                  {/if}
                  {#if watchSummary?.latest_fault}
                    <span
                      class="chip err"
                      title={watchSummary.latest_fault.detail ?? watchSummary.latest_fault.raw_line}
                      data-esp-port-fault
                    >
                      FAULT: {watchSummary.latest_fault.code}
                    </span>
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    </section>

    <section class="panel" data-panel="esp-manifest">
      <div class="ph">
        <h2>Manifest &amp; fleet flash</h2>
        <span class="grow"></span>
        {#if fleetVerify}
          <span class="chip {fleetVerify.ready ? 'ok' : 'warn'}" data-fleet-ready={fleetVerify.ready ? "yes" : "no"}>
            {fleetVerify.plan.matched_count}/{fleetVerify.plan.image_count} matched
          </span>
        {/if}
      </div>
      <div class="pb" style="display:flex;flex-direction:column;gap:6px">
        <label style="display:flex;flex-direction:column;gap:2px;font-size:11px">
          <span class="muted">Gaia flash-manifest.json</span>
          <input class="inp" type="text" bind:value={manifestPath} placeholder="/path/to/flash-manifest.json" data-esp-manifest />
        </label>
        <div style="display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1fr);gap:6px">
          <label style="display:flex;flex-direction:column;gap:2px;font-size:11px">
            <span class="muted">Image (optional)</span>
            <input class="inp" type="text" bind:value={imageName} placeholder="single-image default" data-esp-image />
          </label>
          <label style="display:flex;flex-direction:column;gap:2px;font-size:11px">
            <span class="muted">Bindings JSON (fleet)</span>
            <input class="inp" type="text" bind:value={bindingsPath} placeholder="/path/to/bindings.json" data-esp-bindings />
          </label>
        </div>
        <label style="display:flex;align-items:center;gap:6px;font-size:11px">
          <input type="checkbox" bind:checked={requireSha256Sums} />
          <span>Require sibling SHA256SUMS verification</span>
        </label>
        <div style="display:flex;gap:6px;flex-wrap:wrap">
          <button class="btn sm" disabled={busy || !manifestPath.trim()} onclick={verifyFleet}>Verify fleet</button>
          <button class="btn sm pri" disabled={busy || !selectedId || !manifestPath.trim()} onclick={() => flashOrRecover(false)}>
            <Icon name="bolt" />Flash selected
          </button>
          <button class="btn sm" disabled={busy || !selectedId || !manifestPath.trim()} onclick={() => flashOrRecover(true)}>
            Recover
          </button>
          <button class="btn sm pri" disabled={busy || !fleetVerify?.ready} onclick={runFleetFlash}>
            Fleet flash
          </button>
          <button
            class="btn sm"
            onclick={() => {
              releaseVerifyOpen = !releaseVerifyOpen;
            }}
            aria-expanded={releaseVerifyOpen}
            title="Verify offline Gaia SHA-256 Merkle release seal + DMCA/DMBH/GSPD blobs before flashing"
            data-esp-release-verify-toggle
          >
            Release Verify {releaseVerifyOpen ? "▴" : "▾"}
          </button>
        </div>
        {#if releaseVerifyOpen}
          <div
            style="display:flex;flex-direction:column;gap:6px;padding-top:6px;border-top:1px solid var(--glass-border)"
            data-esp-release-verify-panel
          >
            <div style="display:grid;grid-template-columns:minmax(0,1.2fr) minmax(0,1fr) auto;gap:6px;align-items:end">
              <label style="display:flex;flex-direction:column;gap:2px;font-size:11px">
                <span class="muted">Gaia release-merkle-seal.json</span>
                <input
                  class="inp mono"
                  type="text"
                  bind:value={releaseSealPath}
                  placeholder="/path/to/release-merkle-seal.json"
                  data-esp-release-seal-path
                />
              </label>
              <label style="display:flex;flex-direction:column;gap:2px;font-size:11px">
                <span class="muted">Expected root (optional 64-hex)</span>
                <input
                  class="inp mono"
                  type="text"
                  bind:value={releaseExpectedRoot}
                  placeholder="64-char SHA-256 Merkle root"
                  data-esp-release-expected-root
                />
              </label>
              <button
                class="btn sm pri"
                disabled={busy || !releaseSealPath.trim()}
                onclick={verifyReleaseSeal}
                data-esp-release-verify-btn
              >
                Verify Seal
              </button>
            </div>
            {#if releasePreflight}
              {@const pf = releasePreflight.preflight}
              <div
                style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;font-size:11px"
                data-esp-release-verify-result
              >
                <span class="chip {pf.pass ? 'ok' : 'err'} mono">
                  {pf.pass ? "PASS" : "FAIL"}
                </span>
                <span class="chip neu mono" title={`merkle_root_sha256: ${pf.seal.merkle_root_sha256}`} data-esp-release-root-pill>
                  root {pf.seal.merkle_root_sha256.slice(0, 16)}…
                </span>
                <span class="chip neu mono" data-esp-release-leaves-pill>
                  {count(pf.seal.leaf_count, "leaf", "leaves")}
                </span>
                {#if pf.dmca}
                  <span class="chip ok mono" title={`CRC-32C ${pf.dmca.crc32c}`} data-esp-release-dmca-pill>
                    DMCA {pf.dmca.width}×{pf.dmca.height} · {pf.dmca.hfov_deg.toFixed(1)}°
                  </span>
                {:else}
                  <span class="chip neu mono" data-esp-release-dmca-pill>DMCA absent</span>
                {/if}
                {#if pf.dmbh}
                  <span class="chip ok mono" title={`CRC-32C ${pf.dmbh.blob_crc32c}`} data-esp-release-dmbh-pill>
                    DMBH slot {pf.dmbh.active_slot} · {pf.dmbh.state}
                  </span>
                {:else}
                  <span class="chip neu mono" data-esp-release-dmbh-pill>DMBH absent</span>
                {/if}
                {#if pf.gspd}
                  <span class="chip ok mono" title={`hdr ${pf.gspd.header_crc32c} / pay ${pf.gspd.payload_crc32c}`} data-esp-release-gspd-pill>
                    GSPD {pf.gspd.total_sectors} sec ({pf.gspd.modified_sectors}M/{pf.gspd.unchanged_sectors}U/{pf.gspd.erased_sectors}E)
                  </span>
                {:else}
                  <span class="chip neu mono" data-esp-release-gspd-pill>GSPD absent</span>
                {/if}
              </div>
            {:else if releasePreflightError}
              <div class="note err" data-esp-release-verify-error>
                {releasePreflightError}
              </div>
            {/if}
          </div>
        {/if}
        {#if fleetVerify}
          <div style="display:flex;flex-direction:column;gap:2px;font-size:11px">
            {#each fleetVerify.plan.entries as entry (entry.image)}
              <div class="ell">
                <span class="chip {entry.status === 'matched' ? 'ok' : 'warn'}">{entry.status}</span>
                <b>{entry.image}</b>
                <span class="faint">{entry.port ? entry.port.path : entry.reason}</span>
              </div>
            {/each}
          </div>
        {/if}
        {#if fleetStatus}
          <div class="note {fleetStatus.status === 'failed' ? 'err' : ''}" data-esp-fleet-status={fleetStatus.status}>
            Fleet job #{fleetStatus.job}: <b>{fleetStatus.status}</b>
            {#if fleetStatus.report}
              · {fleetStatus.report.succeeded}/{fleetStatus.report.total} succeeded
            {:else if fleetStatus.error}
              · {fleetStatus.error}
            {/if}
          </div>
        {/if}
      </div>
    </section>
  </div>

  <div style="display:grid;grid-template-rows:auto auto auto minmax(0,1fr);gap:8px;min-height:0;min-width:0">
    <section class="panel" data-panel="esp-device">
      <div class="ph">
        <h2>{selectedEntry ? selectedEntry.serial : "No MCU selected"}</h2>
        {#if selectedEntry}
          <span class="chip neu mono">{selectedEntry.port}</span>
          <span class="chip neu mono">{selectedEntry.usbId}</span>
        {/if}
        <span class="grow"></span>
        <button class="btn sm" disabled={busy || !selectedId} onclick={probeSelected}>
          <Icon name="chip" />Probe
        </button>
        <button
          class="btn sm {isWatching ? 'quiet' : 'pri'}"
          style="width:94px;justify-content:center"
          disabled={busy || !selectedId}
          onclick={toggleWatch}
          data-esp-watch-toggle
        >
          <Icon name={isWatching ? "stop" : "log"} />{isWatching ? "Stop watch" : "Watch"}
        </button>
      </div>
      <div class="pb" style="display:flex;flex-direction:column;gap:6px">
        {#if feedback}
          <div class="note {feedback.tone === 'err' ? 'err' : feedback.tone === 'warn' ? 'warn' : ''}" data-esp-feedback>
            {feedback.text}
          </div>
        {/if}
        {#if selectedOp}
          <dl class="kv" data-esp-op-status={selectedOp.status}>
            <dt>Last job</dt>
            <dd>
              #{selectedOp.job} · {selectedOp.kind} ·
              <span class="chip {selectedOp.status === 'done' ? 'ok' : selectedOp.status === 'failed' ? 'err' : 'info'}">
                {selectedOp.status}
              </span>
            </dd>
            {#if selectedOp.board}
              <dt>Chip</dt>
              <dd>{selectedOp.board.chip}{selectedOp.board.revision ? ` (${selectedOp.board.revision})` : ""}</dd>
              <dt>Flash / MAC</dt>
              <dd>{selectedOp.board.flash_size ?? "·"} · {selectedOp.board.mac ?? "·"}</dd>
            {/if}
            {#if selectedOp.flash}
              <dt>Flashed</dt>
              <dd>{selectedOp.flash.chip} @ {selectedOp.flash.offset_hex} ({selectedOp.flash.port})</dd>
            {/if}
            {#if selectedOp.recover}
              <dt>Recovered</dt>
              <dd>{selectedOp.recover.chip} @ {selectedOp.recover.offset_hex} (erased &amp; written)</dd>
            {/if}
            {#if selectedOp.error}
              <dt>Error</dt>
              <dd style="white-space:normal;overflow-wrap:anywhere">
                {selectedOp.error}
                {#if selectedOp.needs_manual_boot}
                  <span class="chip warn">Hold BOOT, press RESET, release BOOT</span>
                {/if}
              </dd>
            {/if}
          </dl>
        {:else}
          <div class="faint" style="font-size:12px">
            Select an approved port to probe ROM identity, watch serial logs, or flash a verified Gaia manifest.
          </div>
        {/if}
      </div>
    </section>

    <section class="panel" data-panel="esp-telemetry">
      <div class="ph">
        <h2>Live performance scorecard &amp; soak gate</h2>
        <span class="grow"></span>
        {#if soakGate}
          <span class="chip {soakGate.pass ? 'ok' : 'err'}">
            {soakGate.pass ? "PASS" : "FAIL"} · {count(soakGate.total_lines, "line")}
          </span>
        {/if}
        <span class="kicker">FPS · AVG / P50 / P90 / P99 / MAX (ms)</span>
      </div>
      <div class="pb" style="display:flex;flex-direction:column;gap:8px">
        <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center" data-esp-scorecard>
          <span class="chip {telemetry ? 'ok' : 'neu'}">FPS {fmtNum(telemetry?.fps_avg)}</span>
          <span class="chip neu">Latest {fmtNum(telemetry?.fps_latest)}</span>
          <span class="chip neu">AVG {fmtNum(telemetry?.avg_ms, "ms")}</span>
          <span class="chip neu">P50 {fmtNum(telemetry?.p50_ms, "ms")}</span>
          <span class="chip neu">P90 {fmtNum(telemetry?.p90_ms, "ms")}</span>
          <span class="chip neu">P99 {fmtNum(telemetry?.p99_ms, "ms")}</span>
          <span class="chip neu">MAX {fmtNum(telemetry?.max_ms, "ms")}</span>
          {#if telemetry}
            <span class="faint" style="font-size:11px">{count(telemetry.samples, "sample")}</span>
          {/if}
        </div>
        <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center" data-esp-soak-controls>
          <input
            class="inp"
            style="flex:1;min-width:150px"
            type="text"
            bind:value={captureDir}
            placeholder="Capture dir (optional for fleet capture)"
            data-esp-capture-dir
          />
          <input class="inp" style="width:58px" type="text" bind:value={captureSecs} placeholder="secs" title="Capture timeout (s)" />
          <input class="inp" style="width:58px" type="text" bind:value={minDurationSecs} placeholder="min s" title="Soak min duration (s)" />
          <input class="inp" style="width:72px" type="text" bind:value={maxGapMs} placeholder="gap ms" title="Soak max gap (ms)" />
          <input class="inp" style="width:58px" type="text" bind:value={maxResets} placeholder="rst" title="Proof max resets" />
          <input class="inp" style="width:62px" type="text" bind:value={minFps} placeholder="fps" title="Proof min FPS (optional)" />
          <input class="inp" style="width:130px" type="text" bind:value={proofOutDir} placeholder="Proof out dir (opt)" title="Proof bundle output directory" data-esp-proof-out />
          <button class="btn sm" disabled={busy || deviceEntries.length === 0} onclick={runFleetCapture}>Capture fleet</button>
          <button class="btn sm pri" disabled={busy || !effectiveCaptureDir} onclick={runSoakGate}>Soak gate</button>
          <button class="btn sm" disabled={busy || !effectiveCaptureDir} onclick={runBenchTable} data-esp-bench-btn>Bench table</button>
          <button class="btn sm" disabled={busy || !effectiveCaptureDir} onclick={runDiagnostics} data-esp-diag-btn>Diagnostics</button>
          <button class="btn sm pri" disabled={busy || !effectiveCaptureDir} onclick={runProofBundle} data-esp-proof-btn>
            <Icon name="bundle" />Export proof
          </button>
        </div>
        {#if captureStatus}
          <div class="note {captureStatus.status === 'failed' ? 'err' : ''}" data-esp-capture-status={captureStatus.status}>
            Capture job #{captureStatus.job}: <b>{captureStatus.status}</b>
            {#if captureStatus.summary}
              · {captureStatus.summary.boards.length} board(s), {captureStatus.summary.total_lines} lines → <span class="mono">{captureStatus.out_dir}</span>
            {:else if captureStatus.error}
              · {captureStatus.error}
            {:else}
              · <span class="mono">{captureStatus.out_dir}</span>
            {/if}
          </div>
        {/if}
        {#if proofBundle}
          <div class="note {proofBundle.summary.pass ? '' : 'err'}" data-esp-proof-status={proofBundle.summary.pass ? "pass" : "fail"}>
            Proof bundle: <b>{proofBundle.summary.pass ? "PASS" : "FAIL"}</b>
            · {count(proofBundle.summary.files.length, "file")} SHA-256 verified
            · {count(proofBundle.summary.total_resets, "reset")}
            → <span class="mono">{proofBundle.out_dir}</span>
            {#if proofBundle.summary.failures && proofBundle.summary.failures.length > 0}
              · {proofBundle.summary.failures[0]}
            {/if}
          </div>
        {/if}
        {#if benchTable}
          <div class="tbl" style="font-size:11px" data-esp-bench-table>
            <div class="tr h" style="grid-template-columns:minmax(0,1.4fr) 74px 66px 52px 58px 58px 58px 58px 58px 42px 56px">
              <div>Board / Serial</div>
              <div>Port</div>
              <div>Source</div>
              <div>FPS</div>
              <div>AVG</div>
              <div>P50</div>
              <div>P90</div>
              <div>P99</div>
              <div>MAX</div>
              <div>Tags</div>
              <div>Heap</div>
            </div>
            {#each benchTable.rows as row (row.serial + row.port)}
              <div class="tr" style="grid-template-columns:minmax(0,1.4fr) 74px 66px 52px 58px 58px 58px 58px 58px 42px 56px;min-height:24px">
                <div class="ell mono">{row.bound_image ? `${row.bound_image} (${row.serial})` : row.serial}</div>
                <div class="ell mono">{row.port.replace(/^\/dev\//, "")}</div>
                <div>{row.source}</div>
                <div class="mono">{fmtNum(row.fps_avg)}</div>
                <div class="mono">{fmtNum(row.avg_ms)}</div>
                <div class="mono">{fmtNum(row.p50_ms)}</div>
                <div class="mono">{fmtNum(row.p90_ms)}</div>
                <div class="mono">{fmtNum(row.p99_ms)}</div>
                <div class="mono">{fmtNum(row.max_ms)}</div>
                <div class="mono">{row.tags_latest ?? "·"}</div>
                <div class="mono">{fmtHeap(row.heap_bytes)}</div>
              </div>
            {/each}
          </div>
        {/if}
        {#if soakGate}
          <div style="display:flex;flex-direction:column;gap:4px;font-size:11px" data-esp-soak-boards>
            {#each soakGate.boards as board (board.serial + board.port)}
              <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center">
                <span class="chip {board.pass ? 'ok' : 'err'}">{board.pass ? "PASS" : "FAIL"}</span>
                <b class="mono">{board.serial}</b>
                <span class="faint">{board.duration_ms}ms · gap {board.max_gap_ms}ms</span>
                {#if board.telemetry}
                  <span class="mono">
                    FPS {fmtNum(board.telemetry.fps_avg)} · AVG {fmtNum(board.telemetry.avg_ms, "ms")} · P50 {fmtNum(board.telemetry.p50_ms, "ms")} · P90 {fmtNum(board.telemetry.p90_ms, "ms")} · P99 {fmtNum(board.telemetry.p99_ms, "ms")} · MAX {fmtNum(board.telemetry.max_ms, "ms")}
                  </span>
                {/if}
                {#if board.failures && board.failures.length > 0}
                  <span class="chip err">{board.failures[0]}</span>
                {/if}
              </div>
            {/each}
          </div>
        {/if}
        {#if diagnostics}
          <div style="display:flex;flex-direction:column;gap:4px;font-size:11px" data-esp-diag-findings>
            {#each diagnostics.boards as board (board.serial + board.port)}
              <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center">
                <span class="chip {board.severity === 'ok' ? 'ok' : board.severity === 'warn' ? 'warn' : 'err'}">
                  Diag {board.severity.toUpperCase()}
                </span>
                <b class="mono">{board.serial}</b>
                <span class="faint mono">
                  rst {board.reset_count} · ur {board.underrun_events} · drp {board.drop_events}
                  {#if board.peak_die_c !== undefined} · die {board.peak_die_c.toFixed(1)}C{/if}
                  {#if board.heap_drop_bytes !== undefined && board.heap_drop_bytes > 0} · heap -{fmtHeap(board.heap_drop_bytes)}{/if}
                  {#if board.p99_ms !== undefined} · P99 {fmtNum(board.p99_ms, "ms")}{/if}
                  {#if board.max_ms !== undefined} · MAX {fmtNum(board.max_ms, "ms")}{/if}
                </span>
                {#if board.findings && board.findings.length > 0}
                  {#each board.findings as f (f.category + f.message)}
                    <span class="chip {f.severity === 'fail' ? 'err' : 'warn'}">{f.category}: {f.message}</span>
                  {/each}
                {/if}
              </div>
            {/each}
          </div>
        {/if}
      </div>
    </section>

    <section class="panel" data-panel="esp-proof-history">
      <div class="ph">
        <h2>Proof history &amp; compare</h2>
        <span class="grow"></span>
        <span class="chip neu" data-esp-proof-history-count>{count(proofBundles.length, "bundle")}</span>
        {#if proofDiffResult}
          <span class="chip {proofDiffResult.pass ? 'ok' : 'err'}" data-esp-proof-diff-pill={proofDiffResult.pass ? "pass" : "regression"}>
            <span class="dot {proofDiffResult.pass ? 'ok' : 'err'}"></span>
            Diff {proofDiffResult.pass ? "PASS" : "REGRESSION"}
          </span>
        {/if}
        <button class="btn sm quiet" disabled={busy} onclick={loadProofHistory} data-esp-proof-reload>
          <Icon name="retry" />List
        </button>
      </div>
      <div class="pb" style="display:flex;flex-direction:column;gap:6px">
        {#if proofBundles.length === 0}
          <div class="faint" style="font-size:11px">
            No saved proof bundles yet. Click Export proof above to create and verify one.
          </div>
        {:else}
          <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center" data-esp-proof-compare-controls>
            <select
              class="sel"
              style="flex:1;min-width:160px"
              bind:value={baselineBundle}
              title="Baseline proof bundle"
              data-esp-proof-baseline
            >
              {#each proofBundles as b (b.path)}
                <option value={b.path}>{bundleOptionLabel(b)}</option>
              {/each}
            </select>
            <span class="faint" style="font-size:11px">vs</span>
            <select
              class="sel"
              style="flex:1;min-width:160px"
              bind:value={candidateBundle}
              title="Candidate proof bundle"
              data-esp-proof-candidate
            >
              {#each proofBundles as b (b.path)}
                <option value={b.path}>{bundleOptionLabel(b)}</option>
              {/each}
            </select>
            <input
              class="inp"
              style="width:66px"
              type="text"
              bind:value={maxFpsDropPct}
              placeholder="fps% ↓"
              title="Max FPS drop % cap"
              data-esp-diff-fps-cap
            />
            <input
              class="inp"
              style="width:66px"
              type="text"
              bind:value={maxP99GrowthPct}
              placeholder="p99% ↑"
              title="Max P99 growth % cap"
              data-esp-diff-p99-cap
            />
            <button
              class="btn sm"
              disabled={busy || !candidateBundle}
              onclick={runProofVerify}
              data-esp-proof-verify-btn
            >
              Verify
            </button>
            <button
              class="btn sm pri"
              disabled={busy || !baselineBundle || !candidateBundle}
              onclick={runProofDiff}
              data-esp-proof-diff-btn
            >
              Diff
            </button>
            <button
              class="btn sm"
              disabled={busy || !candidateBundle}
              onclick={runExportGaia}
              data-esp-proof-gaia-btn
            >
              Export Gaia JSON
            </button>
            <button
              class="btn sm"
              disabled={busy || !candidateBundle}
              onclick={runHtmlReport}
              data-esp-proof-html-btn
            >
              HTML Report
            </button>
            <button
              class="btn sm"
              disabled={busy || !candidateBundle}
              onclick={runArchive}
              data-esp-proof-archive-btn
            >
              Archive (.tar)
            </button>
          </div>
        {/if}
        <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center" data-esp-proof-archive-tools>
          <input
            class="inp"
            style="flex:1;min-width:160px"
            type="text"
            bind:value={archivePath}
            placeholder="Archive .tar path"
            title="POSIX ustar proof archive path"
            data-esp-proof-archive-path
          />
          <input
            class="inp"
            style="flex:1;min-width:140px"
            type="text"
            bind:value={extractOutDir}
            placeholder="Extract target dir"
            title="Empty directory for verified extraction"
            data-esp-proof-extract-dir
          />
          <button
            class="btn sm"
            disabled={busy || !archivePath.trim()}
            onclick={runArchiveVerify}
            data-esp-proof-archive-verify-btn
          >
            Verify Archive
          </button>
          <button
            class="btn sm"
            disabled={busy || !archivePath.trim() || !extractOutDir.trim()}
            onclick={runArchiveExtract}
            data-esp-proof-archive-extract-btn
          >
            Extract Archive
          </button>
        </div>
        {#if archiveVerifyResult}
          <div class="note {archiveVerifyResult.archive.pass ? '' : 'err'}" data-esp-proof-archive-verify-status>
            Verify Archive: <b>{archiveVerifyResult.archive.pass ? "PASS" : "FAIL"}</b>
            · {count(archiveVerifyResult.archive.entry_count, "entry")}
            · <span class="mono">sha256:{archiveVerifyResult.archive.sha256.slice(0, 16)}</span>
            · <span class="mono">{archiveVerifyResult.archive.archive_path}</span>
          </div>
        {/if}
        {#if archiveExtractResult}
          <div class="note {archiveExtractResult.extraction.pass ? '' : 'err'}" data-esp-proof-archive-extract-status>
            Extract Archive: <b>{archiveExtractResult.extraction.pass ? "PASS" : "FAIL"}</b>
            · {count(archiveExtractResult.extraction.extracted_count, "file")} verified
            → <span class="mono">{archiveExtractResult.extraction.out_dir}</span>
          </div>
        {/if}
        {#if gaiaExportResult}
          <div class="note {gaiaExportResult.gaia_proof.pass ? '' : 'warn'}" data-esp-proof-gaia-status>
            Gaia hardware proof: <b>{gaiaExportResult.gaia_proof.pass ? "PASS" : "FAIL"}</b>
            · {count(gaiaExportResult.gaia_proof.device_count, "device")}
            · {count(Object.keys(gaiaExportResult.gaia_proof.sha256_checksums).length, "checksum")}
            → <span class="mono">{gaiaExportResult.out_file}</span>
          </div>
        {/if}
        {#if htmlReportResult}
          <div class="note {htmlReportResult.report.pass ? '' : 'warn'}" data-esp-proof-html-status>
            HTML report: <b>{htmlReportResult.report.pass ? "PASS" : "FAIL"}</b>
            · {fmtHeap(htmlReportResult.report.size_bytes)}
            · {count(htmlReportResult.report.file_count, "file")} verified
            → <span class="mono">{htmlReportResult.out_file}</span>
          </div>
        {/if}
        {#if archiveResult}
          <div class="note {archiveResult.archive.pass ? '' : 'warn'}" data-esp-proof-archive-status>
            Archive (.tar): <b>{archiveResult.archive.pass ? "PASS" : "FAIL"}</b>
            · {count(archiveResult.archive.entry_count, "entry")}
            · {fmtHeap(archiveResult.archive.size_bytes)}
            · <span class="mono">sha256:{archiveResult.archive.sha256.slice(0, 16)}</span>
            → <span class="mono">{archiveResult.out_file}</span>
          </div>
        {/if}
        {#if proofVerifyResult}
          <div class="note {proofVerifyResult.summary.pass ? '' : 'err'}" data-esp-proof-verify-status>
            Verify: <b>{proofVerifyResult.summary.pass ? "PASS" : "FAIL"}</b>
            · {count(proofVerifyResult.summary.files.length, "file")} SHA-256 verified
            · {count(proofVerifyResult.summary.total_resets, "reset")}
            · <span class="mono">{proofVerifyResult.bundle_dir}</span>
          </div>
        {/if}
        {#if proofDiffResult}
          <div class="tbl" style="font-size:11px" data-esp-proof-diff-table>
            <div class="tr h" style="grid-template-columns:minmax(0,1.2fr) 68px 86px 86px 82px 82px 86px 82px 58px 82px 74px">
              <div>Board / Serial</div>
              <div>Status</div>
              <div>FPS</div>
              <div>AVG</div>
              <div>P50</div>
              <div>P90</div>
              <div>P99</div>
              <div>MAX</div>
              <div>Tags</div>
              <div>Heap</div>
              <div>Verdict</div>
            </div>
            {#each proofDiffResult.rows as row (row.serial + (row.candidate_port ?? row.baseline_port ?? ""))}
              <div class="tr" style="grid-template-columns:minmax(0,1.2fr) 68px 86px 86px 82px 82px 86px 82px 58px 82px 74px;min-height:24px">
                <div class="ell mono">{row.bound_image ? `${row.bound_image} (${row.serial})` : row.serial}</div>
                <div class="ell">{row.status}</div>
                <div class="mono" title={fmtFloatDeltaTitle(row.fps)}>{fmtFloatDelta(row.fps)}</div>
                <div class="mono" title={fmtFloatDeltaTitle(row.avg_ms, "ms")}>{fmtFloatDelta(row.avg_ms)}</div>
                <div class="mono" title={fmtFloatDeltaTitle(row.p50_ms, "ms")}>{fmtFloatDelta(row.p50_ms)}</div>
                <div class="mono" title={fmtFloatDeltaTitle(row.p90_ms, "ms")}>{fmtFloatDelta(row.p90_ms)}</div>
                <div class="mono" title={fmtFloatDeltaTitle(row.p99_ms, "ms")}>{fmtFloatDelta(row.p99_ms)}</div>
                <div class="mono" title={fmtFloatDeltaTitle(row.max_ms, "ms")}>{fmtFloatDelta(row.max_ms)}</div>
                <div class="mono">{fmtIntDelta(row.tags)}</div>
                <div class="mono">{fmtHeapDelta(row.heap_bytes)}</div>
                <div>
                  <span class="chip {row.pass ? 'ok' : 'err'}">{row.pass ? "PASS" : "REGR"}</span>
                </div>
              </div>
            {/each}
          </div>
          {#if allDiffRegressions.length > 0}
            <div class="note err" data-esp-proof-diff-regressions>
              {allDiffRegressions.join(" · ")}
            </div>
          {/if}
        {/if}
      </div>
    </section>

    <section class="panel" data-panel="esp-ui-tunnel">
      <div class="ph">
        <h2>Device Web UI (HMCU USB-UART &amp; Direct IP)</h2>
        <span class="grow"></span>
        {#if activeTunnel}
          <span class="chip {activeTunnel.running ? 'ok' : 'warn'}" data-esp-tunnel-state>
            {activeTunnel.running ? "HMCU ONLINE" : "STOPPED"}
          </span>
          <span class="chip neu mono" data-esp-tunnel-rtt>
            RTT {activeTunnel.rtt_ms !== null ? `${activeTunnel.rtt_ms.toFixed(1)}ms` : "—"}
          </span>
          <span class="kicker">{count(unifiedUiTabs.length, "board UI")}</span>
        {:else if activeDirectTarget}
          <span class="chip info" data-esp-direct-state>DIRECT HTTP</span>
          <span class="chip neu mono">{activeDirectTarget.host}:{activeDirectTarget.port}</span>
          <span class="kicker">{count(unifiedUiTabs.length, "board UI")}</span>
        {:else}
          <span class="kicker">HMCU v1 loopback proxy + RFC1918/link-local HTTP</span>
        {/if}
      </div>
      <div class="pb" style="display:flex;flex-direction:column;gap:8px">
        <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center" data-esp-tunnel-controls>
          <select
            class="inp"
            style="width:154px"
            bind:value={tunnelTransport}
            title="Device Web UI transport"
            data-esp-tunnel-transport
          >
            <option value="serial">USB-Serial (HMCU)</option>
            <option value="unix">Unix Socket (HMCU)</option>
            <option value="direct">Direct LAN / USB-NCM</option>
          </select>

          {#if tunnelTransport === "serial"}
            <input
              class="inp"
              style="width:98px"
              type="text"
              bind:value={tunnelBaud}
              placeholder="115200"
              title="Serial baud rate (9600..=4000000)"
              data-esp-tunnel-baud
            />
            <span class="kicker mono">
              {selectedEntry ? `${selectedEntry.port} (${selectedEntry.usbId})` : "Select a USB-serial MCU"}
            </span>
            {#if selectedProbe?.responsive}
              <span class="chip ok mono" data-esp-selected-hmcu-ready>
                HMCU ready{selectedProbe.rtt_ms !== null ? ` · ${selectedProbe.rtt_ms.toFixed(1)}ms` : ""}
              </span>
            {/if}
            <input
              class="inp"
              style="width:82px"
              type="text"
              bind:value={tunnelBindPort}
              placeholder="port (auto)"
              title="Optional local loopback port (blank = ephemeral)"
              data-esp-tunnel-port
            />
            <button
              class="btn sm"
              disabled={busy || !selectedId}
              onclick={probeUiTunnel}
              title="Send one non-intrusive HMCU PING (300 ms timeout) on an idle port"
              data-esp-tunnel-probe
            >
              Probe HMCU
            </button>
            <button
              class="btn sm"
              disabled={busy || deviceEntries.length === 0}
              onclick={probeAllIdlePorts}
              title="Non-intrusively probe every idle allowlisted USB-serial port (skips watched/active ports)"
              data-esp-tunnel-probe-all
            >
              Probe All Idle Ports
            </button>
            <button
              class="btn sm pri"
              disabled={busy || !selectedId}
              onclick={startUiTunnel}
              data-esp-tunnel-start
            >
              {selectedProbe?.responsive ? "Open Device Web UI" : "Start UI Tunnel"}
            </button>
          {:else if tunnelTransport === "unix"}
            <input
              class="inp"
              style="flex:1;min-width:180px"
              type="text"
              bind:value={tunnelUnixSocket}
              placeholder="/tmp/device-hmcu.sock"
              title="Unix domain socket path for HMCU v1 tunnel"
              data-esp-tunnel-unix
            />
            <input
              class="inp"
              style="width:82px"
              type="text"
              bind:value={tunnelBindPort}
              placeholder="port (auto)"
              title="Optional local loopback port (blank = ephemeral)"
              data-esp-tunnel-port
            />
            <button
              class="btn sm"
              disabled={busy || !tunnelUnixSocket.trim()}
              onclick={probeUiTunnel}
              data-esp-tunnel-probe
            >
              Probe HMCU
            </button>
            <button
              class="btn sm pri"
              disabled={busy || !tunnelUnixSocket.trim()}
              onclick={startUiTunnel}
              data-esp-tunnel-start
            >
              Start UI Tunnel
            </button>
          {:else}
            <input
              class="inp"
              style="flex:1;min-width:180px"
              type="text"
              bind:value={directUrl}
              placeholder="http://10.42.0.2/ or 192.168.1.50:8080"
              title="On-device RFC 1918 / link-local / loopback HTTP endpoint"
              data-esp-direct-url
            />
            <input
              class="inp"
              style="width:132px"
              type="text"
              bind:value={directLabel}
              placeholder="Label (optional)"
              title="Optional tab label for this board"
              data-esp-direct-label
            />
            <button
              class="btn sm pri"
              disabled={busy || !directUrl.trim()}
              onclick={addDirectUiTarget}
              data-esp-direct-add
            >
              Attach Device UI
            </button>
          {/if}

          <button
            class="btn sm"
            disabled={busy}
            onclick={scanUsbNcmLan}
            title="Read-only scan of USB-NCM / local interfaces via GET /v1/health (zero sudo)"
            data-esp-net-discover-btn
          >
            Scan USB-NCM / LAN
          </button>

          <button
            class="btn sm"
            disabled={busy}
            onclick={() => copyOrExportFleetReport(false)}
            title="Capture live multi-board metrics & faults as a Markdown incident report and copy to clipboard"
            data-esp-fleet-report-copy
          >
            Copy Fleet Report
          </button>

          {#if activeTunnel}
            <button
              class="btn sm"
              disabled={busy}
              onclick={() => stopUiTunnel(activeTunnel.id)}
              data-esp-tunnel-stop
            >
              Stop
            </button>
          {:else if activeDirectTarget}
            <button
              class="btn sm"
              disabled={busy}
              onclick={() => removeDirectUiTarget(activeDirectTarget.id)}
              data-esp-direct-remove
            >
              Detach
            </button>
          {/if}
          {#if activeUiTab}
            <button
              class="btn sm"
              disabled={busy}
              onclick={refreshUiFleetSnapshot}
              title="Refresh live /v1/metrics and /v1/outputs across all attached boards"
              data-esp-fleet-metrics-refresh
            >
              Metrics
            </button>
            <button
              class="btn sm"
              onclick={reloadTunnelFrame}
              data-esp-tunnel-reload
            >
              Reload
            </button>
            <a
              class="btn sm"
              href={activeUiTab.url}
              target="_blank"
              rel="noopener noreferrer"
              data-esp-tunnel-open
            >
              Open in Tab
            </a>
          {/if}
        </div>

        {#if uiNetDiscover}
          <div style="display:flex;flex-direction:column;gap:4px" data-esp-net-discover-results>
            <div style="display:flex;gap:6px;align-items:center;font-size:11px">
              <span class="kicker">
                USB-NCM / LAN scan: {count(uiNetDiscover.endpoints.length, "endpoint")} found
                ({uiNetDiscover.candidates_probed} probed · {uiNetDiscover.interfaces_scanned} iface)
              </span>
            </div>
            {#if uiNetDiscover.endpoints.length > 0}
              <div class="tbl" style="font-size:11px">
                {#each uiNetDiscover.endpoints as ep (ep.url)}
                  {@const epFault = metricsFaultLabel(ep)}
                  <div
                    class="tr"
                    style="grid-template-columns:auto minmax(0,1fr) auto auto auto;min-height:28px;align-items:center"
                    data-esp-discovered-endpoint={ep.url}
                  >
                    <div style="display:flex;gap:4px;align-items:center">
                      <span class="chip {ep.is_mcu_runtime ? 'ok' : 'info'}">
                        {ep.is_mcu_runtime ? "MCU" : "HOST"}
                      </span>
                      {#if epFault}
                        <span class="chip err" title={ep.fault_detail ?? epFault} data-esp-discovered-fault={ep.url}>
                          FAULT: {epFault}
                        </span>
                      {/if}
                    </div>
                    <div class="ell mono">
                      <b>{ep.service ?? ep.host}</b>
                      {#if ep.version}<span class="faint"> v{ep.version}</span>{/if}
                      {#if ep.runtime}<span class="faint"> · {ep.runtime}</span>{/if}
                      <span class="faint"> · {ep.url}</span>
                    </div>
                    <div class="mono faint">{ep.source}</div>
                    <div class="mono">{ep.rtt_ms.toFixed(1)}ms</div>
                    <div>
                      <button
                        class="btn sm pri"
                        disabled={busy}
                        onclick={() => attachDiscoveredEndpoint(ep)}
                        data-esp-discovered-attach={ep.url}
                      >
                        Attach
                      </button>
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          </div>
        {/if}

        {#if unifiedUiTabs.length > 0}
          <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center" data-esp-tunnel-tabs>
            {#each unifiedUiTabs as tab (tab.key)}
              {@const tm = uiMetrics[tab.key]}
              {@const summary = formatTabMetrics(tm)}
              {@const tabFault = metricsFaultLabel(tm)}
              {@const tabMaxBreach = isMaxBreached(tm)}
              <button
                class="btn sm {activeUiTab?.key === tab.key ? 'pri' : ''}"
                onclick={() => {
                  selectedUiTabKey = tab.key;
                }}
                data-esp-ui-tab={tab.key}
              >
                <span>[{tab.kind === "tunnel" ? "HMCU" : "IP"}] {tab.label}</span>
                {#if tabFault}
                  <span
                    class="chip err"
                    style="margin-left:6px"
                    title={tm?.fault_detail ?? tabFault}
                    data-esp-ui-tab-fault={tab.key}
                  >
                    FAULT: {tabFault}
                  </span>
                {:else if summary}
                  <span class="mono" style="opacity:0.88;margin-left:6px" data-esp-ui-tab-metrics={tab.key}>
                    {summary}
                  </span>
                {/if}
                {#if tabMaxBreach && tm?.det_max_us !== undefined}
                  <span
                    class="chip warn mono"
                    style="margin-left:6px"
                    title={`MAX latency ${fmtUsMs(tm.det_max_us)} exceeded ${fleetMaxAlertValue?.toFixed(1)}ms ceiling`}
                    data-esp-ui-tab-max-alert={tab.key}
                  >
                    MAX! {fmtUsMs(tm.det_max_us)}
                  </span>
                {/if}
              </button>
            {/each}
            <span class="grow"></span>
            <span class="kicker">MAX ceiling (ms)</span>
            <input
              class="inp"
              style="width:72px"
              type="text"
              bind:value={fleetMaxAlertMs}
              placeholder="33.3"
              title="Live worst-case MAX latency alert threshold in milliseconds (blank disables)"
              data-esp-fleet-max-ceiling
            />
            {#if maxBreachedCount > 0}
              <span class="chip warn mono" data-esp-fleet-max-breach-count>
                MAX! {maxBreachedCount}/{unifiedUiTabs.length}
              </span>
            {/if}
          </div>

          {#if Object.keys(uiMetrics).length > 0}
            <div class="tbl" style="font-size:11px" data-esp-ui-fleet-table>
              <div
                class="tr h"
                style="grid-template-columns:minmax(0,1.2fr) 54px 104px 56px 58px 56px 56px 56px 70px 108px 46px 50px 50px"
              >
                <div>Board UI</div>
                <div>Link</div>
                <div>Status / RT</div>
                <div>FPS</div>
                <div>det AVG</div>
                <div>det P50</div>
                <div>det P90</div>
                <div>det P99</div>
                <div>det MAX</div>
                <div>Loop P50/P99/MAX</div>
                <div>Tags</div>
                <div>CPU</div>
                <div>Temp</div>
              </div>
              {#each unifiedUiTabs as tab (tab.key)}
                {@const m = uiMetrics[tab.key]}
                {@const rowFault = metricsFaultLabel(m)}
                {@const rowMaxBreach = isMaxBreached(m)}
                <div
                  class="tr link"
                  class:sel={activeUiTab?.key === tab.key}
                  style="grid-template-columns:minmax(0,1.2fr) 54px 104px 56px 58px 56px 56px 56px 70px 108px 46px 50px 50px;min-height:24px"
                  role="button"
                  tabindex="0"
                  onclick={() => {
                    selectedUiTabKey = tab.key;
                  }}
                  onkeydown={(event) => {
                    if (event.key === "Enter") selectedUiTabKey = tab.key;
                  }}
                  data-esp-ui-fleet-row={tab.key}
                >
                  <div class="ell mono">{tab.label}</div>
                  <div>
                    <span class="chip {tab.kind === 'tunnel' ? 'ok' : 'info'}">
                      {tab.kind === "tunnel" ? "HMCU" : "IP"}
                    </span>
                  </div>
                  <div class="ell">
                    {#if rowFault}
                      <span class="chip err" title={m?.fault_detail ?? rowFault} data-esp-ui-fleet-fault={tab.key}>
                        FAULT: {rowFault}
                      </span>
                    {:else}
                      <span class="mono">{m?.runtime ?? (m?.is_mcu_runtime ? "no_std" : "·")}</span>
                    {/if}
                  </div>
                  <div class="mono">{m?.ok && m.fps !== undefined ? m.fps.toFixed(1) : "·"}</div>
                  <div class="mono">{m?.ok ? fmtUsMs(m.det_avg_us) : "·"}</div>
                  <div class="mono">{m?.ok ? fmtUsMs(m.det_p50_us) : "·"}</div>
                  <div class="mono">{m?.ok ? fmtUsMs(m.det_p90_us) : "·"}</div>
                  <div class="mono">{m?.ok ? fmtUsMs(m.det_p99_us) : "·"}</div>
                  <div class="mono">
                    {#if rowMaxBreach && m?.det_max_us !== undefined}
                      <span
                        class="chip warn mono"
                        title={`MAX ${fmtUsMs(m.det_max_us)} > ${fleetMaxAlertValue?.toFixed(1)}ms`}
                        data-esp-ui-fleet-max-alert={tab.key}
                      >
                        MAX! {fmtUsMs(m.det_max_us)}
                      </span>
                    {:else}
                      {m?.ok ? fmtUsMs(m.det_max_us) : "·"}
                    {/if}
                  </div>
                  <div class="mono" data-esp-ui-fleet-loop={tab.key}>{fmtLoopUsTriple(m)}</div>
                  <div class="mono">{m?.ok && m.tags_detected !== undefined ? m.tags_detected : "·"}</div>
                  <div class="mono">
                    {m?.ok && m.cpu_percent !== undefined ? `${m.cpu_percent.toFixed(0)}%` : "·"}
                  </div>
                  <div class="mono">
                    {m?.ok && m.temp_c !== undefined ? `${m.temp_c.toFixed(0)}°C` : "·"}
                  </div>
                </div>
              {/each}
            </div>
            <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center" data-esp-fleet-report-export-bar>
              <input
                class="inp"
                style="flex:1;min-width:180px"
                type="text"
                bind:value={fleetReportOutPath}
                placeholder="Export fleet report path (e.g. /tmp/fleet-incident.md)"
                title="Optional Markdown output path for esp.ui_fleet_report"
                data-esp-fleet-report-path
              />
              <button
                class="btn sm"
                disabled={busy || !fleetReportOutPath.trim()}
                onclick={() => copyOrExportFleetReport(true)}
                data-esp-fleet-report-export
              >
                Export Report (.md)
              </button>
            </div>
          {/if}

          <div
            style="display:flex;gap:6px;flex-wrap:wrap;align-items:center"
            data-esp-fleet-control-bar
          >
            <select
              class="inp"
              style="width:128px"
              bind:value={ctrlScope}
              title="Control broadcast target scope"
              data-esp-ctrl-scope
            >
              <option value="all">All boards ({unifiedUiTabs.length})</option>
              <option value="active">Active tab only</option>
            </select>
            <select class="inp" style="width:86px" bind:value={ctrlAe} title="Auto-exposure" data-esp-ctrl-ae>
              <option value="">AE —</option>
              <option value="true">AE On</option>
              <option value="false">AE Off</option>
            </select>
            <input
              class="inp"
              style="width:86px"
              type="text"
              bind:value={ctrlExposureUs}
              placeholder="exp µs"
              title="Manual exposure time in microseconds"
              data-esp-ctrl-exposure
            />
            <input
              class="inp"
              style="width:68px"
              type="text"
              bind:value={ctrlGain}
              placeholder="gain"
              title="Sensor gain multiplier (e.g. 2.5)"
              data-esp-ctrl-gain
            />
            <select
              class="inp"
              style="width:132px"
              bind:value={ctrlDictionary}
              title="AprilTag dictionary"
              data-esp-ctrl-dict
            >
              <option value="">Dict —</option>
              <option value="apriltag_16h5">apriltag_16h5</option>
              <option value="apriltag_36h11">apriltag_36h11</option>
            </select>
            <input
              class="inp"
              style="width:74px"
              type="text"
              bind:value={ctrlTagSizeMm}
              placeholder="tag mm"
              title="Tag size in millimeters"
              data-esp-ctrl-tag-mm
            />
            <select
              class="inp"
              style="width:98px"
              bind:value={ctrlEnabled}
              title="Pipeline enabled state"
              data-esp-ctrl-enabled
            >
              <option value="">Pipe —</option>
              <option value="true">Enabled</option>
              <option value="false">Paused</option>
            </select>
            <button
              class="btn sm pri"
              disabled={busy || !hasFleetControlValues}
              onclick={applyFleetControl}
              data-esp-ctrl-apply
            >
              Apply Control
            </button>
            <button
              class="btn sm"
              onclick={() => {
                calibOpen = !calibOpen;
              }}
              aria-expanded={calibOpen}
              title="Toggle live pinhole camera intrinsics push (PUT /v1/cameras/:id/calibration)"
              data-esp-calib-toggle
            >
              Calibration (fx/fy/cx/cy) {calibOpen ? "▴" : "▾"}
            </button>
            <button
              class="btn sm"
              onclick={() => {
                uiBenchOpen = !uiBenchOpen;
              }}
              aria-expanded={uiBenchOpen}
              title="Run bounded live worst-case MAX latency & floor-FPS capture across attached boards"
              data-esp-ui-bench-toggle
            >
              Bench (MAX / Floor FPS) {uiBenchOpen ? "▴" : "▾"}
            </button>
            <button
              class="btn sm"
              disabled={busy}
              onclick={captureUiFleetSnapshots}
              title="Grab a synchronized on-chip JPEG frame + /v1/outputs + /v1/health snapshot"
              data-esp-ui-snapshot-btn
            >
              Snapshot
            </button>
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiFleetSmoke}
              title="Run >=450B browser-header GET /, 5x /v1/* API, JPEG preview, and 4x concurrent burst smoke check"
              data-esp-ui-smoke-btn
            >
              UI Smoke
            </button>
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiFleetQuadAudit}
              title="Capture 25 live frames and audit corner jitter, trapezoid skew %, and >30° quaternion flips"
              data-esp-ui-record-btn
            >
              Quad Audit
            </button>
            <button
              class="btn sm pri"
              disabled={busy}
              onclick={runUiFleetDoctor}
              title="Run one-command MCU readiness health doctor (ui-smoke + ui-calib + ui-record stability)"
              data-esp-ui-doctor-btn
            >
              Run Doctor
            </button>
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiFleetSoak}
              title="Run 10s live telemetry soak polling /v1/metrics + /v1/health for latency, thermal, memory-drop, and fault checks"
              data-esp-ui-soak-btn
            >
              Run 10s Soak
            </button>
            {#if uiSoakResult}
              <button
                class="btn sm"
                onclick={() => {
                  uiSoakOpen = !uiSoakOpen;
                }}
                aria-expanded={uiSoakOpen}
                data-esp-ui-soak-chip
              >
                <span class="chip {uiSoakResult.ok ? 'ok' : 'err'} mono">
                  Soak {uiSoakResult.report.passed_boards}/{uiSoakResult.report.total} {uiSoakResult.verdict}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiFleetAlerts}
              title="Inspect live /v1/health, /v1/metrics, /v1/cameras, and /v1/mcu/diagnostics prioritized alerts (Fatal > Critical > Warning > Info)"
              data-esp-ui-alerts-btn
            >
              Active Alerts
            </button>
            {#if uiAlertsResult}
              {@const aRep = uiAlertsResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiAlertsOpen = !uiAlertsOpen;
                }}
                aria-expanded={uiAlertsOpen}
                data-esp-ui-alerts-chip
              >
                <span class="chip {aRep.passed ? (aRep.warning_count > 0 ? 'warn' : 'ok') : 'err'} mono">
                  Alerts {aRep.verdict}{aRep.alerts.length > 0 ? ` (${aRep.alerts.length})` : ""}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy || !uiDoctorResult}
              onclick={pinDoctorBaseline}
              title="Pin the current Doctor capture as the before-flash baseline"
              data-esp-ui-doctor-pin-btn
            >
              Pin Baseline
            </button>
            <button
              class="btn sm"
              disabled={busy || !pinnedDoctorBaseline || !uiDoctorResult}
              onclick={compareDoctorVsBaseline}
              title="Compare the latest Doctor capture against the pinned baseline (strictly zero min)"
              data-esp-ui-doctor-compare-btn
            >
              Compare vs Baseline
            </button>
            {#if pinnedDoctorBaseline}
              <span
                class="chip info mono"
                title={pinnedBaselineAtMs ? `Pinned at ${clock(pinnedBaselineAtMs)}` : "Baseline pinned"}
                data-esp-ui-doctor-baseline-chip
              >
                Baseline pinned
              </span>
            {/if}
            {#if uiBenchDiffResult}
              <button
                class="btn sm"
                onclick={() => {
                  uiBenchDiffOpen = !uiBenchDiffOpen;
                }}
                aria-expanded={uiBenchDiffOpen}
                data-esp-ui-bench-diff-chip
              >
                <span class="chip {uiBenchDiffResult.ok ? 'ok' : 'err'} mono">
                  Diff {uiBenchDiffResult.verdict}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={() => runUiCalibSession("status")}
              title="Inspect or drive guided 8x6 spatial coverage camera calibration session (Start / Refresh / Reset)"
              data-esp-ui-calib-session-btn
            >
              Guided Calibration
            </button>
            {#if uiCalibSessionResult}
              {@const csRep = uiCalibSessionResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiCalibSessionOpen = !uiCalibSessionOpen;
                }}
                aria-expanded={uiCalibSessionOpen}
                data-esp-ui-calib-session-chip
              >
                <span class="chip {csRep.converged || csRep.ready_to_solve ? 'ok' : csRep.session_supported ? 'info' : 'warn'} mono">
                  Calib {csRep.cells_covered}/{csRep.cells_total} ({csRep.state})
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiPowerRails}
              title="Inspect live MCU power rails, PoE class budget utilization %, and brownout/fault counters"
              data-esp-ui-power-rails-btn
            >
              Power Rails
            </button>
            {#if uiPowerRailsResult}
              {@const prRep = uiPowerRailsResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiPowerRailsOpen = !uiPowerRailsOpen;
                }}
                aria-expanded={uiPowerRailsOpen}
                data-esp-ui-power-rails-chip
              >
                <span class="chip {prRep.passed ? (prRep.verdict === 'WARN' ? 'warn' : 'ok') : 'err'} mono">
                  Power {prRep.verdict} · {prRep.worst_poe_utilization_pct.toFixed(1)}% PoE
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiStageProfiler}
              title="Inspect live MCU pipeline stage latency breakdown and worst-frame spike attribution (AVG / P50 / P90 / P99 / MAX)"
              data-esp-ui-stage-profiler-btn
            >
              Stage Profiler
            </button>
            {#if uiStageProfilerResult}
              {@const spRep = uiStageProfilerResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiStageProfilerOpen = !uiStageProfilerOpen;
                }}
                aria-expanded={uiStageProfilerOpen}
                data-esp-ui-stage-profiler-chip
              >
                <span class="chip {spRep.passed ? 'ok' : 'err'} mono">
                  Stages {spRep.verdict} · {spRep.worst_dominant_stage || "none"} {(spRep.worst_dominant_share_permille / 10).toFixed(1)}%
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiFramePacer}
              title="Inspect live MCU camera/display frame pacer discipline, VSYNC timeouts, underruns, and slip counts (AVG / P50 / P90 / P99 / MAX)"
              data-esp-ui-frame-pacer-btn
            >
              Frame Pacer
            </button>
            {#if uiFramePacerResult}
              {@const fpRep = uiFramePacerResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiFramePacerOpen = !uiFramePacerOpen;
                }}
                aria-expanded={uiFramePacerOpen}
                data-esp-ui-frame-pacer-chip
              >
                <span class="chip {pacingVerdictChip(fpRep.worst_pacing_verdict)} mono">
                  Pacer {pacingVerdictLabel(fpRep.worst_pacing_verdict)} · {(fpRep.floor_on_time_permille / 10).toFixed(1)}%
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiMemoryHeadroom}
              title="Inspect live MCU SRAM, optional PSRAM (or 0-PSRAM), per-core stack watermarks, fragmentation, and OOM counters (AVG / P50 / P90 / P99 / MAX)"
              data-esp-ui-memory-headroom-btn
            >
              Memory Headroom
            </button>
            {#if uiMemoryHeadroomResult}
              {@const mhRep = uiMemoryHeadroomResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiMemoryHeadroomOpen = !uiMemoryHeadroomOpen;
                }}
                aria-expanded={uiMemoryHeadroomOpen}
                data-esp-ui-memory-headroom-chip
              >
                <span class="chip {memoryHealthChip(mhRep.worst_health)} mono">
                  Mem {memoryHealthLabel(mhRep.worst_health)} · SRAM {(mhRep.worst_sram_util_permille / 10).toFixed(1)}%
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiExposure}
              title="Inspect live MCU camera exposure_us, analogue gain, AE state, mean luma, and frame-budget health (AVG / P50 / P90 / P99 / MAX)"
              data-esp-ui-exposure-btn
            >
              Exposure / AE
            </button>
            {#if uiExposureResult}
              {@const exRep = uiExposureResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiExposureOpen = !uiExposureOpen;
                }}
                aria-expanded={uiExposureOpen}
                data-esp-ui-exposure-chip
              >
                <span class="chip {exposureHealthChip(exRep.worst_health)} mono">
                  AE {exposureHealthLabel(exRep.worst_health)} · {(exRep.worst_exposure_max_us / 1000).toFixed(1)}ms · {fmtGainQ8(exRep.worst_gain_q8_max)}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiMaxLatencySla}
              title="Inspect live MCU hard worst-case MAX latency SLA compliance, per-stage budgets, breach streaks, and throttle actions"
              data-esp-ui-max-latency-sla-btn
            >
              MAX SLA
            </button>
            {#if uiMaxLatencySlaResult}
              {@const slaRep = uiMaxLatencySlaResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiMaxLatencySlaOpen = !uiMaxLatencySlaOpen;
                }}
                aria-expanded={uiMaxLatencySlaOpen}
                data-esp-ui-max-latency-sla-chip
              >
                <span class="chip {slaVerdictChip(slaRep.worst_sla_verdict)} mono">
                  SLA {slaVerdictLabel(slaRep.worst_sla_verdict)} · {(slaRep.floor_compliance_permille / 10).toFixed(1)}%
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiCoreBalance}
              title="Inspect live MCU SMP core load balance (C0 vs C1 utilization, parallel efficiency, saturation/starvation/skew counts)"
              data-esp-ui-core-balance-btn
            >
              Core Balance
            </button>
            {#if uiCoreBalanceResult}
              {@const cbRep = uiCoreBalanceResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiCoreBalanceOpen = !uiCoreBalanceOpen;
                }}
                aria-expanded={uiCoreBalanceOpen}
                data-esp-ui-core-balance-chip
              >
                <span class="chip {coreBalanceHealthChip(cbRep.worst_health)} mono">
                  SMP {coreBalanceHealthLabel(cbRep.worst_health)} · {(cbRep.floor_parallel_efficiency_permille / 10).toFixed(1)}%
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiHealthRollup}
              title="Inspect live MCU 16-subsystem health rollup (0xFFFF bitmask, score, ok/warn/degraded/critical counts, worst subsystem)"
              data-esp-ui-health-rollup-btn
            >
              Health Rollup
            </button>
            {#if uiHealthRollupResult}
              {@const hrRep = uiHealthRollupResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiHealthRollupOpen = !uiHealthRollupOpen;
                }}
                aria-expanded={uiHealthRollupOpen}
                data-esp-ui-health-rollup-chip
              >
                <span class="chip {rollupVerdictChip(hrRep.worst_overall)} mono">
                  Rollup {rollupVerdictLabel(hrRep.worst_overall)} · {(hrRep.floor_health_score_permille / 10).toFixed(1)}% · {hrRep.floor_active_subsystems}/16
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiDmaContention}
              title="Inspect live MCU DMA bus contention (stall AVG/P50/P90/P99/MAX, bus utilization, dominant channel, underruns and timeouts)"
              data-esp-ui-dma-contention-btn
            >
              DMA Bus
            </button>
            {#if uiDmaContentionResult}
              {@const dmaRep = uiDmaContentionResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiDmaContentionOpen = !uiDmaContentionOpen;
                }}
                aria-expanded={uiDmaContentionOpen}
                data-esp-ui-dma-contention-chip
              >
                <span class="chip {dmaHealthChip(dmaRep.worst_health)} mono">
                  DMA {dmaHealthLabel(dmaRep.worst_health)} · P99 {dmaRep.worst_stall_p99_us}µs · MAX {dmaRep.worst_stall_max_us}µs
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiWorkScheduler}
              title="Inspect live MCU anti-collision periodic work scheduler (headroom AVG/P50/P90/P99/MAX, deferred/collision counters, deadline overrides)"
              data-esp-ui-work-scheduler-btn
            >
              Work Scheduler
            </button>
            {#if uiWorkSchedulerResult}
              {@const wsRep = uiWorkSchedulerResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiWorkSchedulerOpen = !uiWorkSchedulerOpen;
                }}
                aria-expanded={uiWorkSchedulerOpen}
                data-esp-ui-work-scheduler-chip
              >
                <span class="chip {workSchedHealthChip(wsRep.worst_health)} mono">
                  Sched {workSchedHealthLabel(wsRep.worst_health)} · Defer {wsRep.total_deferrals} · Col {wsRep.total_heavy_collisions_avoided}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiFleetBeacons}
              title="Inspect live MCU fleet health beacons (online/degraded/critical nodes, fleet health score, worst loop/det latency, measured vs derived provenance)"
              data-esp-ui-fleet-beacons-btn
            >
              Fleet Beacons
            </button>
            {#if uiFleetBeaconsResult}
              {@const fbRep = uiFleetBeaconsResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiFleetBeaconsOpen = !uiFleetBeaconsOpen;
                }}
                aria-expanded={uiFleetBeaconsOpen}
                data-esp-ui-fleet-beacons-chip
              >
                <span class="chip {rollupVerdictChip(fbRep.worst_overall)} mono">
                  Beacons {rollupVerdictLabel(fbRep.worst_overall)} · {fbRep.total_online_nodes} on · {(fbRep.floor_fleet_health_score_permille / 10).toFixed(1)}%
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiVisionCompliance}
              title="Inspect live MCU unified 6-check vision compliance (pose, coplanar, latency, pacer, ae, sync; score %, active-check mask, measured vs derived provenance)"
              data-esp-ui-vision-compliance-btn
            >
              Vision Compliance
            </button>
            {#if uiVisionComplianceResult}
              {@const vcRep = uiVisionComplianceResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiVisionComplianceOpen = !uiVisionComplianceOpen;
                }}
                aria-expanded={uiVisionComplianceOpen}
                data-esp-ui-vision-compliance-chip
              >
                <span class="chip {visionComplianceVerdictChip(vcRep.worst_overall)} mono">
                  Compliance {visionComplianceVerdictLabel(vcRep.worst_overall)} · {(vcRep.floor_vision_score_permille / 10).toFixed(1)}% · {vcRep.common_active_mask_hex}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiVisionBudget}
              title="Inspect live MCU 5-stage vision pipeline budget (detect, pose, overlay, encode, comms; AVG/P50/P90/P99/MAX, utilization, dominant stage, measured vs derived provenance)"
              data-esp-ui-vision-budget-btn
            >
              Vision Budget
            </button>
            {#if uiVisionBudgetResult}
              {@const vbRep = uiVisionBudgetResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiVisionBudgetOpen = !uiVisionBudgetOpen;
                }}
                aria-expanded={uiVisionBudgetOpen}
                data-esp-ui-vision-budget-chip
              >
                <span class="chip {visionBudgetVerdictChip(vbRep.worst_verdict)} mono">
                  Budget {visionBudgetVerdictLabel(vbRep.worst_verdict)} · {(vbRep.worst_loop_utilization_permille / 10).toFixed(1)}% · {vbRep.dominant_stage}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiCameraIntegrity}
              title="Inspect live MCU camera capture & relay frame integrity (drop/CRC rates, SOF skip / DMA underrun / stale frame counters, clean streak, inter-frame jitter AVG/P50/P90/P99/MAX, measured vs derived provenance)"
              data-esp-ui-camera-integrity-btn
            >
              Camera Integrity
            </button>
            {#if uiCameraIntegrityResult}
              {@const ciRep = uiCameraIntegrityResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiCameraIntegrityOpen = !uiCameraIntegrityOpen;
                }}
                aria-expanded={uiCameraIntegrityOpen}
                data-esp-ui-camera-integrity-chip
              >
                <span class="chip {cameraIntegrityVerdictChip(ciRep.worst_verdict)} mono">
                  Integrity {cameraIntegrityVerdictLabel(ciRep.worst_verdict)} · drop {(ciRep.worst_drop_rate_permille / 10).toFixed(1)}% · crc {(ciRep.worst_crc_err_rate_permille / 10).toFixed(1)}% · P99 {ciRep.worst_jitter_p99_us}µs
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiRelayLink}
              title="Inspect live MCU multi-sink relay link health (throughput kbps, CRC/drop rates, per-sink stats & stale flags, TX latency AVG/P50/P90/P99/MAX, measured vs derived provenance)"
              data-esp-ui-relay-link-btn
            >
              Relay Link
            </button>
            {#if uiRelayLinkResult}
              {@const rlRep = uiRelayLinkResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiRelayLinkOpen = !uiRelayLinkOpen;
                }}
                aria-expanded={uiRelayLinkOpen}
                data-esp-ui-relay-link-chip
              >
                <span class="chip {relayLinkVerdictChip(rlRep.worst_verdict)} mono">
                  Relay {relayLinkVerdictLabel(rlRep.worst_verdict)} · {rlRep.total_tx_throughput_kbps} kbps · crc {(rlRep.worst_crc_err_rate_permille / 10).toFixed(1)}% · drop {(rlRep.worst_drop_rate_permille / 10).toFixed(1)}% · P99 {rlRep.worst_tx_p99_us}µs
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiDisplayHealth}
              title="Inspect live MCU display pipeline commit & VSYNC health (refresh FPS, dirty area %, underrun/timeout/skipped counts, VSYNC & redraw AVG/P50/P90/P99/MAX, measured vs derived provenance)"
              data-esp-ui-display-health-btn
            >
              Display Health
            </button>
            {#if uiDisplayHealthResult}
              {@const dhRep = uiDisplayHealthResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiDisplayHealthOpen = !uiDisplayHealthOpen;
                }}
                aria-expanded={uiDisplayHealthOpen}
                data-esp-ui-display-health-chip
              >
                <span class="chip {displayHealthVerdictChip(dhRep.worst_verdict)} mono">
                  Display {displayHealthVerdictLabel(dhRep.worst_verdict)} · {(dhRep.floor_refresh_fps_x10 / 10).toFixed(1)} FPS · dirty {(dhRep.worst_dirty_area_permille / 10).toFixed(1)}% · redraw P99 {dhRep.worst_redraw_p99_us}µs
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiMediaReceipt}
              title="Inspect live MCU 4-stage media pipeline receipt (vision, camera, relay, display verdict, score %, worst max ms, CRC/underrun counts, measured vs derived provenance)"
              data-esp-ui-media-receipt-btn
            >
              Media Receipt
            </button>
            {#if uiMediaReceiptResult}
              {@const mrRep = uiMediaReceiptResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiMediaReceiptOpen = !uiMediaReceiptOpen;
                }}
                aria-expanded={uiMediaReceiptOpen}
                data-esp-ui-media-receipt-chip
              >
                <span class="chip {mediaReceiptVerdictChip(mrRep.worst_overall)} mono">
                  Media {mediaReceiptVerdictLabel(mrRep.worst_overall)} · {(mrRep.floor_media_score_permille / 10).toFixed(1)}% · {(mrRep.worst_total_max_us / 1000).toFixed(2)}ms · CRC {mrRep.total_crc_errors} · UR {mrRep.total_underruns}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiNodeExecutive}
              title="Inspect live MCU 4-domain node executive receipt (vision, media, runtime, platform verdict, score %, worst latency ms, fault count, measured vs derived provenance)"
              data-esp-ui-node-executive-btn
            >
              Executive
            </button>
            {#if uiNodeExecutiveResult}
              {@const neRep = uiNodeExecutiveResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiNodeExecutiveOpen = !uiNodeExecutiveOpen;
                }}
                aria-expanded={uiNodeExecutiveOpen}
                data-esp-ui-node-executive-chip
              >
                <span class="chip {nodeExecutiveVerdictChip(neRep.worst_overall)} mono">
                  Executive {nodeExecutiveVerdictLabel(neRep.worst_overall)} · {(neRep.floor_executive_score_permille / 10).toFixed(1)}% · {(neRep.worst_latency_us / 1000).toFixed(2)}ms · Faults {neRep.total_fault_events}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiFleetExecutive}
              title="Inspect live MCU multi-node fleet executive rollup (Ready/Degraded/Blocked verdict, fleet score %, ready/degraded/blocked/stale counts, worst latency AVG/P50/P90/P99/MAX, measured vs derived provenance)"
              data-esp-ui-fleet-executive-btn
            >
              Fleet Executive
            </button>
            {#if uiFleetExecutiveResult}
              {@const feRep = uiFleetExecutiveResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiFleetExecutiveOpen = !uiFleetExecutiveOpen;
                }}
                aria-expanded={uiFleetExecutiveOpen}
                data-esp-ui-fleet-executive-chip
              >
                <span class="chip {fleetExecutiveVerdictChip(feRep.worst_verdict)} mono">
                  Fleet Exec {fleetExecutiveVerdictLabel(feRep.worst_verdict)} · {(feRep.floor_fleet_score_permille / 10).toFixed(1)}% · R {feRep.total_ready_nodes}/D {feRep.total_degraded_nodes}/B {feRep.total_blocked_nodes}/S {feRep.total_stale_nodes} · {(feRep.worst_latency_us / 1000).toFixed(2)}ms
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiOpsHealth}
              title="Inspect live MCU 4-monitor operations health receipt (calib, timesync, netstack, pwrtherm; Ready/Degraded/Critical verdict, ops score %, throttle/brownouts/net-conflicts, measured vs derived provenance)"
              data-esp-ui-ops-health-btn
            >
              Ops Health
            </button>
            {#if uiOpsHealthResult}
              {@const ohRep = uiOpsHealthResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiOpsHealthOpen = !uiOpsHealthOpen;
                }}
                aria-expanded={uiOpsHealthOpen}
                data-esp-ui-ops-health-chip
              >
                <span class="chip {opsHealthVerdictChip(ohRep.worst_overall)} mono">
                  Ops {opsHealthVerdictLabel(ohRep.worst_overall)} · {(ohRep.floor_ops_score_permille / 10).toFixed(1)}% · {ohRep.floor_active_monitors}/4 · R {ohRep.total_ready_monitors}/D {ohRep.total_degraded_monitors}/C {ohRep.total_critical_monitors}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiReliability}
              title="Inspect live MCU 3-monitor persistence & reliability receipt (storage, ota, watchdog; Healthy/Degraded/Faulted verdict, reliability score %, wear %, rollbacks, unexpected resets, measured vs derived provenance)"
              data-esp-ui-reliability-btn
            >
              Reliability
            </button>
            {#if uiReliabilityResult}
              {@const relRep = uiReliabilityResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiReliabilityOpen = !uiReliabilityOpen;
                }}
                aria-expanded={uiReliabilityOpen}
                data-esp-ui-reliability-chip
              >
                <span class="chip {reliabilityVerdictChip(relRep.worst_overall)} mono">
                  Rel {reliabilityVerdictLabel(relRep.worst_overall)} · {(relRep.floor_reliability_score_permille / 10).toFixed(1)}% · {relRep.floor_active_monitors}/3 · H {relRep.total_healthy_monitors}/D {relRep.total_degraded_monitors}/F {relRep.total_faulted_monitors}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiPeripheralsHealth}
              title="Inspect live MCU 3-monitor peripherals health receipt (imu, touch, i2c; Nominal/Degraded/Faulted verdict, peripherals score %, blur risk %, touch p99 ms, I2C errors, measured vs derived provenance)"
              data-esp-ui-peripherals-health-btn
            >
              Peripherals
            </button>
            {#if uiPeripheralsHealthResult}
              {@const phRep = uiPeripheralsHealthResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiPeripheralsHealthOpen = !uiPeripheralsHealthOpen;
                }}
                aria-expanded={uiPeripheralsHealthOpen}
                data-esp-ui-peripherals-health-chip
              >
                <span class="chip {peripheralsHealthVerdictChip(phRep.worst_overall)} mono">
                  Periph {peripheralsHealthVerdictLabel(phRep.worst_overall)} · {(phRep.floor_peripherals_score_permille / 10).toFixed(1)}% · {phRep.floor_active_monitors}/3 · N {phRep.total_nominal_monitors}/D {phRep.total_degraded_monitors}/F {phRep.total_faulted_monitors}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiFullNodeHealth}
              title="Inspect live MCU 7-domain full-node health crown receipt (vision, media, runtime, platform, ops, reliability, peripherals; Nominal/Degraded/Faulted verdict, full score %, domain floor %, faults, measured vs derived provenance)"
              data-esp-ui-full-node-health-btn
            >
              Full Node
            </button>
            {#if uiFullNodeHealthResult}
              {@const fnRep = uiFullNodeHealthResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiFullNodeHealthOpen = !uiFullNodeHealthOpen;
                }}
                aria-expanded={uiFullNodeHealthOpen}
                data-esp-ui-full-node-health-chip
              >
                <span class="chip {fullNodeHealthVerdictChip(fnRep.worst_overall)} mono">
                  Full {fullNodeHealthVerdictLabel(fnRep.worst_overall)} · {(fnRep.floor_full_score_permille / 10).toFixed(1)}% · {fnRep.floor_active_domains}/7 · N {fnRep.total_nominal_domains}/D {fnRep.total_degraded_domains}/F {fnRep.total_faulted_domains}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiFullFleetHealth}
              title="Inspect live MCU 7-domain full-fleet health rollup (/v1/fleet/full-health; Nominal/Degraded/Faulted verdict, fleet score %, N/D/F/S node counts, union active domains, worst node/domain, faults, measured vs derived provenance)"
              data-esp-ui-full-fleet-health-btn
            >
              Full Fleet
            </button>
            {#if uiFullFleetHealthResult}
              {@const ffRep = uiFullFleetHealthResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiFullFleetHealthOpen = !uiFullFleetHealthOpen;
                }}
                aria-expanded={uiFullFleetHealthOpen}
                data-esp-ui-full-fleet-health-chip
              >
                <span class="chip {fullFleetHealthVerdictChip(ffRep.worst_overall)} mono">
                  Fleet {fullFleetHealthVerdictLabel(ffRep.worst_overall)} · {(ffRep.floor_fleet_full_score_permille / 10).toFixed(1)}% · {ffRep.total_nominal_nodes}N/{ffRep.total_degraded_nodes}D/{ffRep.total_faulted_nodes}F/{ffRep.total_stale_nodes}S · {ffRep.floor_union_active_domains}/7
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiVisionPacing}
              title="Inspect live MCU vision pacing receipt (/v1/vision/pacing-receipt; Locked/Headroom Tight/Slipping verdict, headroom us, loop & det P99/MAX, VTS action, dominant/spike stage tags, spike count, measured vs derived provenance)"
              data-esp-ui-vision-pacing-btn
            >
              Vision Pacing
            </button>
            {#if uiVisionPacingResult}
              {@const vpRep = uiVisionPacingResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiVisionPacingOpen = !uiVisionPacingOpen;
                }}
                aria-expanded={uiVisionPacingOpen}
                data-esp-ui-vision-pacing-chip
              >
                <span class="chip {visionPacingVerdictChip(vpRep.worst_overall)} mono">
                  Pacing {visionPacingVerdictLabel(vpRep.worst_overall)} · {vpRep.floor_headroom_us} us · {vpRep.worst_action} · spikes {vpRep.total_spike_frames}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={runUiComputeEfficiency}
              title="Inspect live MCU compute efficiency receipt (/v1/runtime/compute-efficiency; Optimal/Bottlenecked/Saturated verdict, efficiency score %, Flash XIP bus mode & MHz, XIP stall P99/MAX, Core0/Core1 P99 util, imbalance, barrier wait P99, primary bottleneck tag, measured vs derived provenance)"
              data-esp-ui-compute-efficiency-btn
            >
              Compute Eff
            </button>
            {#if uiComputeEfficiencyResult}
              {@const ceRep = uiComputeEfficiencyResult.report}
              <button
                class="btn sm"
                onclick={() => {
                  uiComputeEfficiencyOpen = !uiComputeEfficiencyOpen;
                }}
                aria-expanded={uiComputeEfficiencyOpen}
                data-esp-ui-compute-efficiency-chip
              >
                <span class="chip {computeEfficiencyVerdictChip(ceRep.worst_overall)} mono">
                  Compute {computeEfficiencyVerdictLabel(ceRep.worst_overall)} · {(ceRep.floor_score_permille / 10).toFixed(1)}% · {ceRep.floor_bus_mode} @ {ceRep.floor_flash_mhz} MHz · {ceRep.primary_bottleneck_tag}
                </span>
              </button>
            {/if}
            <button
              class="btn sm"
              disabled={busy}
              onclick={exportUiGaiaGates}
              title="Export Gaia-ready link-health.json, quad-stability.json, frame-budget.json, optics.json, clock-sync.json, ota-rollout.json, watchdog.json, thermal-power.json, nvram-health.json, alert-gate.json, calib-session.json, power-rails.json, fleet-peers.json, stage-profiler.json, frame-pacer.json, memory-headroom.json, exposure.json, max-latency-sla.json, core-balance.json, health-rollup.json, dma-contention.json, work-scheduler.json, fleet-beacons.json, vision-compliance.json, vision-budget.json, camera-integrity.json, relay-link.json, display-health.json, media-receipt.json, node-executive.json, fleet-executive.json, ops-health.json, reliability.json, peripherals-health.json, full-node-health.json, full-fleet-health.json, vision-pacing.json, and compute-efficiency.json"
              data-esp-ui-export-gates-btn
            >
              Export Gaia Gates
            </button>
            {#if uiExportGatesResult}
              <span
                class="chip {uiExportGatesResult.ok ? 'ok' : 'warn'} mono"
                title={`${uiExportGatesResult.exported_files.join(", ")} in ${uiExportGatesResult.out_dir}`}
                data-esp-ui-export-gates-pill
              >
                Gates {count(uiExportGatesResult.exported_files.length, "file")} → {uiExportGatesResult.out_dir}
              </span>
            {/if}
            {#if uiDoctorResult}
              <button
                class="btn sm"
                onclick={() => {
                  uiDoctorOpen = !uiDoctorOpen;
                }}
                aria-expanded={uiDoctorOpen}
                data-esp-ui-doctor-chip
              >
                <span class="chip {uiDoctorResult.ok ? 'ok' : 'err'} mono">
                  Doctor {uiDoctorResult.passed}/{uiDoctorResult.total} {uiDoctorResult.ok ? "PASS" : "FAIL"}
                </span>
              </button>
            {/if}
            {#if uiSnapResult}
              <button
                class="btn sm"
                onclick={() => {
                  uiSnapOpen = !uiSnapOpen;
                }}
                aria-expanded={uiSnapOpen}
                data-esp-ui-snapshot-toggle
              >
                Snaps ({uiSnapResult.succeeded}/{uiSnapResult.total}) {uiSnapOpen ? "▴" : "▾"}
              </button>
            {/if}
            {#if uiSmokeResult}
              <button
                class="btn sm"
                onclick={() => {
                  uiSmokeOpen = !uiSmokeOpen;
                }}
                aria-expanded={uiSmokeOpen}
                data-esp-ui-smoke-chip
              >
                <span class="chip {uiSmokeResult.ok ? 'ok' : 'err'} mono">
                  Smoke {uiSmokeResult.passed}/{uiSmokeResult.total} {uiSmokeResult.ok ? "PASS" : "FAIL"}
                </span>
              </button>
            {/if}
            {#if uiRecordResult}
              <button
                class="btn sm"
                onclick={() => {
                  uiRecordOpen = !uiRecordOpen;
                }}
                aria-expanded={uiRecordOpen}
                data-esp-ui-record-chip
              >
                <span class="chip {uiRecordResult.ok ? 'ok' : 'err'} mono">
                  Audit {uiRecordResult.passed}/{uiRecordResult.total} {uiRecordResult.ok ? "PASS" : "FAIL"}
                </span>
              </button>
            {/if}
            {#if ctrlResult}
              <span class="chip {ctrlResult.ok ? 'ok' : 'warn'} mono" data-esp-ctrl-status>
                {ctrlResult.succeeded}/{ctrlResult.total} applied
              </span>
            {/if}
            {#if uiBenchResult}
              <span class="chip {uiBenchResult.ok ? 'ok' : 'err'} mono" data-esp-ui-bench-chip>
                Bench {uiBenchResult.passed}/{uiBenchResult.total} {uiBenchResult.ok ? "PASS" : "FAIL"}
              </span>
            {/if}
          </div>

          {#if uiComputeEfficiencyOpen && uiComputeEfficiencyResult}
            {@const ceRep = uiComputeEfficiencyResult.report}
            {@const ceMeasured = ceRep.boards.filter((b) => b.source === "measured").length}
            {@const ceDerived = ceRep.boards.length - ceMeasured}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-compute-efficiency-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Compute Efficiency ({ceRep.ok ? "PASS" : "FAIL"} · {ceRep.passing_boards}/{ceRep.board_count} PASS · {ceMeasured} measured / {ceDerived} derived)
                </span>
                <span
                  class="chip {computeEfficiencyVerdictChip(ceRep.worst_overall)} mono"
                  data-esp-ui-compute-efficiency-verdict-pill
                >
                  {computeEfficiencyVerdictLabel(ceRep.worst_overall)} · {(ceRep.floor_score_permille / 10).toFixed(1)}%
                </span>
                <span class="chip info mono" data-esp-ui-compute-efficiency-bus-pill>
                  {ceRep.floor_bus_mode} ({ceRep.floor_bus_width_bits}b) @ {ceRep.floor_flash_mhz} MHz · Monitors {ceRep.floor_active_monitors}/2
                </span>
                <span class="chip info mono" data-esp-ui-compute-efficiency-xip-pill>
                  XIP {ceRep.worst_xip_stall_p99_us}/{ceRep.worst_xip_stall_max_us} us
                </span>
                <span class="chip info mono" data-esp-ui-compute-efficiency-cores-pill>
                  Core {(ceRep.worst_core_util_p99_permille / 10).toFixed(1)}% · Imb {(ceRep.worst_imbalance_max_permille / 10).toFixed(1)}% · Barrier {ceRep.worst_barrier_wait_p99_us} us
                </span>
                <span
                  class="chip {computeEfficiencyBottleneckChip(ceRep.primary_bottleneck_tag)} mono"
                  data-esp-ui-compute-efficiency-bottleneck-pill
                >
                  Bottleneck {ceRep.primary_bottleneck_tag}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiComputeEfficiency}
                  data-esp-ui-compute-efficiency-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiComputeEfficiencyOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each ceRep.boards as b (b.url)}
                {@const bLabel = unifiedUiTabs.find((t) => t.url === b.url)?.label ?? b.target}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-compute-efficiency-board={b.target}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span
                      class="chip {computeEfficiencySourceChip(b.source)} mono"
                      title={`Provenance: ${b.source}`}
                      data-esp-ui-compute-efficiency-board-source={b.target}
                    >
                      {b.source}
                    </span>
                    <span
                      class="chip {computeEfficiencyVerdictChip(b.overall)} mono"
                      data-esp-ui-compute-efficiency-board-verdict={b.target}
                    >
                      {computeEfficiencyVerdictLabel(b.overall)} · {(b.compute_efficiency_score_permille / 10).toFixed(1)}%
                    </span>
                    <span class="chip {b.ok ? 'ok' : 'err'} mono">
                      {b.ok ? "PASS" : "FAIL"}
                    </span>
                    <span class="chip info mono" data-esp-ui-compute-efficiency-board-bus={b.target}>
                      {b.actual_bus_mode} ({b.actual_bus_width_bits}b) @ {b.actual_flash_mhz} MHz · {b.theoretical_xip_peak_kb_s} KB/s
                    </span>
                    <span class="chip info mono" data-esp-ui-compute-efficiency-board-xip={b.target}>
                      XIP {b.xip_stall_p99_us}/{b.xip_stall_max_us} us
                    </span>
                    <span class="chip info mono" data-esp-ui-compute-efficiency-board-cores={b.target}>
                      C0 {(b.core0_util_p99_permille / 10).toFixed(1)}% · C1 {(b.core1_util_p99_permille / 10).toFixed(1)}% · Imb {(b.imbalance_max_permille / 10).toFixed(1)}% · Barrier {b.barrier_wait_p99_us} us
                    </span>
                    <span
                      class="chip {computeEfficiencyBottleneckChip(b.primary_bottleneck_tag)} mono"
                      data-esp-ui-compute-efficiency-board-bottleneck={b.target}
                    >
                      {b.primary_bottleneck_tag} · Mask 0x{b.active_mask.toString(16).padStart(2, "0")}
                    </span>
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiVisionPacingOpen && uiVisionPacingResult}
            {@const vpRep = uiVisionPacingResult.report}
            {@const vpMeasured = vpRep.boards.filter((b) => b.source === "measured").length}
            {@const vpDerived = vpRep.boards.length - vpMeasured}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-vision-pacing-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Vision Pacing ({vpRep.ok ? "PASS" : "FAIL"} · {vpRep.passing_boards}/{vpRep.board_count} PASS · {vpMeasured} measured / {vpDerived} derived)
                </span>
                <span
                  class="chip {visionPacingVerdictChip(vpRep.worst_overall)} mono"
                  data-esp-ui-vision-pacing-verdict-pill
                >
                  {visionPacingVerdictLabel(vpRep.worst_overall)} · Headroom {vpRep.floor_headroom_us} us
                </span>
                <span
                  class="chip {visionPacingActionChip(vpRep.worst_action)} mono"
                  data-esp-ui-vision-pacing-action-pill
                >
                  Action {vpRep.worst_action} · Monitors {vpRep.floor_active_monitors}/2
                </span>
                <span class="chip info mono" data-esp-ui-vision-pacing-latency-pill>
                  Loop {vpRep.worst_loop_p99_us}/{vpRep.worst_loop_max_us} us · Det {vpRep.worst_det_p99_us}/{vpRep.worst_det_max_us} us
                </span>
                <span
                  class="chip {vpRep.total_spike_frames > 0 ? 'err' : 'ok'} mono"
                  data-esp-ui-vision-pacing-spikes-pill
                >
                  Spikes {vpRep.total_spike_frames}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiVisionPacing}
                  data-esp-ui-vision-pacing-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiVisionPacingOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each vpRep.boards as b (b.url)}
                {@const bLabel = unifiedUiTabs.find((t) => t.url === b.url)?.label ?? b.target}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-vision-pacing-board={b.target}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span
                      class="chip {visionPacingSourceChip(b.source)} mono"
                      title={`Provenance: ${b.source}`}
                      data-esp-ui-vision-pacing-board-source={b.target}
                    >
                      {b.source}
                    </span>
                    <span
                      class="chip {visionPacingVerdictChip(b.overall)} mono"
                      data-esp-ui-vision-pacing-board-verdict={b.target}
                    >
                      {visionPacingVerdictLabel(b.overall)} · Headroom {b.headroom_us} us
                    </span>
                    <span class="chip {b.ok ? 'ok' : 'err'} mono">
                      {b.ok ? "PASS" : "FAIL"}
                    </span>
                    <span
                      class="chip {visionPacingActionChip(b.recommended_action)} mono"
                      data-esp-ui-vision-pacing-board-action={b.target}
                    >
                      {b.recommended_action} · VTS {b.current_vts}→{b.recommended_vts} · {b.current_period_us} us
                    </span>
                    <span class="chip info mono" data-esp-ui-vision-pacing-board-latency={b.target}>
                      Loop {b.loop_p99_us}/{b.loop_max_us} us · Det {b.det_p99_us}/{b.det_max_us} us
                    </span>
                    <span class="chip info mono" data-esp-ui-vision-pacing-board-stages={b.target}>
                      Dom {b.dominant_stage_tag || "-"} · Spike {b.worst_spike_stage_tag || "-"}
                    </span>
                    <span
                      class="chip {b.spike_frame_count > 0 ? 'err' : 'ok'} mono"
                      data-esp-ui-vision-pacing-board-spikes={b.target}
                    >
                      Spikes {b.spike_frame_count} · Mask 0x{b.active_mask.toString(16).padStart(2, "0")}
                    </span>
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiFullFleetHealthOpen && uiFullFleetHealthResult}
            {@const ffRep = uiFullFleetHealthResult.report}
            {@const ffMeasured = ffRep.boards.filter((b) => b.source === "measured").length}
            {@const ffDerived = ffRep.boards.length - ffMeasured}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-full-fleet-health-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Full Fleet ({ffRep.ok ? "PASS" : "FAIL"} · {ffRep.passing_boards}/{ffRep.board_count} PASS · {ffMeasured} measured / {ffDerived} derived)
                </span>
                <span
                  class="chip {fullFleetHealthVerdictChip(ffRep.worst_overall)} mono"
                  data-esp-ui-full-fleet-health-verdict-pill
                >
                  {fullFleetHealthVerdictLabel(ffRep.worst_overall)} · {(ffRep.floor_fleet_full_score_permille / 10).toFixed(1)}%
                </span>
                <span class="chip info mono" data-esp-ui-full-fleet-health-counts-pill>
                  Nodes {ffRep.total_nominal_nodes}N/{ffRep.total_degraded_nodes}D/{ffRep.total_faulted_nodes}F/{ffRep.total_stale_nodes}S ({ffRep.total_nodes}) · Union {ffRep.floor_union_active_domains}/7
                </span>
                <span
                  class="chip {ffRep.total_fleet_faults > 0 || ffRep.total_faulted_nodes > 0 || ffRep.total_stale_nodes > 0 ? 'err' : ffRep.total_degraded_nodes > 0 ? 'warn' : 'ok'} mono"
                  data-esp-ui-full-fleet-health-faults-pill
                >
                  Faults {ffRep.total_fleet_faults} · Worst {ffRep.worst_node_id} / {ffRep.worst_domain}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiFullFleetHealth}
                  data-esp-ui-full-fleet-health-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiFullFleetHealthOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each ffRep.boards as b (b.url)}
                {@const bLabel = unifiedUiTabs.find((t) => t.url === b.url)?.label ?? b.target}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-full-fleet-health-board={b.target}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span
                      class="chip {fullFleetHealthSourceChip(b.source)} mono"
                      title={`Provenance: ${b.source}`}
                      data-esp-ui-full-fleet-health-board-source={b.target}
                    >
                      {b.source}
                    </span>
                    <span
                      class="chip {fullFleetHealthVerdictChip(b.overall)} mono"
                      data-esp-ui-full-fleet-health-board-verdict={b.target}
                    >
                      {fullFleetHealthVerdictLabel(b.overall)} · {(b.fleet_full_score_permille / 10).toFixed(1)}%
                    </span>
                    <span class="chip {b.ok ? 'ok' : 'err'} mono">
                      {b.ok ? "PASS" : "FAIL"}
                    </span>
                    <span class="chip info mono" data-esp-ui-full-fleet-health-board-counts={b.target}>
                      {b.nominal_nodes}N/{b.degraded_nodes}D/{b.faulted_nodes}F/{b.stale_nodes}S ({b.active_nodes}/{b.total_nodes} active)
                    </span>
                    <span class="chip info mono" data-esp-ui-full-fleet-health-board-mask={b.target}>
                      Union {b.union_active_domains}/{b.domain_capacity} (0x{b.union_active_domain_mask.toString(16).padStart(2, "0")})
                    </span>
                    <span
                      class="chip {b.total_fleet_faults > 0 || b.faulted_nodes > 0 || b.stale_nodes > 0 ? 'err' : b.degraded_nodes > 0 ? 'warn' : 'ok'} mono"
                      data-esp-ui-full-fleet-health-board-faults={b.target}
                    >
                      Faults {b.total_fleet_faults} · Worst {b.worst_node_id} / {b.worst_domain}
                    </span>
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiFullNodeHealthOpen && uiFullNodeHealthResult}
            {@const fnRep = uiFullNodeHealthResult.report}
            {@const fnMeasured = fnRep.boards.filter((b) => b.source === "measured").length}
            {@const fnDerived = fnRep.boards.length - fnMeasured}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-full-node-health-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Full Node ({fnRep.ok ? "PASS" : "FAIL"} · {fnRep.passing_boards}/{fnRep.board_count} PASS · {fnMeasured} measured / {fnDerived} derived)
                </span>
                <span
                  class="chip {fullNodeHealthVerdictChip(fnRep.worst_overall)} mono"
                  data-esp-ui-full-node-health-verdict-pill
                >
                  {fullNodeHealthVerdictLabel(fnRep.worst_overall)} · {(fnRep.floor_full_score_permille / 10).toFixed(1)}%
                </span>
                <span class="chip info mono" data-esp-ui-full-node-health-counts-pill>
                  {fnRep.floor_active_domains}/7 active · N {fnRep.total_nominal_domains} / D {fnRep.total_degraded_domains} / F {fnRep.total_faulted_domains}
                </span>
                <span
                  class="chip {fnRep.total_faults > 0 || fnRep.floor_domain_score_permille < 800 ? 'err' : 'ok'} mono"
                  data-esp-ui-full-node-health-faults-pill
                >
                  Dom floor {(fnRep.floor_domain_score_permille / 10).toFixed(1)}% · Faults {fnRep.total_faults} · Worst {fnRep.worst_domain}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiFullNodeHealth}
                  data-esp-ui-full-node-health-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiFullNodeHealthOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each fnRep.boards as b (b.url)}
                {@const bLabel = unifiedUiTabs.find((t) => t.url === b.url)?.label ?? b.target}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-full-node-health-board={b.target}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span
                      class="chip {fullNodeHealthSourceChip(b.source)} mono"
                      title={`Provenance: ${b.source}`}
                      data-esp-ui-full-node-health-board-source={b.target}
                    >
                      {b.source}
                    </span>
                    <span
                      class="chip {fullNodeHealthVerdictChip(b.overall)} mono"
                      data-esp-ui-full-node-health-board-verdict={b.target}
                    >
                      {fullNodeHealthVerdictLabel(b.overall)} · {(b.full_score_permille / 10).toFixed(1)}%
                    </span>
                    <span class="chip {b.ok ? 'ok' : 'err'} mono">
                      {b.ok ? "PASS" : "FAIL"}
                    </span>
                    <span class="chip info mono" data-esp-ui-full-node-health-board-counts={b.target}>
                      {b.active_domain_count}/7 · N {b.nominal_count} / D {b.degraded_count} / F {b.faulted_count}
                    </span>
                    <span
                      class="chip {b.total_faults > 0 || b.floor_domain_score_permille < 800 ? 'err' : 'ok'} mono"
                      data-esp-ui-full-node-health-board-faults={b.target}
                    >
                      Dom floor {(b.floor_domain_score_permille / 10).toFixed(1)}% · Faults {b.total_faults} · Worst {b.worst_domain}
                    </span>
                  </div>
                  {#if b.domains.length > 0}
                    <div
                      style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px"
                      data-esp-ui-full-node-health-board-domains={b.target}
                    >
                      {#each b.domains as d (d.name)}
                        <span
                          class="chip {d.present ? fullNodeHealthVerdictChip(d.verdict) : 'neu'} mono"
                          title={`${d.name}: ${d.present ? fullNodeHealthVerdictLabel(d.verdict) : "absent"} (${(d.score_permille / 10).toFixed(1)}%)`}
                          data-esp-ui-full-node-health-domain={`${b.target}:${d.name}`}
                        >
                          {d.name} · {d.present ? `${fullNodeHealthVerdictLabel(d.verdict)} ${(d.score_permille / 10).toFixed(1)}%` : "Absent"}
                        </span>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}

          {#if uiPeripheralsHealthOpen && uiPeripheralsHealthResult}
            {@const phRep = uiPeripheralsHealthResult.report}
            {@const phMeasured = phRep.boards.filter((b) => b.source === "measured").length}
            {@const phDerived = phRep.boards.length - phMeasured}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-peripherals-health-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Peripherals ({phRep.ok ? "PASS" : "FAIL"} · {phRep.passing_boards}/{phRep.board_count} PASS · {phMeasured} measured / {phDerived} derived)
                </span>
                <span
                  class="chip {peripheralsHealthVerdictChip(phRep.worst_overall)} mono"
                  data-esp-ui-peripherals-health-verdict-pill
                >
                  {peripheralsHealthVerdictLabel(phRep.worst_overall)} · {(phRep.floor_peripherals_score_permille / 10).toFixed(1)}%
                </span>
                <span class="chip info mono" data-esp-ui-peripherals-health-counts-pill>
                  {phRep.floor_active_monitors}/3 active · N {phRep.total_nominal_monitors} / D {phRep.total_degraded_monitors} / F {phRep.total_faulted_monitors}
                </span>
                <span
                  class="chip {phRep.worst_motion_blur_risk_permille > 250 || phRep.total_i2c_errors > 0 || phRep.worst_touch_p99_us > 15000 ? 'err' : 'ok'} mono"
                  data-esp-ui-peripherals-health-faults-pill
                >
                  Blur {(phRep.worst_motion_blur_risk_permille / 10).toFixed(1)}% · Touch {(phRep.worst_touch_p99_us / 1000).toFixed(1)}ms · I2C err {phRep.total_i2c_errors} · Worst {phRep.worst_monitor}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiPeripheralsHealth}
                  data-esp-ui-peripherals-health-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiPeripheralsHealthOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each phRep.boards as b (b.url)}
                {@const bLabel = unifiedUiTabs.find((t) => t.url === b.url)?.label ?? b.target}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-peripherals-health-board={b.target}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span
                      class="chip {peripheralsHealthSourceChip(b.source)} mono"
                      title={`Provenance: ${b.source}`}
                      data-esp-ui-peripherals-health-board-source={b.target}
                    >
                      {b.source}
                    </span>
                    <span
                      class="chip {peripheralsHealthVerdictChip(b.overall)} mono"
                      data-esp-ui-peripherals-health-board-verdict={b.target}
                    >
                      {peripheralsHealthVerdictLabel(b.overall)} · {(b.peripherals_score_permille / 10).toFixed(1)}%
                    </span>
                    <span class="chip {b.ok ? 'ok' : 'err'} mono">
                      {b.ok ? "PASS" : "FAIL"}
                    </span>
                    <span class="chip info mono" data-esp-ui-peripherals-health-board-counts={b.target}>
                      {b.active_monitor_count}/3 · N {b.nominal_count} / D {b.degraded_count} / F {b.faulted_count}
                    </span>
                    <span
                      class="chip {b.motion_blur_risk_permille > 250 || b.total_i2c_errors > 0 || b.worst_touch_p99_us > 15000 ? 'err' : 'ok'} mono"
                      data-esp-ui-peripherals-health-board-faults={b.target}
                    >
                      Blur {(b.motion_blur_risk_permille / 10).toFixed(1)}% · Touch {(b.worst_touch_p99_us / 1000).toFixed(1)}ms · I2C err {b.total_i2c_errors} · Worst {b.worst_monitor}
                    </span>
                  </div>
                  {#if b.monitors.length > 0}
                    <div
                      style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px"
                      data-esp-ui-peripherals-health-board-monitors={b.target}
                    >
                      {#each b.monitors as m (m.name)}
                        <span
                          class="chip {m.present ? peripheralsHealthVerdictChip(m.verdict) : 'neu'} mono"
                          title={`${m.name}: ${m.present ? peripheralsHealthVerdictLabel(m.verdict) : "absent"} (detail ${m.detail})`}
                          data-esp-ui-peripherals-health-monitor={`${b.target}:${m.name}`}
                        >
                          {m.name} · {m.present ? peripheralsHealthVerdictLabel(m.verdict) : "Absent"}{m.detail > 0 ? ` (${m.detail})` : ""}
                        </span>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}

          {#if uiReliabilityOpen && uiReliabilityResult}
            {@const relRep = uiReliabilityResult.report}
            {@const relMeasured = relRep.boards.filter((b) => b.source === "measured").length}
            {@const relDerived = relRep.boards.length - relMeasured}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-reliability-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Reliability ({relRep.ok ? "PASS" : "FAIL"} · {relRep.passing_boards}/{relRep.board_count} PASS · {relMeasured} measured / {relDerived} derived)
                </span>
                <span
                  class="chip {reliabilityVerdictChip(relRep.worst_overall)} mono"
                  data-esp-ui-reliability-verdict-pill
                >
                  {reliabilityVerdictLabel(relRep.worst_overall)} · {(relRep.floor_reliability_score_permille / 10).toFixed(1)}%
                </span>
                <span class="chip info mono" data-esp-ui-reliability-counts-pill>
                  {relRep.floor_active_monitors}/3 active · H {relRep.total_healthy_monitors} / D {relRep.total_degraded_monitors} / F {relRep.total_faulted_monitors}
                </span>
                <span
                  class="chip {relRep.worst_wear_permille > 800 || relRep.total_rollbacks > 0 || relRep.total_unexpected_resets > 0 ? 'err' : 'ok'} mono"
                  data-esp-ui-reliability-faults-pill
                >
                  Wear {(relRep.worst_wear_permille / 10).toFixed(1)}% · Rollbacks {relRep.total_rollbacks} · Resets {relRep.total_unexpected_resets} · Worst {relRep.worst_monitor}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiReliability}
                  data-esp-ui-reliability-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiReliabilityOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each relRep.boards as b (b.url)}
                {@const bLabel = unifiedUiTabs.find((t) => t.url === b.url)?.label ?? b.target}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-reliability-board={b.target}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span
                      class="chip {reliabilitySourceChip(b.source)} mono"
                      title={`Provenance: ${b.source}`}
                      data-esp-ui-reliability-board-source={b.target}
                    >
                      {b.source}
                    </span>
                    <span
                      class="chip {reliabilityVerdictChip(b.overall)} mono"
                      data-esp-ui-reliability-board-verdict={b.target}
                    >
                      {reliabilityVerdictLabel(b.overall)} · {(b.reliability_score_permille / 10).toFixed(1)}%
                    </span>
                    <span class="chip {b.ok ? 'ok' : 'err'} mono">
                      {b.ok ? "PASS" : "FAIL"}
                    </span>
                    <span class="chip info mono" data-esp-ui-reliability-board-counts={b.target}>
                      {b.active_monitor_count}/3 · H {b.healthy_count} / D {b.degraded_count} / F {b.faulted_count}
                    </span>
                    <span
                      class="chip {b.max_wear_permille > 800 || b.total_rollbacks > 0 || b.total_unexpected_resets > 0 ? 'err' : 'ok'} mono"
                      data-esp-ui-reliability-board-faults={b.target}
                    >
                      Wear {(b.max_wear_permille / 10).toFixed(1)}% · Rollbacks {b.total_rollbacks} · Resets {b.total_unexpected_resets} · Worst {b.worst_monitor}
                    </span>
                  </div>
                  {#if b.monitors.length > 0}
                    <div
                      style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px"
                      data-esp-ui-reliability-board-monitors={b.target}
                    >
                      {#each b.monitors as m (m.name)}
                        <span
                          class="chip {m.present ? reliabilityVerdictChip(m.verdict) : 'neu'} mono"
                          title={`${m.name}: ${m.present ? reliabilityVerdictLabel(m.verdict) : "absent"} (detail ${m.detail})`}
                          data-esp-ui-reliability-monitor={`${b.target}:${m.name}`}
                        >
                          {m.name} · {m.present ? reliabilityVerdictLabel(m.verdict) : "Absent"}{m.detail > 0 ? ` (${m.detail})` : ""}
                        </span>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}

          {#if uiOpsHealthOpen && uiOpsHealthResult}
            {@const ohRep = uiOpsHealthResult.report}
            {@const ohMeasured = ohRep.boards.filter((b) => b.source === "measured").length}
            {@const ohDerived = ohRep.boards.length - ohMeasured}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-ops-health-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Ops Health ({ohRep.ok ? "PASS" : "FAIL"} · {ohRep.passing_boards}/{ohRep.board_count} PASS · {ohMeasured} measured / {ohDerived} derived)
                </span>
                <span
                  class="chip {opsHealthVerdictChip(ohRep.worst_overall)} mono"
                  data-esp-ui-ops-health-verdict-pill
                >
                  {opsHealthVerdictLabel(ohRep.worst_overall)} · {(ohRep.floor_ops_score_permille / 10).toFixed(1)}%
                </span>
                <span class="chip info mono" data-esp-ui-ops-health-counts-pill>
                  {ohRep.floor_active_monitors}/4 active · R {ohRep.total_ready_monitors} / D {ohRep.total_degraded_monitors} / C {ohRep.total_critical_monitors}
                </span>
                <span
                  class="chip {ohRep.worst_throttle_level > 0 || ohRep.total_brownouts > 0 || ohRep.total_net_conflicts > 0 ? 'err' : 'ok'} mono"
                  data-esp-ui-ops-health-faults-pill
                >
                  Throttle {ohRep.worst_throttle_level} · Brownouts {ohRep.total_brownouts} · Net {ohRep.total_net_conflicts} · Worst {ohRep.worst_monitor}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiOpsHealth}
                  data-esp-ui-ops-health-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiOpsHealthOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each ohRep.boards as b (b.url)}
                {@const bLabel = unifiedUiTabs.find((t) => t.url === b.url)?.label ?? b.target}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-ops-health-board={b.target}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span
                      class="chip {opsHealthSourceChip(b.source)} mono"
                      title={`Provenance: ${b.source}`}
                      data-esp-ui-ops-health-board-source={b.target}
                    >
                      {b.source}
                    </span>
                    <span
                      class="chip {opsHealthVerdictChip(b.overall)} mono"
                      data-esp-ui-ops-health-board-verdict={b.target}
                    >
                      {opsHealthVerdictLabel(b.overall)} · {(b.ops_score_permille / 10).toFixed(1)}%
                    </span>
                    <span class="chip {b.ok ? 'ok' : 'err'} mono">
                      {b.ok ? "PASS" : "FAIL"}
                    </span>
                    <span class="chip info mono" data-esp-ui-ops-health-board-counts={b.target}>
                      {b.active_monitor_count}/4 · R {b.ready_count} / D {b.degraded_count} / C {b.critical_count}
                    </span>
                    <span
                      class="chip {b.max_throttle_level > 0 || b.total_brownouts > 0 || b.total_net_conflicts > 0 ? 'err' : 'ok'} mono"
                      data-esp-ui-ops-health-board-faults={b.target}
                    >
                      Throttle {b.max_throttle_level} · Brownouts {b.total_brownouts} · Net {b.total_net_conflicts} · Worst {b.worst_monitor}
                    </span>
                  </div>
                  {#if b.monitors.length > 0}
                    <div
                      style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px"
                      data-esp-ui-ops-health-board-monitors={b.target}
                    >
                      {#each b.monitors as m (m.name)}
                        <span
                          class="chip {m.present ? opsHealthVerdictChip(m.verdict) : 'neu'} mono"
                          title={`${m.name}: ${m.present ? opsHealthVerdictLabel(m.verdict) : "absent"} (detail ${m.detail})`}
                          data-esp-ui-ops-health-monitor={`${b.target}:${m.name}`}
                        >
                          {m.name} · {m.present ? opsHealthVerdictLabel(m.verdict) : "Absent"}{m.detail > 0 ? ` (${m.detail})` : ""}
                        </span>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}

          {#if uiFleetExecutiveOpen && uiFleetExecutiveResult}
            {@const feRep = uiFleetExecutiveResult.report}
            {@const feMeasured = feRep.boards.filter((b) => b.source === "measured").length}
            {@const feDerived = feRep.boards.length - feMeasured}
            {@const feLat = feRep.worst_latency_dist}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-fleet-executive-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Fleet Executive ({feRep.ok ? "PASS" : "FAIL"} · {feRep.passing_boards}/{feRep.board_count} PASS · {feMeasured} measured / {feDerived} derived)
                </span>
                <span
                  class="chip {fleetExecutiveVerdictChip(feRep.worst_verdict)} mono"
                  data-esp-ui-fleet-executive-verdict-pill
                >
                  {fleetExecutiveVerdictLabel(feRep.worst_verdict)} · {(feRep.floor_fleet_score_permille / 10).toFixed(1)}%
                </span>
                <span class="chip info mono" data-esp-ui-fleet-executive-counts-pill>
                  R {feRep.total_ready_nodes} / D {feRep.total_degraded_nodes} / B {feRep.total_blocked_nodes} / S {feRep.total_stale_nodes} ({feRep.total_active_nodes} active)
                </span>
                <span class="chip neu mono" data-esp-ui-fleet-executive-latency-pill>
                  Lat AVG {(feLat.avg / 1000).toFixed(2)} / P50 {(feLat.p50 / 1000).toFixed(2)} / P90 {(feLat.p90 / 1000).toFixed(2)} / P99 {(feLat.p99 / 1000).toFixed(2)} / MAX {(feLat.max / 1000).toFixed(2)}ms
                </span>
                <span
                  class="chip {feRep.total_fault_events > 0 ? 'err' : 'ok'} mono"
                  data-esp-ui-fleet-executive-faults-pill
                >
                  Faults {feRep.total_fault_events} · Worst {feRep.worst_node_id}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiFleetExecutive}
                  data-esp-ui-fleet-executive-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiFleetExecutiveOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each feRep.boards as b (b.url)}
                {@const bLabel = unifiedUiTabs.find((t) => t.url === b.url)?.label ?? b.target}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-fleet-executive-board={b.target}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span
                      class="chip {fleetExecutiveSourceChip(b.source)} mono"
                      title={`Provenance: ${b.source}`}
                      data-esp-ui-fleet-executive-board-source={b.target}
                    >
                      {b.source}
                    </span>
                    <span
                      class="chip {fleetExecutiveVerdictChip(b.verdict)} mono"
                      data-esp-ui-fleet-executive-board-verdict={b.target}
                    >
                      {fleetExecutiveVerdictLabel(b.verdict)} · {(b.fleet_score_permille / 10).toFixed(1)}%
                    </span>
                    <span class="chip {b.ok ? 'ok' : 'err'} mono">
                      {b.ok ? "PASS" : "FAIL"}
                    </span>
                    <span class="chip info mono" data-esp-ui-fleet-executive-board-counts={b.target}>
                      R {b.ready_nodes} / D {b.degraded_nodes} / B {b.blocked_nodes} / S {b.stale_nodes}
                    </span>
                    <span class="chip neu mono" data-esp-ui-fleet-executive-board-latency={b.target}>
                      AVG {(b.latency_us.avg / 1000).toFixed(2)} / P50 {(b.latency_us.p50 / 1000).toFixed(2)} / P90 {(b.latency_us.p90 / 1000).toFixed(2)} / P99 {(b.latency_us.p99 / 1000).toFixed(2)} / MAX {(b.latency_us.max / 1000).toFixed(2)}ms
                    </span>
                    <span
                      class="chip {b.total_fault_events > 0 ? 'err' : 'ok'} mono"
                      data-esp-ui-fleet-executive-board-faults={b.target}
                    >
                      Faults {b.total_fault_events} · Worst {b.worst_node_id}
                    </span>
                  </div>
                  {#if b.nodes.length > 0}
                    <div
                      style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px"
                      data-esp-ui-fleet-executive-board-nodes={b.target}
                    >
                      {#each b.nodes as n (n.node_id)}
                        <span
                          class="chip {n.stale ? 'warn' : fleetExecutiveVerdictChip(n.overall)} mono"
                          title={`${n.node_id}: ${n.stale ? "stale" : fleetExecutiveVerdictLabel(n.overall)} ${(n.score_permille / 10).toFixed(1)}% · ${(n.worst_latency_us / 1000).toFixed(2)}ms (${n.worst_domain}/${n.worst_sub})`}
                          data-esp-ui-fleet-executive-node={`${b.target}:${n.node_id}`}
                        >
                          {n.node_id} · {n.stale ? "Stale" : fleetExecutiveVerdictLabel(n.overall)} ({(n.score_permille / 10).toFixed(1)}% · {(n.worst_latency_us / 1000).toFixed(2)}ms)
                        </span>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}

          {#if uiNodeExecutiveOpen && uiNodeExecutiveResult}
            {@const neRep = uiNodeExecutiveResult.report}
            {@const neMeasured = neRep.boards.filter((b) => b.source === "measured").length}
            {@const neDerived = neRep.boards.length - neMeasured}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-node-executive-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Executive ({neRep.ok ? "PASS" : "FAIL"} · {neRep.passing_boards}/{neRep.board_count} PASS · {neMeasured} measured / {neDerived} derived)
                </span>
                <span
                  class="chip {nodeExecutiveVerdictChip(neRep.worst_overall)} mono"
                  data-esp-ui-node-executive-verdict-pill
                >
                  {nodeExecutiveVerdictLabel(neRep.worst_overall)} · {(neRep.floor_executive_score_permille / 10).toFixed(1)}%
                </span>
                <span class="chip info mono" data-esp-ui-node-executive-domains-pill>
                  Active {neRep.floor_active_domains}/4 (0x{neRep.common_active_domain_mask.toString(16).padStart(2, "0")}) · R {neRep.total_ready_count} / D {neRep.total_degraded_count} / B {neRep.total_blocked_count}
                </span>
                <span class="chip neu mono" data-esp-ui-node-executive-latency-pill>
                  Worst {(neRep.worst_latency_us / 1000).toFixed(2)}ms ({neRep.worst_domain}/{neRep.worst_sub})
                </span>
                <span
                  class="chip {neRep.total_fault_events > 0 ? 'err' : 'ok'} mono"
                  data-esp-ui-node-executive-faults-pill
                >
                  Faults {neRep.total_fault_events}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiNodeExecutive}
                  data-esp-ui-node-executive-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiNodeExecutiveOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each neRep.boards as b (b.url)}
                {@const bLabel = unifiedUiTabs.find((t) => t.url === b.url)?.label ?? b.target}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-node-executive-board={b.target}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span
                      class="chip {nodeExecutiveSourceChip(b.source)} mono"
                      title={`Provenance: ${b.source}`}
                      data-esp-ui-node-executive-board-source={b.target}
                    >
                      {b.source}
                    </span>
                    <span
                      class="chip {nodeExecutiveVerdictChip(b.overall)} mono"
                      data-esp-ui-node-executive-board-verdict={b.target}
                    >
                      {nodeExecutiveVerdictLabel(b.overall)} · {(b.executive_score_permille / 10).toFixed(1)}%
                    </span>
                    <span class="chip {b.ok ? 'ok' : 'err'} mono">
                      {b.ok ? "PASS" : "FAIL"}
                    </span>
                    <span class="chip neu mono" data-esp-ui-node-executive-board-latency={b.target}>
                      Worst {(b.worst_latency_us / 1000).toFixed(2)}ms · {b.worst_domain}/{b.worst_sub}
                    </span>
                    <span
                      class="chip {b.total_fault_events > 0 ? 'err' : 'ok'} mono"
                      data-esp-ui-node-executive-board-faults={b.target}
                    >
                      Faults {b.total_fault_events}
                    </span>
                  </div>
                  <div
                    style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px"
                    data-esp-ui-node-executive-board-domains={b.target}
                  >
                    {#each nodeExecutiveDomainEntries(b.domains) as dom (dom.name)}
                      <span
                        class="chip {dom.entry.present ? nodeExecutiveVerdictChip(dom.entry.verdict) : 'neu'} mono"
                        title={`${dom.name}: ${dom.entry.present ? `${nodeExecutiveVerdictLabel(dom.entry.verdict)} ${(dom.entry.score_permille / 10).toFixed(1)}% (worst ${dom.entry.worst_sub})` : "absent"}`}
                        data-esp-ui-node-executive-domain={`${b.target}:${dom.name}`}
                      >
                        {dom.name} · {dom.entry.present ? `${nodeExecutiveVerdictLabel(dom.entry.verdict)} (${(dom.entry.score_permille / 10).toFixed(1)}%)` : "absent"}
                      </span>
                    {/each}
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiMediaReceiptOpen && uiMediaReceiptResult}
            {@const mrRep = uiMediaReceiptResult.report}
            {@const mrMeasured = mrRep.boards.filter((b) => b.source === "measured").length}
            {@const mrDerived = mrRep.boards.length - mrMeasured}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-media-receipt-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Media Receipt ({mrRep.ok ? "PASS" : "FAIL"} · {mrRep.passing_boards}/{mrRep.board_count} PASS · {mrMeasured} measured / {mrDerived} derived)
                </span>
                <span
                  class="chip {mediaReceiptVerdictChip(mrRep.worst_overall)} mono"
                  data-esp-ui-media-receipt-verdict-pill
                >
                  {mediaReceiptVerdictLabel(mrRep.worst_overall)} · {(mrRep.floor_media_score_permille / 10).toFixed(1)}%
                </span>
                <span class="chip info mono" data-esp-ui-media-receipt-stages-pill>
                  Active {mrRep.floor_active_stages}/4 (0x{mrRep.common_active_stage_mask.toString(16).padStart(2, "0")}) · N {mrRep.total_nominal_count} / D {mrRep.total_degraded_count} / C {mrRep.total_critical_count}
                </span>
                <span class="chip neu mono" data-esp-ui-media-receipt-max-pill>
                  Worst max {(mrRep.worst_total_max_us / 1000).toFixed(2)}ms ({mrRep.worst_stage})
                </span>
                <span
                  class="chip {mrRep.total_crc_errors > 0 || mrRep.total_underruns > 0 ? 'err' : 'ok'} mono"
                  data-esp-ui-media-receipt-faults-pill
                >
                  CRC {mrRep.total_crc_errors} · Underrun {mrRep.total_underruns}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiMediaReceipt}
                  data-esp-ui-media-receipt-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiMediaReceiptOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each mrRep.boards as b (b.url)}
                {@const bLabel = unifiedUiTabs.find((t) => t.url === b.url)?.label ?? b.target}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-media-receipt-board={b.target}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span
                      class="chip {mediaReceiptSourceChip(b.source)} mono"
                      title={`Provenance: ${b.source}`}
                      data-esp-ui-media-receipt-board-source={b.target}
                    >
                      {b.source}
                    </span>
                    <span
                      class="chip {mediaReceiptVerdictChip(b.overall)} mono"
                      data-esp-ui-media-receipt-board-verdict={b.target}
                    >
                      {mediaReceiptVerdictLabel(b.overall)} · {(b.media_score_permille / 10).toFixed(1)}%
                    </span>
                    <span class="chip {b.ok ? 'ok' : 'err'} mono">
                      {b.ok ? "PASS" : "FAIL"}
                    </span>
                    <span class="chip neu mono" data-esp-ui-media-receipt-board-max={b.target}>
                      Worst max {(b.worst_total_max_us / 1000).toFixed(2)}ms · {b.worst_stage}
                    </span>
                    <span
                      class="chip {b.total_crc_errors > 0 || b.total_underruns > 0 ? 'err' : 'ok'} mono"
                      data-esp-ui-media-receipt-board-faults={b.target}
                    >
                      CRC {b.total_crc_errors} · Underrun {b.total_underruns}
                    </span>
                  </div>
                  <div
                    style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px"
                    data-esp-ui-media-receipt-board-stages={b.target}
                  >
                    {#each mediaReceiptStageEntries(b.stages) as st (st.name)}
                      <span
                        class="chip {st.entry.present ? mediaReceiptVerdictChip(st.entry.verdict) : 'neu'} mono"
                        title={`${st.name}: ${st.entry.present ? mediaReceiptVerdictLabel(st.entry.verdict) : "absent"} (detail ${st.entry.detail})`}
                        data-esp-ui-media-receipt-stage={`${b.target}:${st.name}`}
                      >
                        {st.name} · {st.entry.present ? mediaReceiptVerdictLabel(st.entry.verdict) : "absent"} ({st.detailText})
                      </span>
                    {/each}
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiDisplayHealthOpen && uiDisplayHealthResult}
            {@const dhRep = uiDisplayHealthResult.report}
            {@const dhMeasured = dhRep.boards.filter((b) => b.source === "measured").length}
            {@const dhDerived = dhRep.boards.length - dhMeasured}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-display-health-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Display Health ({dhRep.ok ? "PASS" : "FAIL"} · {dhRep.passing_boards}/{dhRep.board_count} PASS · {dhMeasured} measured / {dhDerived} derived)
                </span>
                <span
                  class="chip {displayHealthVerdictChip(dhRep.worst_verdict)} mono"
                  data-esp-ui-display-health-verdict-pill
                >
                  {displayHealthVerdictLabel(dhRep.worst_verdict)}
                </span>
                <span class="chip info mono" data-esp-ui-display-health-fps-pill>
                  {(dhRep.floor_refresh_fps_x10 / 10).toFixed(1)} FPS · Dirty {(dhRep.worst_dirty_area_permille / 10).toFixed(1)}%
                </span>
                <span
                  class="chip {dhRep.total_underrun_count > 0 || dhRep.total_vsync_timeout_count > 0 ? 'err' : dhRep.total_skipped_commits > 0 ? 'warn' : 'ok'} mono"
                  data-esp-ui-display-health-faults-pill
                >
                  Underrun {dhRep.total_underrun_count} · VSYNC TO {dhRep.total_vsync_timeout_count} · Skip {dhRep.total_skipped_commits}
                </span>
                <span class="chip neu mono" data-esp-ui-display-health-latency-pill>
                  VSYNC P99/MAX {dhRep.worst_vsync_wait_p99_us}/{dhRep.worst_vsync_wait_max_us}µs · Redraw P99/MAX {dhRep.worst_redraw_p99_us}/{dhRep.worst_redraw_max_us}µs
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiDisplayHealth}
                  data-esp-ui-display-health-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiDisplayHealthOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each dhRep.boards as b (b.url)}
                {@const bLabel = unifiedUiTabs.find((t) => t.url === b.url)?.label ?? b.target}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-display-health-board={b.target}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span
                      class="chip {displayHealthSourceChip(b.source)} mono"
                      title={`Provenance: ${b.source}`}
                      data-esp-ui-display-health-board-source={b.target}
                    >
                      {b.source}
                    </span>
                    <span
                      class="chip {displayHealthVerdictChip(b.verdict)} mono"
                      data-esp-ui-display-health-board-verdict={b.target}
                    >
                      {displayHealthVerdictLabel(b.verdict)}
                    </span>
                    <span class="chip {b.ok ? 'ok' : 'err'} mono">
                      {b.ok ? "PASS" : "FAIL"}
                    </span>
                    <span class="chip info mono" data-esp-ui-display-health-board-fps={b.target}>
                      {(b.refresh_fps_x10 / 10).toFixed(1)} FPS · {b.frames_committed}/{b.window.events} committed · dirty {(b.dirty_area_permille / 10).toFixed(1)}%
                    </span>
                    <span
                      class="chip {b.underrun_count > 0 || b.vsync_timeout_count > 0 ? 'err' : b.skipped_commits > 0 ? 'warn' : 'ok'} mono"
                      data-esp-ui-display-health-board-faults={b.target}
                    >
                      Underrun {b.underrun_count} · VSYNC TO {b.vsync_timeout_count} · Skip {b.skipped_commits}
                    </span>
                  </div>
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="chip neu mono" data-esp-ui-display-health-board-vsync={b.target}>
                      VSYNC AVG/P50/P90/P99/MAX {b.vsync_wait_us.avg}/{b.vsync_wait_us.p50}/{b.vsync_wait_us.p90}/{b.vsync_wait_us.p99}/{b.vsync_wait_us.max}µs (LMAX {b.vsync_wait_us.lifetime_max}µs)
                    </span>
                    <span class="chip neu mono" data-esp-ui-display-health-board-redraw={b.target}>
                      Redraw AVG/P50/P90/P99/MAX {b.redraw_us.avg}/{b.redraw_us.p50}/{b.redraw_us.p90}/{b.redraw_us.p99}/{b.redraw_us.max}µs (LMAX {b.redraw_us.lifetime_max}µs)
                    </span>
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiRelayLinkOpen && uiRelayLinkResult}
            {@const rlRep = uiRelayLinkResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-relay-link-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Relay Link ({rlRep.verdict} · {rlRep.passed_boards}/{rlRep.total_boards} PASS · {rlRep.measured_boards} measured / {rlRep.derived_boards} derived)
                </span>
                <span
                  class="chip {relayLinkVerdictChip(rlRep.worst_verdict)} mono"
                  data-esp-ui-relay-link-verdict-pill
                >
                  {relayLinkVerdictLabel(rlRep.worst_verdict)}
                </span>
                <span class="chip info mono" data-esp-ui-relay-link-throughput-pill>
                  {rlRep.total_tx_throughput_kbps} kbps · Sinks {rlRep.total_enabled_sinks} (stale {rlRep.total_stale_sinks})
                </span>
                <span
                  class="chip {rlRep.worst_crc_err_rate_permille > 0 || rlRep.worst_drop_rate_permille > 0 ? 'warn' : 'ok'} mono"
                  data-esp-ui-relay-link-rates-pill
                >
                  CRC {(rlRep.worst_crc_err_rate_permille / 10).toFixed(1)}% · Drop {(rlRep.worst_drop_rate_permille / 10).toFixed(1)}%
                </span>
                <span class="chip neu mono" data-esp-ui-relay-link-latency-pill>
                  TX P99/MAX/LMAX {rlRep.worst_tx_p99_us}/{rlRep.worst_tx_max_us}/{rlRep.worst_tx_lifetime_max_us}µs
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiRelayLink}
                  data-esp-ui-relay-link-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiRelayLinkOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each rlRep.boards as b (b.board)}
                {@const bLabel = unifiedUiTabs.find((t) => t.key === b.board)?.label ?? b.board}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-relay-link-board={b.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span
                      class="chip {relayLinkSourceChip(b.source)} mono"
                      title={`Provenance: ${b.source}`}
                      data-esp-ui-relay-link-board-source={b.board}
                    >
                      {b.source}
                    </span>
                    <span
                      class="chip {relayLinkVerdictChip(b.relay_verdict)} mono"
                      data-esp-ui-relay-link-board-verdict={b.board}
                    >
                      {relayLinkVerdictLabel(b.relay_verdict)}
                    </span>
                    <span class="chip {b.passed ? 'ok' : 'err'} mono">
                      {b.verdict}
                    </span>
                    <span class="chip info mono" data-esp-ui-relay-link-board-kbps={b.board}>
                      {b.tx_throughput_kbps} kbps · {b.total_acked}/{b.total_frames} ack
                    </span>
                    <span
                      class="chip {b.crc_err_rate_permille > 0 || b.drop_rate_permille > 0 ? 'warn' : 'ok'} mono"
                      data-esp-ui-relay-link-board-rates={b.board}
                    >
                      CRC {b.total_crc_errors} ({(b.crc_err_rate_permille / 10).toFixed(1)}%) · Drop {b.total_drops} ({(b.drop_rate_permille / 10).toFixed(1)}%)
                    </span>
                    <span class="chip neu mono" data-esp-ui-relay-link-board-latency={b.board}>
                      TX AVG/P50/P90/P99/MAX {b.latency_us.avg}/{b.latency_us.p50}/{b.latency_us.p90}/{b.latency_us.p99}/{b.latency_us.max}µs (LMAX {b.latency_us.lifetime_max}µs)
                    </span>
                  </div>

                  {#if b.sinks.length > 0}
                    <div
                      style="display:flex;flex-wrap:wrap;gap:4px;font-size:11px"
                      class="mono"
                      data-esp-ui-relay-link-sinks={b.board}
                    >
                      {#each b.sinks as sink (`${sink.index}:${sink.tag}`)}
                        <span
                          class="chip {sink.stale ? 'err' : sink.crc_err_count > 0 || sink.drop_count > 0 ? 'warn' : 'ok'} mono"
                          title={`Sink #${sink.index} (${sink.tag}): ${sink.frames_acked}/${sink.frames_sent} acked · CRC ${sink.crc_err_count} (${(sink.crc_err_rate_permille / 10).toFixed(1)}%) · drop ${sink.drop_count} (${(sink.drop_rate_permille / 10).toFixed(1)}%) · ${sink.bytes_sent} B · last_seen ${sink.last_seen_ms}ms`}
                          data-esp-ui-relay-link-sink={`${b.board}:${sink.tag}`}
                        >
                          {sink.tag} · {sink.frames_acked}/{sink.frames_sent} · crc {sink.crc_err_count} · drop {sink.drop_count} · {sink.stale ? "stale" : "live"}
                        </span>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}

          {#if uiCameraIntegrityOpen && uiCameraIntegrityResult}
            {@const ciRep = uiCameraIntegrityResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-camera-integrity-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Camera Integrity ({ciRep.verdict} · {ciRep.passed_boards}/{ciRep.total_boards} PASS · {ciRep.measured_boards} measured / {ciRep.derived_boards} derived)
                </span>
                <span
                  class="chip {cameraIntegrityVerdictChip(ciRep.worst_verdict)} mono"
                  data-esp-ui-camera-integrity-verdict-pill
                >
                  {cameraIntegrityVerdictLabel(ciRep.worst_verdict)}
                </span>
                <span
                  class="chip {ciRep.worst_drop_rate_permille > 0 || ciRep.worst_crc_err_rate_permille > 0 ? 'warn' : 'ok'} mono"
                  data-esp-ui-camera-integrity-rates-pill
                >
                  Drop {(ciRep.worst_drop_rate_permille / 10).toFixed(1)}% · CRC {(ciRep.worst_crc_err_rate_permille / 10).toFixed(1)}%
                </span>
                <span
                  class="chip {ciRep.worst_sof_skip_count > 0 || ciRep.worst_dma_underrun_count > 0 || ciRep.worst_stale_frame_count > 0 ? 'warn' : 'neu'} mono"
                  data-esp-ui-camera-integrity-anomalies-pill
                >
                  SOF {ciRep.worst_sof_skip_count} · DMA {ciRep.worst_dma_underrun_count} · Stale {ciRep.worst_stale_frame_count}
                </span>
                <span class="chip neu mono" data-esp-ui-camera-integrity-jitter-pill>
                  Jitter P99/MAX/LMAX {ciRep.worst_jitter_p99_us}/{ciRep.worst_jitter_max_us}/{ciRep.worst_jitter_lifetime_max_us}µs
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiCameraIntegrity}
                  data-esp-ui-camera-integrity-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiCameraIntegrityOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each ciRep.boards as b (b.board)}
                {@const bLabel = unifiedUiTabs.find((t) => t.key === b.board)?.label ?? b.board}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-camera-integrity-board={b.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span
                      class="chip {cameraIntegritySourceChip(b.source)} mono"
                      title={`Provenance: ${b.source}`}
                      data-esp-ui-camera-integrity-board-source={b.board}
                    >
                      {b.source}
                    </span>
                    <span
                      class="chip {cameraIntegrityVerdictChip(b.integrity_verdict)} mono"
                      data-esp-ui-camera-integrity-board-verdict={b.board}
                    >
                      {cameraIntegrityVerdictLabel(b.integrity_verdict)}
                    </span>
                    <span class="chip {b.passed ? 'ok' : 'err'} mono">
                      {b.verdict}
                    </span>
                    <span
                      class="chip {b.drop_rate_permille > 0 || b.crc_err_rate_permille > 0 ? 'warn' : 'ok'} mono"
                      data-esp-ui-camera-integrity-board-rates={b.board}
                    >
                      drop {b.frame_drop_count}/{b.total_frames} ({(b.drop_rate_permille / 10).toFixed(1)}%) · crc {b.crc_err_count} ({(b.crc_err_rate_permille / 10).toFixed(1)}%)
                    </span>
                    <span class="chip {b.sof_skip_count > 0 ? 'warn' : 'neu'} mono">
                      SOF {b.sof_skip_count}
                    </span>
                    <span class="chip {b.dma_underrun_count > 0 ? 'err' : 'neu'} mono">
                      DMA {b.dma_underrun_count}
                    </span>
                    <span class="chip {b.stale_frame_count > 0 ? 'warn' : 'neu'} mono">
                      Stale {b.stale_frame_count}
                    </span>
                    <span class="chip info mono" data-esp-ui-camera-integrity-board-streak={b.board}>
                      streak {b.clean_streak} (best {b.max_clean_streak})
                    </span>
                    <span class="chip neu mono" data-esp-ui-camera-integrity-board-jitter={b.board}>
                      jitter AVG/P50/P90/P99/MAX {b.jitter_us.avg}/{b.jitter_us.p50}/{b.jitter_us.p90}/{b.jitter_us.p99}/{b.jitter_us.max}µs (LMAX {b.jitter_us.lifetime_max}µs)
                    </span>
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiVisionBudgetOpen && uiVisionBudgetResult}
            {@const vbRep = uiVisionBudgetResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-vision-budget-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Vision Budget ({vbRep.verdict} · {vbRep.passed_boards}/{vbRep.total_boards} PASS · {vbRep.measured_boards} measured / {vbRep.derived_boards} derived)
                </span>
                <span
                  class="chip {visionBudgetVerdictChip(vbRep.worst_verdict)} mono"
                  data-esp-ui-vision-budget-verdict-pill
                >
                  {visionBudgetVerdictLabel(vbRep.worst_verdict)} · {(vbRep.worst_loop_utilization_permille / 10).toFixed(1)}%
                </span>
                <span class="chip info mono" data-esp-ui-vision-budget-dominant-pill>
                  Dominant: {vbRep.dominant_stage} · Overruns {vbRep.total_overrun_frames}/{vbRep.total_window_frames} ({(vbRep.worst_overrun_rate_permille / 10).toFixed(1)}%)
                </span>
                <span class="chip neu mono" data-esp-ui-vision-budget-total-pill>
                  Total P99/MAX/LMAX {vbRep.worst_total_p99_us}/{vbRep.worst_total_max_us}/{vbRep.worst_total_lifetime_max_us}µs
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiVisionBudget}
                  data-esp-ui-vision-budget-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiVisionBudgetOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each vbRep.boards as b (b.board)}
                {@const bLabel = unifiedUiTabs.find((t) => t.key === b.board)?.label ?? b.board}
                {@const bUtilPct = b.loop_utilization_permille / 10}
                {@const bBarPct = bUtilPct > 100 ? 100 : bUtilPct < 0 ? 0 : bUtilPct}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-vision-budget-board={b.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span
                      class="chip {visionBudgetSourceChip(b.source)} mono"
                      title={`Provenance: ${b.source}`}
                      data-esp-ui-vision-budget-board-source={b.board}
                    >
                      {b.source}
                    </span>
                    <span
                      class="chip {visionBudgetVerdictChip(b.budget_verdict)} mono"
                      data-esp-ui-vision-budget-board-verdict={b.board}
                    >
                      {visionBudgetVerdictLabel(b.budget_verdict)} · {bUtilPct.toFixed(1)}%
                    </span>
                    <span class="chip {b.passed ? 'ok' : 'err'} mono">
                      {b.verdict}
                    </span>
                    <span class="chip info mono" data-esp-ui-vision-budget-board-dominant={b.board}>
                      dom {b.dominant_stage} · target {b.target_period_us}µs
                    </span>
                    <span class="chip neu mono" data-esp-ui-vision-budget-board-total={b.board}>
                      total AVG/P50/P90/P99/MAX {b.total_us.avg}/{b.total_us.p50}/{b.total_us.p90}/{b.total_us.p99}/{b.total_us.max}µs (LMAX {b.total_us.lifetime_max}µs)
                    </span>
                    <span class="chip {b.overrun_frames > 0 ? 'warn' : 'neu'} mono">
                      overruns {b.overrun_frames}/{b.window.frames} ({(b.overrun_rate_permille / 10).toFixed(1)}%)
                    </span>
                  </div>

                  <div
                    style="height:4px;border-radius:999px;background:var(--neutral-bg);overflow:hidden"
                    title={`P99 loop utilization: ${bUtilPct.toFixed(1)}% (target ${b.target_period_us}µs)`}
                    data-esp-ui-vision-budget-board-bar={b.board}
                  >
                    <div
                      style={`height:100%;width:${bBarPct}%;background:${visionBudgetBarToken(b.budget_verdict)}`}
                    ></div>
                  </div>

                  <div
                    style="display:flex;flex-wrap:wrap;gap:4px;font-size:11px"
                    class="mono"
                    data-esp-ui-vision-budget-stages={b.board}
                  >
                    {#each visionBudgetStageEntries(b.stages) as st (st.name)}
                      <span
                        class="chip {st.name === b.dominant_stage ? 'info' : 'neu'} mono"
                        title={`${st.name}: AVG ${st.dist.avg}µs · P50 ${st.dist.p50}µs · P90 ${st.dist.p90}µs · P99 ${st.dist.p99}µs · MAX ${st.dist.max}µs · LMAX ${st.dist.lifetime_max}µs`}
                        data-esp-ui-vision-budget-stage={`${b.board}:${st.name}`}
                      >
                        {st.name} · avg {st.dist.avg} / p99 {st.dist.p99} / max {st.dist.max}µs
                      </span>
                    {/each}
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiVisionComplianceOpen && uiVisionComplianceResult}
            {@const vcRep = uiVisionComplianceResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-vision-compliance-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Vision Compliance ({vcRep.verdict} · {vcRep.passed_boards}/{vcRep.total_boards} PASS · {vcRep.measured_boards} measured / {vcRep.derived_boards} derived)
                </span>
                <span
                  class="chip {visionComplianceVerdictChip(vcRep.worst_overall)} mono"
                  data-esp-ui-vision-compliance-verdict-pill
                >
                  {visionComplianceVerdictLabel(vcRep.worst_overall)} · {(vcRep.floor_vision_score_permille / 10).toFixed(1)}%
                </span>
                <span class="chip info mono" data-esp-ui-vision-compliance-mask-pill>
                  Active ≥{vcRep.floor_active_count}/6 ({vcRep.common_active_mask_hex}) · P {vcRep.total_pass_count} / W {vcRep.total_warn_count} / F {vcRep.total_fail_count}
                </span>
                {#if vcRep.worst_check}
                  <span
                    class="chip {visionComplianceVerdictChip(vcRep.worst_overall)} mono"
                    data-esp-ui-vision-compliance-worst-pill
                  >
                    Worst: {vcRep.worst_check}
                  </span>
                {/if}
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiVisionCompliance}
                  data-esp-ui-vision-compliance-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiVisionComplianceOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each vcRep.boards as vb (vb.board)}
                {@const vbLabel = unifiedUiTabs.find((t) => t.key === vb.board)?.label ?? vb.board}
                {@const vbScorePct = vb.vision_score_permille / 10}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-vision-compliance-board={vb.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{vbLabel}</span>
                    <span class="chip {visionComplianceSourceChip(vb.source)} mono" title={`Provenance: ${vb.source}`}>
                      {vb.source}
                    </span>
                    <span
                      class="chip {visionComplianceVerdictChip(vb.overall)} mono"
                      data-esp-ui-vision-compliance-board-verdict={vb.board}
                    >
                      {visionComplianceVerdictLabel(vb.overall)} · {vbScorePct.toFixed(1)}%
                    </span>
                    <span class="chip {vb.passed ? 'ok' : 'err'} mono">
                      {vb.verdict}
                    </span>
                    <span class="chip info mono" data-esp-ui-vision-compliance-board-mask={vb.board}>
                      {vb.active_count}/6 ({vb.active_check_mask_hex}) · P {vb.pass_count} / W {vb.warn_count} / F {vb.fail_count}
                    </span>
                    {#if vb.worst_check}
                      <span
                        class="chip {visionComplianceVerdictChip(vb.overall)} mono"
                        data-esp-ui-vision-compliance-board-worst={vb.board}
                      >
                        worst {vb.worst_check}
                      </span>
                    {/if}
                  </div>

                  <div
                    style="height:4px;border-radius:999px;background:var(--neutral-bg);overflow:hidden"
                    title={`Vision compliance score: ${vbScorePct.toFixed(1)}%`}
                  >
                    <div
                      style={`height:100%;width:${Math.max(0, Math.min(100, vbScorePct))}%;background:${visionComplianceScoreToken(vb.overall)}`}
                    ></div>
                  </div>

                  {#if vb.checks.length > 0}
                    <div
                      style="display:flex;flex-wrap:wrap;gap:4px;font-size:11px"
                      class="mono"
                      data-esp-ui-vision-compliance-checks={vb.board}
                    >
                      {#each vb.checks as chk (`${chk.id}:${chk.name}`)}
                        <span
                          class="chip {visionComplianceVerdictChip(chk.verdict)} mono"
                          title={`#${chk.id} ${chk.name}: ${visionComplianceVerdictLabel(chk.verdict)} (detail ${chk.detail})`}
                          data-esp-ui-vision-compliance-check={`${vb.board}:${chk.name}`}
                        >
                          {chk.id}:{chk.name} · {visionComplianceVerdictLabel(chk.verdict)} ({chk.detail})
                        </span>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}

          {#if uiFleetBeaconsOpen && uiFleetBeaconsResult}
            {@const fbRep = uiFleetBeaconsResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-fleet-beacons-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Fleet Beacons ({fbRep.verdict} · {fbRep.passed_boards}/{fbRep.total_boards} PASS · {fbRep.measured_boards} measured / {fbRep.derived_boards} derived)
                </span>
                <span
                  class="chip {rollupVerdictChip(fbRep.worst_overall)} mono"
                  data-esp-ui-fleet-beacons-score-pill
                >
                  {rollupVerdictLabel(fbRep.worst_overall)} · Score {(fbRep.floor_fleet_health_score_permille / 10).toFixed(1)}%
                </span>
                <span class="chip info mono" data-esp-ui-fleet-beacons-nodes-pill>
                  Online {fbRep.total_online_nodes}{#if fbRep.total_stale_nodes > 0} (stale {fbRep.total_stale_nodes}){/if} · OK {fbRep.total_ok_nodes} · Warn {fbRep.total_warn_nodes} · Deg {fbRep.total_degraded_nodes} · Crit {fbRep.total_critical_nodes}
                </span>
                <span class="chip neu mono" data-esp-ui-fleet-beacons-latency-pill>
                  Worst loop {fbRep.worst_loop_max_us}µs · det {fbRep.worst_det_max_us}µs · Temp MAX {formatBeaconTempCx10(fbRep.worst_temp_max_c_x10)}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiFleetBeacons}
                  data-esp-ui-fleet-beacons-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiFleetBeaconsOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each fbRep.boards as fb (fb.board)}
                {@const fbLabel = unifiedUiTabs.find((t) => t.key === fb.board)?.label ?? fb.board}
                {@const fbScorePct = fb.fleet_health_score_permille / 10}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-fleet-beacons-board={fb.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{fbLabel}</span>
                    <span class="chip {fleetBeaconsSourceChip(fb.source)} mono" title={`Provenance: ${fb.source}`}>
                      {fb.source}
                    </span>
                    <span
                      class="chip {rollupVerdictChip(fb.worst_overall)} mono"
                      data-esp-ui-fleet-beacons-board-verdict={fb.board}
                    >
                      {rollupVerdictLabel(fb.worst_overall)} · {fbScorePct.toFixed(1)}%
                    </span>
                    <span class="chip {fb.passed ? 'ok' : 'err'} mono">
                      {fb.verdict}
                    </span>
                    <span class="chip info mono" data-esp-ui-fleet-beacons-board-counts={fb.board}>
                      On {fb.online_nodes}{#if fb.stale_nodes > 0} / Stale {fb.stale_nodes}{/if} · Deg {fb.degraded_nodes} · Crit {fb.critical_nodes}
                    </span>
                    <span class="mono" data-esp-ui-fleet-beacons-board-loop={fb.board}>
                      Loop AVG {fb.loop_max_us.avg} / P50 {fb.loop_max_us.p50} / P90 {fb.loop_max_us.p90} / P99 {fb.loop_max_us.p99} / MAX {fb.loop_max_us.max}µs · Det {fb.worst_det_max_us}µs
                    </span>
                    <span class="chip neu mono" data-esp-ui-fleet-beacons-board-temp={fb.board}>
                      Temp MAX {formatBeaconTempCx10(fb.temp_c_x10.max)}
                    </span>
                  </div>

                  <div
                    style="height:4px;border-radius:999px;background:var(--neutral-bg);overflow:hidden"
                    title={`Fleet health score: ${fbScorePct.toFixed(1)}%`}
                  >
                    <div
                      style={`height:100%;width:${Math.max(0, Math.min(100, fbScorePct))}%;background:${rollupScoreBarToken(fb.worst_overall, fb.fleet_health_score_permille)}`}
                    ></div>
                  </div>

                  {#if fb.nodes.length > 0}
                    <div
                      style="display:flex;flex-wrap:wrap;gap:4px;font-size:11px"
                      class="mono"
                      data-esp-ui-fleet-beacons-nodes={fb.board}
                    >
                      {#each fb.nodes as node (node.node_id_hash_hex)}
                        <span
                          class="chip {node.stale ? 'neu' : rollupVerdictChip(node.overall_verdict)} mono"
                          title={`Node ${node.node_id_hash_hex}: ${node.stale ? "stale" : "online"} (age ${node.age_ms}ms), ${rollupVerdictLabel(node.overall_verdict)} ${(node.health_score_permille / 10).toFixed(1)}%, loop P50 ${node.loop_p50_us}/P99 ${node.loop_p99_us}/MAX ${node.loop_max_us}µs, det P50 ${node.det_p50_us}/MAX ${node.det_max_us}µs, temp ${formatBeaconTempCx10(node.temp_c_x10)}, SRAM ${(node.sram_util_permille / 10).toFixed(1)}%, mask ${node.active_subsystem_mask_hex}, gaps ${node.seq_gaps}, ooo ${node.out_of_order}`}
                          data-esp-ui-fleet-beacons-node={`${fb.board}:${node.node_id_hash_hex}`}
                        >
                          {node.node_id_hash_hex}: {node.stale ? "stale" : rollupVerdictLabel(node.overall_verdict)} {(node.health_score_permille / 10).toFixed(0)}% · {node.loop_max_us}µs · {formatBeaconTempCx10(node.temp_c_x10)}
                        </span>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}

          {#if uiWorkSchedulerOpen && uiWorkSchedulerResult}
            {@const wsRep = uiWorkSchedulerResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-work-scheduler-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Work Scheduler ({wsRep.verdict} · {wsRep.passed_boards}/{wsRep.total_boards} PASS · {wsRep.measured_boards} measured / {wsRep.derived_boards} derived)
                </span>
                <span
                  class="chip {workSchedHealthChip(wsRep.worst_health)} mono"
                  data-esp-ui-work-scheduler-health-pill
                >
                  {workSchedHealthLabel(wsRep.worst_health)} · Headroom P50 ≥{wsRep.floor_headroom_p50_us}µs
                </span>
                <span class="chip info mono" data-esp-ui-work-scheduler-counts-pill>
                  Grants {wsRep.total_grants} · Deferred {wsRep.total_deferrals} · Collisions {wsRep.total_heavy_collisions_avoided}
                </span>
                <span
                  class="chip {wsRep.total_deadline_overrides > 0 ? 'err' : 'ok'} mono"
                  data-esp-ui-work-scheduler-overrides-pill
                >
                  Overrides {wsRep.total_deadline_overrides} · Worst EWMA {wsRep.worst_job_ewma_cost_us}µs
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiWorkScheduler}
                  data-esp-ui-work-scheduler-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiWorkSchedulerOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each wsRep.boards as wb (wb.board)}
                {@const wbLabel = unifiedUiTabs.find((t) => t.key === wb.board)?.label ?? wb.board}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-work-scheduler-board={wb.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{wbLabel}</span>
                    <span class="chip {workSchedSourceChip(wb.source)} mono" title={`Provenance: ${wb.source}`}>
                      {wb.source}
                    </span>
                    <span
                      class="chip {workSchedHealthChip(wb.health)} mono"
                      data-esp-ui-work-scheduler-board-health={wb.board}
                    >
                      {workSchedHealthLabel(wb.health)}
                    </span>
                    <span class="chip {wb.passed ? 'ok' : 'err'} mono">
                      {wb.verdict}
                    </span>
                    <span class="mono" data-esp-ui-work-scheduler-board-headroom={wb.board}>
                      Headroom AVG {wb.headroom_us.avg} / P50 {wb.headroom_us.p50} / P90 {wb.headroom_us.p90} / P99 {wb.headroom_us.p99} / MAX {wb.headroom_us.max}µs
                    </span>
                    <span class="chip info mono" data-esp-ui-work-scheduler-board-counters={wb.board}>
                      Defer {wb.total_deferrals} · Col {wb.heavy_collisions_avoided}
                    </span>
                    <span
                      class="chip {wb.total_deadline_overrides > 0 ? 'err' : 'ok'} mono"
                      data-esp-ui-work-scheduler-board-overrides={wb.board}
                    >
                      OV {wb.total_deadline_overrides}{#if wb.defer_age_frames.max > 0} · Age P99 {wb.defer_age_frames.p99}/MAX {wb.defer_age_frames.max}f{/if}
                    </span>
                  </div>

                  {#if wb.jobs.length > 0}
                    <div
                      style="display:flex;flex-wrap:wrap;gap:4px;font-size:11px"
                      class="mono"
                      data-esp-ui-work-scheduler-jobs={wb.board}
                    >
                      {#each wb.jobs as job (`${job.id}:${job.tag}`)}
                        <span
                          class="chip {job.deadline_overrides > 0 ? 'err' : job.deferrals > 0 ? 'warn' : 'neu'} mono"
                          title={`#${job.id} ${job.tag}: cadence ${job.cadence_frames}f, max_defer ${job.max_defer_frames}f, prio ${job.priority}, EWMA ${job.ewma_cost_us}µs (last ${job.last_actual_us}µs, max ${job.max_actual_us}µs), grants ${job.grants}, deferrals ${job.deferrals}, overrides ${job.deadline_overrides}`}
                          data-esp-ui-work-scheduler-job={`${wb.board}:${job.tag}`}
                        >
                          {job.tag}: {job.ewma_cost_us}µs · G {job.grants}{#if job.deferrals > 0} · D {job.deferrals}{/if}{#if job.deadline_overrides > 0} · OV {job.deadline_overrides}{/if}
                        </span>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}

          {#if uiDmaContentionOpen && uiDmaContentionResult}
            {@const dmaRep = uiDmaContentionResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-dma-contention-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  DMA Bus Contention ({dmaRep.verdict} · {dmaRep.passed_boards}/{dmaRep.total_boards} PASS · {dmaRep.measured_boards} measured / {dmaRep.derived_boards} derived)
                </span>
                <span
                  class="chip {dmaHealthChip(dmaRep.worst_health)} mono"
                  data-esp-ui-dma-contention-health-pill
                >
                  {dmaHealthLabel(dmaRep.worst_health)} · Stall P99 {dmaRep.worst_stall_p99_us}µs / MAX {dmaRep.worst_stall_max_us}µs
                </span>
                <span class="chip info mono" data-esp-ui-dma-contention-util-pill>
                  Bus Util P99 {(dmaRep.worst_bus_util_p99_permille / 10).toFixed(1)}% / MAX {(dmaRep.worst_bus_util_max_permille / 10).toFixed(1)}%
                </span>
                <span
                  class="chip {dmaRep.total_underruns + dmaRep.total_timeouts > 0 ? 'err' : 'ok'} mono"
                  data-esp-ui-dma-contention-faults-pill
                >
                  Underruns {dmaRep.total_underruns} · Timeouts {dmaRep.total_timeouts}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiDmaContention}
                  data-esp-ui-dma-contention-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiDmaContentionOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each dmaRep.boards as db (db.board)}
                {@const dbLabel = unifiedUiTabs.find((t) => t.key === db.board)?.label ?? db.board}
                {@const utilPct = db.peak_util_permille / 10}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-dma-contention-board={db.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{dbLabel}</span>
                    <span class="chip {dmaSourceChip(db.source)} mono" title={`Provenance: ${db.source}`}>
                      {db.source}
                    </span>
                    <span
                      class="chip {dmaHealthChip(db.health)} mono"
                      data-esp-ui-dma-contention-board-health={db.board}
                    >
                      {dmaHealthLabel(db.health)}
                    </span>
                    <span class="chip {db.passed ? 'ok' : 'err'} mono">
                      {db.verdict}
                    </span>
                    <span class="chip info mono" data-esp-ui-dma-contention-board-dominant={db.board}>
                      Dom {db.dominant_channel || "none"}
                    </span>
                    <span class="mono" data-esp-ui-dma-contention-board-stall={db.board}>
                      Stall AVG {db.stall_us.avg} / P50 {db.stall_us.p50} / P90 {db.stall_us.p90} / P99 {db.stall_us.p99} / MAX {db.stall_us.max}µs
                    </span>
                    <span class="mono">
                      Peak {db.peak_kib_per_s}/{db.bus_budget_kib_per_s} KiB/s ({utilPct.toFixed(1)}%)
                    </span>
                    <span
                      class="chip {db.underruns + db.timeouts > 0 ? 'err' : 'ok'} mono"
                      data-esp-ui-dma-contention-board-faults={db.board}
                    >
                      UR {db.underruns} · TO {db.timeouts}
                    </span>
                  </div>

                  <div
                    style="display:flex;width:100%;height:7px;border-radius:4px;overflow:hidden;background:var(--neutral-bg);border:1px solid var(--glass-border)"
                    title={`DMA bus utilization peak ${utilPct.toFixed(1)}% (${db.peak_util_permille}/1000, budget ${db.bus_budget_kib_per_s} KiB/s)`}
                    data-esp-ui-dma-contention-util-bar={db.board}
                  >
                    <div
                      style={`width:${clampPct(utilPct).toFixed(1)}%;height:100%;background:${dmaUtilBarToken(db.health, db.peak_util_permille)}`}
                    ></div>
                  </div>

                  {#if db.channels.length > 0}
                    <div
                      style="display:flex;flex-wrap:wrap;gap:4px;font-size:11px"
                      class="mono"
                      data-esp-ui-dma-contention-channels={db.board}
                    >
                      {#each db.channels as ch (`${ch.idx}:${ch.name}`)}
                        <span
                          class="chip {ch.underruns + ch.timeouts > 0 ? 'err' : ch.name === db.dominant_channel ? 'warn' : 'neu'} mono"
                          title={`#${ch.idx} ${ch.name}: ${ch.window_kib} KiB (${ch.bytes} B), stall peak ${ch.window_peak_stall_us}µs (lifetime ${ch.lifetime_peak_stall_us}µs), underruns ${ch.underruns}, timeouts ${ch.timeouts}`}
                          data-esp-ui-dma-contention-channel={`${db.board}:${ch.name}`}
                        >
                          {ch.name}: {ch.window_peak_stall_us}µs · {ch.window_kib} KiB{#if ch.underruns + ch.timeouts > 0} · UR {ch.underruns}/TO {ch.timeouts}{/if}
                        </span>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}

          {#if uiHealthRollupOpen && uiHealthRollupResult}
            {@const hrRep = uiHealthRollupResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-health-rollup-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  16-Subsystem Health Rollup ({hrRep.verdict} · {hrRep.passed_boards}/{hrRep.total_boards} PASS · {hrRep.measured_boards} measured / {hrRep.derived_boards} derived)
                </span>
                <span
                  class="chip {rollupVerdictChip(hrRep.worst_overall)} mono"
                  data-esp-ui-health-rollup-score-pill
                >
                  {rollupVerdictLabel(hrRep.worst_overall)} · {(hrRep.floor_health_score_permille / 10).toFixed(1)}%
                </span>
                <span class="chip info mono" data-esp-ui-health-rollup-mask-pill>
                  Active ≥{hrRep.floor_active_subsystems}/16 · Common {hrRep.common_active_subsystem_mask_hex}
                </span>
                <span
                  class="chip {hrRep.total_critical_count + hrRep.total_degraded_count > 0 ? 'err' : hrRep.total_warn_count > 0 ? 'warn' : 'ok'} mono"
                  data-esp-ui-health-rollup-counts-pill
                >
                  OK {hrRep.total_ok_count} · Warn {hrRep.total_warn_count} · Deg {hrRep.total_degraded_count} · Crit {hrRep.total_critical_count}{#if hrRep.worst_subsystem_tag} · Worst {hrRep.worst_subsystem_tag}{/if}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiHealthRollup}
                  data-esp-ui-health-rollup-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiHealthRollupOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each hrRep.boards as hb (hb.board)}
                {@const hbLabel = unifiedUiTabs.find((t) => t.key === hb.board)?.label ?? hb.board}
                {@const scorePct = hb.health_score_permille / 10}
                {@const subById = new Map(hb.subsystems.map((s) => [s.id, s]))}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-health-rollup-board={hb.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{hbLabel}</span>
                    <span class="chip {rollupSourceChip(hb.source)} mono" title={`Provenance: ${hb.source}`}>
                      {hb.source}
                    </span>
                    <span
                      class="chip {rollupVerdictChip(hb.overall)} mono"
                      data-esp-ui-health-rollup-board-overall={hb.board}
                    >
                      {rollupVerdictLabel(hb.overall)} · {scorePct.toFixed(1)}%
                    </span>
                    <span class="chip {hb.passed ? 'ok' : 'err'} mono">
                      {hb.verdict}
                    </span>
                    <span class="chip info mono" data-esp-ui-health-rollup-board-mask={hb.board}>
                      {hb.active_count}/16 ({hb.active_subsystem_mask_hex})
                    </span>
                    <span class="mono">
                      OK {hb.ok_count} · Warn {hb.warn_count} · Deg {hb.degraded_count} · Crit {hb.critical_count}
                    </span>
                    {#if hb.worst_subsystem_tag}
                      <span class="chip {rollupVerdictChip(hb.overall)} mono" data-esp-ui-health-rollup-board-worst={hb.board}>
                        Worst {hb.worst_subsystem_tag}
                      </span>
                    {/if}
                  </div>

                  <div
                    style="display:flex;width:100%;height:7px;border-radius:4px;overflow:hidden;background:var(--neutral-bg);border:1px solid var(--glass-border)"
                    title={`Health score ${scorePct.toFixed(1)}% (${hb.health_score_permille}/1000)`}
                    data-esp-ui-health-rollup-score-bar={hb.board}
                  >
                    <div
                      style={`width:${clampPct(scorePct).toFixed(1)}%;height:100%;background:${rollupScoreBarToken(hb.overall, hb.health_score_permille)}`}
                    ></div>
                  </div>

                  <div
                    style="display:grid;grid-template-columns:repeat(auto-fill,minmax(98px,1fr));gap:4px;font-size:11px"
                    class="mono"
                    data-esp-ui-health-rollup-grid={hb.board}
                  >
                    {#each CANONICAL_ROLLUP_SUBSYSTEMS as subName, subId (subName)}
                      {@const entry = subById.get(subId)}
                      {#if entry}
                        <span
                          class="chip {rollupVerdictChip(entry.verdict)} mono"
                          style="justify-content:space-between;width:100%"
                          title={`#${subId} ${subName}: ${entry.verdict} (detail ${entry.detail})`}
                          data-esp-ui-health-rollup-sub={`${hb.board}:${subName}`}
                        >
                          <span>{subName}</span>
                          <span>{rollupVerdictLabel(entry.verdict)}</span>
                        </span>
                      {:else}
                        <span
                          class="chip neu mono"
                          style="justify-content:space-between;width:100%;opacity:0.55"
                          title={`#${subId} ${subName}: not observed on this board`}
                          data-esp-ui-health-rollup-sub={`${hb.board}:${subName}`}
                        >
                          <span>{subName}</span>
                          <span>--</span>
                        </span>
                      {/if}
                    {/each}
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiCoreBalanceOpen && uiCoreBalanceResult}
            {@const cbRep = uiCoreBalanceResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-core-balance-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  SMP Core Balance ({cbRep.verdict} · {cbRep.passed_boards}/{cbRep.total_boards} PASS · {cbRep.measured_boards} measured / {cbRep.derived_boards} derived · {cbRep.dual_core_boards} dual / {cbRep.single_core_boards} 1-core)
                </span>
                <span
                  class="chip {coreBalanceHealthChip(cbRep.worst_health)} mono"
                  data-esp-ui-core-balance-health-pill
                >
                  {coreBalanceHealthLabel(cbRep.worst_health)} · {(cbRep.floor_parallel_efficiency_permille / 10).toFixed(1)}% eff
                </span>
                <span class="chip info mono" data-esp-ui-core-balance-peaks-pill>
                  C0 MAX {(cbRep.worst_core0_max_permille / 10).toFixed(1)}% · C1 MAX {(cbRep.worst_core1_max_permille / 10).toFixed(1)}% · Imb MAX {(cbRep.worst_imbalance_max_permille / 10).toFixed(1)}%
                </span>
                <span
                  class="chip {cbRep.total_saturated_frames + cbRep.total_starved_peer_frames > 0 ? 'err' : cbRep.total_skewed_frames > 0 ? 'warn' : 'ok'} mono"
                  data-esp-ui-core-balance-anomalies-pill
                >
                  Sat {cbRep.total_saturated_core0_frames}/{cbRep.total_saturated_core1_frames} · Starved {cbRep.total_starved_peer_frames} · Skewed {cbRep.total_skewed_frames}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiCoreBalance}
                  data-esp-ui-core-balance-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiCoreBalanceOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each cbRep.boards as cb (cb.board)}
                {@const cbLabel = unifiedUiTabs.find((t) => t.key === cb.board)?.label ?? cb.board}
                {@const c0Pct = cb.last_core0_permille / 10}
                {@const c1Pct = cb.last_core1_permille / 10}
                {@const effPct = cb.parallel_efficiency_permille / 10}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-core-balance-board={cb.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{cbLabel}</span>
                    <span class="chip {coreBalanceSourceChip(cb.source)} mono" title={`Provenance: ${cb.source}`}>
                      {cb.source}
                    </span>
                    <span class="chip neu mono">
                      {cb.dual_core ? `${cb.core_count}-core SMP` : "1-core"}
                    </span>
                    <span
                      class="chip {coreBalanceHealthChip(cb.health)} mono"
                      data-esp-ui-core-balance-board-health={cb.board}
                    >
                      {coreBalanceHealthLabel(cb.health)}
                    </span>
                    <span class="chip {cb.passed ? 'ok' : 'err'} mono">
                      {cb.verdict}
                    </span>
                    <span class="chip info mono" data-esp-ui-core-balance-board-eff={cb.board}>
                      Eff {effPct.toFixed(1)}%
                    </span>
                    <span class="mono">
                      C0 {c0Pct.toFixed(1)}% · {cb.dual_core ? `C1 ${c1Pct.toFixed(1)}% · Imb ${(cb.last_imbalance_permille / 10).toFixed(1)}%` : "C1 N/A (1-core)"}
                    </span>
                    <span class="mono">
                      Sat {cb.window.saturated_core0_frames}/{cb.window.saturated_core1_frames} · Starved {cb.window.starved_peer_frames} · Skewed {cb.window.skewed_frames} ({cb.window.frames}f)
                    </span>
                  </div>

                  <div style="display:flex;flex-wrap:wrap;gap:8px;align-items:center;font-size:11px" class="mono">
                    <div style="flex:1 1 180px;display:flex;align-items:center;gap:6px">
                      <span>C0</span>
                      <div
                        style="flex:1;height:7px;border-radius:4px;overflow:hidden;background:var(--neutral-bg);border:1px solid var(--glass-border)"
                        title={`Core 0: last ${c0Pct.toFixed(1)}%, AVG ${(cb.core0_permille.avg / 10).toFixed(1)}%, P50 ${(cb.core0_permille.p50 / 10).toFixed(1)}%, P90 ${(cb.core0_permille.p90 / 10).toFixed(1)}%, P99 ${(cb.core0_permille.p99 / 10).toFixed(1)}%, MAX ${(cb.core0_permille.max / 10).toFixed(1)}%`}
                        data-esp-ui-core-balance-c0-bar={cb.board}
                      >
                        <div
                          style={`width:${clampPct(c0Pct).toFixed(1)}%;height:100%;background:${coreBalanceBarToken(cb.last_core0_permille, cb.health)}`}
                        ></div>
                      </div>
                      <span>{c0Pct.toFixed(1)}%</span>
                    </div>
                    {#if cb.dual_core}
                      <div style="flex:1 1 180px;display:flex;align-items:center;gap:6px">
                        <span>C1</span>
                        <div
                          style="flex:1;height:7px;border-radius:4px;overflow:hidden;background:var(--neutral-bg);border:1px solid var(--glass-border)"
                          title={`Core 1: last ${c1Pct.toFixed(1)}%, AVG ${(cb.core1_permille.avg / 10).toFixed(1)}%, P50 ${(cb.core1_permille.p50 / 10).toFixed(1)}%, P90 ${(cb.core1_permille.p90 / 10).toFixed(1)}%, P99 ${(cb.core1_permille.p99 / 10).toFixed(1)}%, MAX ${(cb.core1_permille.max / 10).toFixed(1)}%`}
                          data-esp-ui-core-balance-c1-bar={cb.board}
                        >
                          <div
                            style={`width:${clampPct(c1Pct).toFixed(1)}%;height:100%;background:${coreBalanceBarToken(cb.last_core1_permille, cb.health)}`}
                          ></div>
                        </div>
                        <span>{c1Pct.toFixed(1)}%</span>
                      </div>
                    {/if}
                  </div>

                  <div style="display:flex;flex-wrap:wrap;gap:6px;font-size:11px" class="mono">
                    <span class="chip neu mono">
                      C0 AVG/P50/P90/P99/MAX {(cb.core0_permille.avg / 10).toFixed(1)}/{(cb.core0_permille.p50 / 10).toFixed(1)}/{(cb.core0_permille.p90 / 10).toFixed(1)}/{(cb.core0_permille.p99 / 10).toFixed(1)}/{(cb.core0_permille.max / 10).toFixed(1)}%
                    </span>
                    {#if cb.dual_core}
                      <span class="chip neu mono">
                        C1 AVG/P50/P90/P99/MAX {(cb.core1_permille.avg / 10).toFixed(1)}/{(cb.core1_permille.p50 / 10).toFixed(1)}/{(cb.core1_permille.p90 / 10).toFixed(1)}/{(cb.core1_permille.p99 / 10).toFixed(1)}/{(cb.core1_permille.max / 10).toFixed(1)}%
                      </span>
                      <span class="chip neu mono">
                        Imb P50/P99/MAX {(cb.imbalance_permille.p50 / 10).toFixed(1)}/{(cb.imbalance_permille.p99 / 10).toFixed(1)}/{(cb.imbalance_permille.max / 10).toFixed(1)}%
                      </span>
                    {/if}
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiMaxLatencySlaOpen && uiMaxLatencySlaResult}
            {@const slaRep = uiMaxLatencySlaResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-max-latency-sla-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Hard-MAX Latency SLA ({slaRep.verdict} · {slaRep.passed_boards}/{slaRep.total_boards} PASS · {slaRep.measured_boards} measured / {slaRep.derived_boards} derived)
                </span>
                <span
                  class="chip {slaVerdictChip(slaRep.worst_sla_verdict)} mono"
                  data-esp-ui-max-latency-sla-verdict-pill
                >
                  {slaVerdictLabel(slaRep.worst_sla_verdict)} · {(slaRep.floor_compliance_permille / 10).toFixed(1)}%
                </span>
                <span class="chip info mono" data-esp-ui-max-latency-sla-loop-pill>
                  Loop MAX {(slaRep.worst_loop_window_max_us / 1000).toFixed(1)} / {(slaRep.loop_max_budget_us / 1000).toFixed(1)}ms{#if slaRep.worst_loop_excess_us > 0} (+{(slaRep.worst_loop_excess_us / 1000).toFixed(1)}ms){/if}
                </span>
                <span
                  class="chip {slaRep.total_breach_frames > 0 ? 'err' : 'ok'} mono"
                  data-esp-ui-max-latency-sla-breaches-pill
                >
                  Breaches {slaRep.total_breach_frames}/{slaRep.total_frames} · Streak {slaRep.worst_consecutive_breach_streak} · Action {slaActionLabel(slaRep.worst_recommended_action)}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiMaxLatencySla}
                  data-esp-ui-max-latency-sla-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiMaxLatencySlaOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each slaRep.boards as sb (sb.board)}
                {@const sbLabel = unifiedUiTabs.find((t) => t.key === sb.board)?.label ?? sb.board}
                {@const budgetUs = Math.max(1, sb.loop_max_budget_us)}
                {@const loopPct = (sb.loop_window_max_us / budgetUs) * 100}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-max-latency-sla-board={sb.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{sbLabel}</span>
                    <span class="chip {slaSourceChip(sb.source)} mono" title={`Provenance: ${sb.source}`}>
                      {sb.source}
                    </span>
                    <span
                      class="chip {slaVerdictChip(sb.sla_verdict)} mono"
                      data-esp-ui-max-latency-sla-board-verdict={sb.board}
                    >
                      {slaVerdictLabel(sb.sla_verdict)} · {(sb.compliance_permille / 10).toFixed(1)}%
                    </span>
                    <span class="chip {sb.passed ? 'ok' : 'err'} mono">
                      {sb.verdict}
                    </span>
                    <span class="mono">
                      Loop MAX {(sb.loop_window_max_us / 1000).toFixed(2)}/{(sb.loop_max_budget_us / 1000).toFixed(1)}ms ({loopPct.toFixed(0)}%)
                    </span>
                    <span
                      class="chip {sb.worst_offender_stage ? 'warn' : 'neu'} mono"
                      data-esp-ui-max-latency-sla-board-offender={sb.board}
                    >
                      Offender {sb.worst_offender_stage || "none"}
                    </span>
                    <span class="chip neu mono">
                      Action {slaActionLabel(sb.recommended_action)}
                    </span>
                    <span class="mono">
                      Breaches {sb.breach_frames}/{sb.frames} · Streak {sb.max_breach_streak}
                    </span>
                  </div>

                  <div
                    style="display:flex;width:100%;height:7px;border-radius:4px;overflow:hidden;background:var(--neutral-bg);border:1px solid var(--glass-border)"
                    title={`Loop MAX ${sb.loop_window_max_us}µs vs ${sb.loop_max_budget_us}µs SLA budget (${loopPct.toFixed(1)}%)`}
                    data-esp-ui-max-latency-sla-bar={sb.board}
                  >
                    <div
                      style={`width:${clampPct(loopPct).toFixed(1)}%;height:100%;background:${slaBarToken(sb.sla_verdict, loopPct)}`}
                    ></div>
                  </div>

                  {#if sb.stages.length > 0}
                    <div style="display:flex;flex-wrap:wrap;gap:6px;font-size:11px" class="mono">
                      {#each sb.stages as st (st.tag)}
                        <span
                          class="chip {st.breach_count > 0 ? 'err' : 'neu'} mono"
                          title={`Stage ${st.tag}: window MAX ${st.window_max_us}µs / budget ${st.max_budget_us}µs (life ${st.lifetime_max_us}µs, breaches ${st.breach_count})`}
                        >
                          {st.tag} {(st.window_max_us / 1000).toFixed(1)}/{(st.max_budget_us / 1000).toFixed(1)}ms{#if st.worst_breach_excess_us > 0} (+{(st.worst_breach_excess_us / 1000).toFixed(1)}ms){/if}
                        </span>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}

          {#if uiExposureOpen && uiExposureResult}
            {@const exRep = uiExposureResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-exposure-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Exposure / AE ({exRep.verdict} · {exRep.passed_boards}/{exRep.total_boards} PASS · {exRep.measured_boards} measured / {exRep.derived_boards} derived)
                </span>
                <span
                  class="chip {exposureHealthChip(exRep.worst_health)} mono"
                  data-esp-ui-exposure-health-pill
                >
                  {exposureHealthLabel(exRep.worst_health)}
                </span>
                <span class="chip info mono" data-esp-ui-exposure-timing-pill>
                  Exp P99 {(exRep.worst_exposure_p99_us / 1000).toFixed(1)}ms · MAX {(exRep.worst_exposure_max_us / 1000).toFixed(1)}ms · Gain {fmtGainQ8(exRep.worst_gain_q8_max)}
                </span>
                <span
                  class="chip {exRep.total_budget_exceeded_frames + exRep.total_fault_frames > 0 ? 'err' : exRep.total_clipped_frames + exRep.total_saturated_gain_frames > 0 ? 'warn' : 'ok'} mono"
                  data-esp-ui-exposure-anomalies-pill
                >
                  BudgetEx {exRep.total_budget_exceeded_frames} · Clip {exRep.total_clipped_frames} · SatGain {exRep.total_saturated_gain_frames} · Fault {exRep.total_fault_frames}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiExposure}
                  data-esp-ui-exposure-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiExposureOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each exRep.boards as eb (eb.board)}
                {@const ebLabel = unifiedUiTabs.find((t) => t.key === eb.board)?.label ?? eb.board}
                {@const budgetUs = Math.max(1, eb.last.frame_budget_us)}
                {@const budgetPct = (eb.last.exposure_us / budgetUs) * 100}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-exposure-board={eb.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{ebLabel}</span>
                    <span class="chip {exposureSourceChip(eb.source)} mono" title={`Provenance: ${eb.source}`}>
                      {eb.source}
                    </span>
                    <span
                      class="chip {exposureHealthChip(eb.health)} mono"
                      data-esp-ui-exposure-board-health={eb.board}
                    >
                      {exposureHealthLabel(eb.health)}
                    </span>
                    <span class="chip {eb.passed ? 'ok' : 'err'} mono">
                      {eb.verdict}
                    </span>
                    <span class="chip neu mono" data-esp-ui-exposure-board-ae={eb.board}>
                      AE {eb.ae_state}
                    </span>
                    <span class="mono">
                      exp {eb.last.exposure_us}µs / {eb.last.frame_budget_us}µs ({budgetPct.toFixed(0)}%)
                    </span>
                    <span class="mono">
                      gain {fmtGainQ8(eb.last.gain_q8)}
                    </span>
                    <span class="mono">
                      luma {eb.last.mean_luma}/255
                    </span>
                    <span class="chip {eb.driver_fault || eb.window.budget_exceeded_frames > 0 ? 'err' : eb.window.clipped_frames + eb.window.saturated_gain_frames > 0 ? 'warn' : 'neu'} mono">
                      BEx {eb.window.budget_exceeded_frames} · Clip {eb.window.clipped_frames} · Sat {eb.window.saturated_gain_frames} · Flt {eb.window.fault_frames}
                    </span>
                  </div>

                  <div
                    style="display:flex;width:100%;height:7px;border-radius:4px;overflow:hidden;background:var(--neutral-bg);border:1px solid var(--glass-border)"
                    title={`Exposure ${eb.last.exposure_us}µs vs ${eb.last.frame_budget_us}µs frame budget (${budgetPct.toFixed(1)}%)`}
                    data-esp-ui-exposure-bar={eb.board}
                  >
                    <div
                      style={`width:${clampPct(budgetPct).toFixed(1)}%;height:100%;background:${exposureBarToken(eb.health, budgetPct)}`}
                    ></div>
                  </div>

                  <div style="display:flex;flex-wrap:wrap;gap:12px;font-size:11px" class="mono">
                    <span>
                      Exp AVG/P50/P90/P99/MAX {eb.exposure_us.avg}/{eb.exposure_us.p50}/{eb.exposure_us.p90}/{eb.exposure_us.p99}/{eb.exposure_us.max}µs (life {eb.exposure_us.lifetime_max}µs)
                    </span>
                    <span>
                      Gain P50/P99/MAX {fmtGainQ8(eb.gain_q8.p50)}/{fmtGainQ8(eb.gain_q8.p99)}/{fmtGainQ8(eb.gain_q8.max)} (life {fmtGainQ8(eb.gain_q8.lifetime_max)})
                    </span>
                    <span>
                      Luma AVG/P50/P99/MAX {eb.mean_luma.avg}/{eb.mean_luma.p50}/{eb.mean_luma.p99}/{eb.mean_luma.max}
                    </span>
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiMemoryHeadroomOpen && uiMemoryHeadroomResult}
            {@const mhRep = uiMemoryHeadroomResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-memory-headroom-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Memory Headroom ({mhRep.verdict} · {mhRep.passed_boards}/{mhRep.total_boards} PASS · {mhRep.measured_boards} measured / {mhRep.derived_boards} derived)
                </span>
                <span
                  class="chip {memoryHealthChip(mhRep.worst_health)} mono"
                  data-esp-ui-memory-health-pill
                >
                  {memoryHealthLabel(mhRep.worst_health)} · SRAM {(mhRep.worst_sram_util_permille / 10).toFixed(1)}%
                </span>
                {#if mhRep.psram_present_boards > 0}
                  <span
                    class="chip {mhRep.worst_psram_util_permille >= 900 ? 'err' : mhRep.worst_psram_util_permille >= 750 ? 'warn' : 'info'} mono"
                    data-esp-ui-memory-psram-pill
                  >
                    PSRAM {(mhRep.worst_psram_util_permille / 10).toFixed(1)}% ({mhRep.psram_present_boards}/{mhRep.total_boards})
                  </span>
                {:else}
                  <span class="chip neu mono" data-esp-ui-memory-psram-pill>
                    0-PSRAM
                  </span>
                {/if}
                <span class="chip {mhRep.worst_stack_util_permille >= 800 ? 'err' : mhRep.worst_stack_util_permille >= 650 ? 'warn' : 'neu'} mono">
                  Stack {(mhRep.worst_stack_util_permille / 10).toFixed(1)}% · Frag {(mhRep.worst_heap_frag_permille / 10).toFixed(1)}%
                </span>
                <span
                  class="chip {mhRep.total_oom_events + mhRep.total_lifetime_oom_events > 0 ? 'err' : 'ok'} mono"
                  data-esp-ui-memory-oom-pill
                >
                  OOM {mhRep.total_oom_events}/{mhRep.total_lifetime_oom_events}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiMemoryHeadroom}
                  data-esp-ui-memory-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiMemoryHeadroomOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each mhRep.boards as mb (mb.board)}
                {@const mbLabel = unifiedUiTabs.find((t) => t.key === mb.board)?.label ?? mb.board}
                {@const sramPct = mb.sram.window_max_util_permille / 10}
                {@const psramPct = mb.psram.window_max_util_permille / 10}
                {@const stackPct = mb.stack.window_max_util_permille / 10}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-memory-board={mb.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{mbLabel}</span>
                    <span class="chip {memorySourceChip(mb.source)} mono" title={`Provenance: ${mb.source}`}>
                      {mb.source}
                    </span>
                    <span class="chip {memoryHealthChip(mb.health)} mono">
                      {memoryHealthLabel(mb.health)}
                    </span>
                    <span class="chip {mb.passed ? 'ok' : 'err'} mono">
                      {mb.verdict}
                    </span>
                    {#if !mb.psram.present}
                      <span class="chip neu mono" data-esp-ui-memory-board-zero-psram={mb.board}>
                        0-PSRAM
                      </span>
                    {/if}
                    <span class="chip {mb.oom_events + mb.lifetime_oom_events > 0 ? 'err' : 'neu'} mono">
                      OOM {mb.oom_events}/{mb.lifetime_oom_events}
                    </span>
                    <span class="mono">
                      Frag SRAM {(mb.sram.window_max_frag_permille / 10).toFixed(1)}%
                      {#if mb.psram.present}
                        · PSRAM {(mb.psram.window_max_frag_permille / 10).toFixed(1)}%
                      {/if}
                    </span>
                  </div>

                  <div style="display:flex;flex-direction:column;gap:4px;font-size:11px" class="mono">
                    <div style="display:flex;justify-content:space-between;gap:8px">
                      <span>
                        SRAM {sramPct.toFixed(1)}% ({Math.round(mb.sram.used_bytes / 1024)}/{Math.round(mb.sram.total_bytes / 1024)} KiB · free {Math.round(mb.sram.free_bytes / 1024)} KiB)
                      </span>
                      <span>
                        P50/P90/P99/MAX {mb.sram.used_kb.p50}/{mb.sram.used_kb.p90}/{mb.sram.used_kb.p99}/{mb.sram.used_kb.max} KiB
                      </span>
                    </div>
                    <div
                      style="display:flex;width:100%;height:7px;border-radius:4px;overflow:hidden;background:var(--neutral-bg);border:1px solid var(--glass-border)"
                      data-esp-ui-memory-sram-bar={mb.board}
                    >
                      <div
                        style={`width:${clampPct(sramPct).toFixed(1)}%;height:100%;background:${memoryBarToken(mb.sram.window_max_util_permille, 750, 850)}`}
                      ></div>
                    </div>

                    {#if mb.psram.present}
                      <div style="display:flex;justify-content:space-between;gap:8px;margin-top:2px">
                        <span>
                          PSRAM {psramPct.toFixed(1)}% ({Math.round(mb.psram.used_bytes / 1024)}/{Math.round(mb.psram.total_bytes / 1024)} KiB · free {Math.round(mb.psram.free_bytes / 1024)} KiB)
                        </span>
                        <span>
                          P50/P90/P99/MAX {mb.psram.used_kb.p50}/{mb.psram.used_kb.p90}/{mb.psram.used_kb.p99}/{mb.psram.used_kb.max} KiB
                        </span>
                      </div>
                      <div
                        style="display:flex;width:100%;height:7px;border-radius:4px;overflow:hidden;background:var(--neutral-bg);border:1px solid var(--glass-border)"
                        data-esp-ui-memory-psram-bar={mb.board}
                      >
                        <div
                          style={`width:${clampPct(psramPct).toFixed(1)}%;height:100%;background:${memoryBarToken(mb.psram.window_max_util_permille, 800, 900)}`}
                        ></div>
                      </div>
                    {/if}

                    <div style="display:flex;justify-content:space-between;gap:8px;margin-top:2px">
                      <span>
                        Stack {stackPct.toFixed(1)}% ({mb.stack.cores.map((c) => `c${c.core} ${(c.used_bytes / 1024).toFixed(1)}/${(c.total_bytes / 1024).toFixed(0)}K`).join(" · ")})
                      </span>
                      <span>
                        Peak P99/MAX {(mb.stack.peak_bytes.p99 / 1024).toFixed(1)}/{(mb.stack.peak_bytes.max / 1024).toFixed(1)} KiB
                      </span>
                    </div>
                    <div
                      style="display:flex;width:100%;height:6px;border-radius:3px;overflow:hidden;background:var(--neutral-bg);border:1px solid var(--glass-border)"
                      data-esp-ui-memory-stack-bar={mb.board}
                    >
                      <div
                        style={`width:${clampPct(stackPct).toFixed(1)}%;height:100%;background:${memoryBarToken(mb.stack.window_max_util_permille, 700, 800)}`}
                      ></div>
                    </div>
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiFramePacerOpen && uiFramePacerResult}
            {@const fpRep = uiFramePacerResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-frame-pacer-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Frame Pacer ({fpRep.verdict} · {fpRep.passed_boards}/{fpRep.total_boards} PASS · {fpRep.measured_boards} measured / {fpRep.derived_boards} derived)
                </span>
                <span
                  class="chip {pacingVerdictChip(fpRep.worst_pacing_verdict)} mono"
                  data-esp-ui-frame-pacer-verdict-pill
                >
                  {pacingVerdictLabel(fpRep.worst_pacing_verdict)} · {(fpRep.floor_on_time_permille / 10).toFixed(1)}% ({fpRep.floor_on_time_permille}‰)
                </span>
                <span
                  class="chip {fpRep.total_severe_slip_frames > 0 ? 'err' : fpRep.total_single_slip_frames + fpRep.total_double_slip_frames > 0 ? 'warn' : 'ok'} mono"
                  data-esp-ui-frame-pacer-slips-pill
                >
                  Slips 1x:{fpRep.total_single_slip_frames} · 2x:{fpRep.total_double_slip_frames} · Sev:{fpRep.total_severe_slip_frames}
                </span>
                <span class="chip {fpRep.total_vsync_timeout_count + fpRep.total_underrun_count > 0 ? 'err' : 'neu'} mono">
                  VSYNC {fpRep.total_vsync_timeout_count} · UR {fpRep.total_underrun_count}
                </span>
                <span class="mono">
                  Period P99 {(fpRep.worst_frame_period_p99_us / 1000).toFixed(1)}ms · MAX {(fpRep.worst_frame_period_max_us / 1000).toFixed(1)}ms
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiFramePacer}
                  data-esp-ui-frame-pacer-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiFramePacerOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each fpRep.boards as pb (pb.board)}
                {@const pbLabel = unifiedUiTabs.find((t) => t.key === pb.board)?.label ?? pb.board}
                {@const onTimePct = pb.on_time_permille / 10}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-frame-pacer-board={pb.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{pbLabel}</span>
                    <span class="chip {pacerSourceChip(pb.source)} mono" title={`Provenance: ${pb.source}`}>
                      {pb.source}
                    </span>
                    <span class="chip {pacingVerdictChip(pb.pacing_verdict)} mono">
                      {pacingVerdictLabel(pb.pacing_verdict)} · {onTimePct.toFixed(1)}%
                    </span>
                    <span class="chip {pb.passed ? 'ok' : 'err'} mono">
                      {pb.verdict}
                    </span>
                    <span class="mono">
                      Nominal {(pb.nominal_period_us / 1000).toFixed(2)}ms · {pb.frames} frames
                    </span>
                    <span class="mono">
                      OT {pb.on_time_frames} · Jit {pb.jitter_frames} · 1x {pb.single_slip_frames} · 2x {pb.double_slip_frames} · Sev {pb.severe_slip_frames}
                    </span>
                    <span class="mono">
                      VSYNC {pb.vsync_timeout_count} · UR {pb.underrun_count}
                    </span>
                  </div>

                  <div
                    style="display:flex;width:100%;height:8px;border-radius:4px;overflow:hidden;background:var(--neutral-bg);border:1px solid var(--glass-border)"
                    title={`On-time frames: ${pb.on_time_frames}/${pb.frames} (${onTimePct.toFixed(1)}%)`}
                    data-esp-ui-frame-pacer-bar={pb.board}
                  >
                    <div
                      style={`width:${Math.max(0, Math.min(100, onTimePct)).toFixed(1)}%;height:100%;background:${pacingBarToken(pb.pacing_verdict)}`}
                    ></div>
                  </div>

                  <div style="display:flex;flex-wrap:wrap;gap:12px;font-size:11px" class="mono">
                    <span>
                      Period AVG/P50/P90/P99/MAX {(pb.frame_period_us.avg_us / 1000).toFixed(1)}/{(pb.frame_period_us.p50_us / 1000).toFixed(1)}/{(pb.frame_period_us.p90_us / 1000).toFixed(1)}/{(pb.frame_period_us.p99_us / 1000).toFixed(1)}/{(pb.frame_period_us.max_us / 1000).toFixed(1)}ms (life {(pb.frame_period_us.lifetime_max_us / 1000).toFixed(1)}ms)
                    </span>
                    <span>
                      Capture Wait P99/MAX {(pb.capture_wait_us.p99_us / 1000).toFixed(1)}/{(pb.capture_wait_us.max_us / 1000).toFixed(1)}ms
                    </span>
                    <span>
                      Display VSYNC P99/MAX {(pb.display_vsync_us.p99_us / 1000).toFixed(1)}/{(pb.display_vsync_us.max_us / 1000).toFixed(1)}ms
                    </span>
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiStageProfilerOpen && uiStageProfilerResult}
            {@const spRep = uiStageProfilerResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-stage-profiler-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Stage Attribution ({spRep.verdict} · {spRep.passed_boards}/{spRep.total_boards} PASS · {spRep.measured_boards} measured / {spRep.spike_log_boards} spike logs / {spRep.synthesized_boards} synthesized)
                </span>
                <span class="chip {spRep.total_spike_count > 0 ? 'err' : 'ok'} mono" data-esp-ui-stage-spikes-pill>
                  Spikes {spRep.total_spike_count}
                </span>
                <span class="chip {spRep.total_spike_count > 0 ? 'warn' : 'info'} mono" data-esp-ui-stage-dominant-pill>
                  Dominant {spRep.worst_dominant_stage || "none"} {(spRep.worst_dominant_share_permille / 10).toFixed(1)}%
                </span>
                <span class="mono">
                  Worst P99 {(spRep.worst_total_p99_us / 1000).toFixed(1)}ms · MAX {(spRep.worst_total_max_us / 1000).toFixed(1)}ms
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiStageProfiler}
                  data-esp-ui-stage-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiStageProfilerOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each spRep.boards as sb (sb.board)}
                {@const sbLabel = unifiedUiTabs.find((t) => t.key === sb.board)?.label ?? sb.board}
                {@const wf = sb.worst_frame}
                {@const barDenom = Math.max(1, wf.total_us)}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-stage-board={sb.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{sbLabel}</span>
                    <span class="chip {stageSourceChip(sb.source)} mono" title={`Provenance: ${sb.source}`}>
                      {sb.source}
                    </span>
                    <span class="chip {sb.passed ? 'ok' : 'err'} mono">
                      {sb.verdict}
                    </span>
                    <span class="mono">
                      Total P50/P99/MAX {(sb.total.p50_us / 1000).toFixed(1)}/{(sb.total.p99_us / 1000).toFixed(1)}/{(sb.total.max_us / 1000).toFixed(1)}ms (life {(sb.total.lifetime_max_us / 1000).toFixed(1)}ms)
                    </span>
                    <span class="chip {sb.spike_count > 0 ? 'err' : 'info'} mono" data-esp-ui-stage-board-dominant={sb.board}>
                      Frame #{wf.frame_idx} dominant: {wf.dominant_stage} {(wf.dominant_stage_us / 1000).toFixed(2)}ms ({(wf.dominant_share_permille / 10).toFixed(1)}%)
                    </span>
                    <span class="chip {wf.unaccounted_us > 0 ? 'warn' : 'neu'} mono">
                      Unacc {(wf.unaccounted_us / 1000).toFixed(2)}ms
                    </span>
                  </div>

                  <div
                    style="display:flex;width:100%;height:10px;border-radius:5px;overflow:hidden;background:var(--neutral-bg);border:1px solid var(--glass-border)"
                    title={`Worst frame #${wf.frame_idx} (${(wf.total_us / 1000).toFixed(2)}ms) stage attribution`}
                    data-esp-ui-stage-bar={sb.board}
                  >
                    {#each wf.stage_us as seg, segIdx (seg.tag)}
                      {@const pct = (seg.us / barDenom) * 100}
                      {@const isDom = seg.tag === wf.dominant_stage}
                      {#if seg.us > 0}
                        <div
                          style={`width:${pct.toFixed(2)}%;height:100%;background:${stageSegmentToken(segIdx, isDom, sb.spike_count > 0)}`}
                          title={`${seg.tag}: ${(seg.us / 1000).toFixed(2)}ms (${pct.toFixed(1)}%)${isDom ? " [dominant]" : ""}`}
                        ></div>
                      {/if}
                    {/each}
                    {#if wf.unaccounted_us > 0}
                      {@const unaccPct = (wf.unaccounted_us / barDenom) * 100}
                      <div
                        style={`width:${unaccPct.toFixed(2)}%;height:100%;background:var(--offline)`}
                        title={`unaccounted: ${(wf.unaccounted_us / 1000).toFixed(2)}ms (${unaccPct.toFixed(1)}%)`}
                      ></div>
                    {/if}
                  </div>

                  <div class="tbl" style="font-size:11px" data-esp-ui-stage-table={sb.board}>
                    <div
                      class="tr"
                      style="grid-template-columns:minmax(0,1fr) auto auto auto auto;min-height:22px;align-items:center;font-weight:600"
                    >
                      <span>Stage</span>
                      <span class="mono">Worst Frame</span>
                      <span class="mono">Share</span>
                      <span class="mono">P50 / P90 / P99 / MAX</span>
                      <span class="mono">Lifetime MAX</span>
                    </div>
                    {#each sb.stages as st, stIdx (st.tag)}
                      {@const wfSample = wf.stage_us.find((x) => x.tag === st.tag)}
                      {@const wfUs = wfSample?.us ?? 0}
                      {@const wfPct = (wfUs / barDenom) * 100}
                      {@const isDom = st.tag === wf.dominant_stage}
                      <div
                        class="tr"
                        style="grid-template-columns:minmax(0,1fr) auto auto auto auto;min-height:22px;align-items:center"
                      >
                        <span style="display:flex;align-items:center;gap:6px">
                          <span
                            style={`display:inline-block;width:8px;height:8px;border-radius:2px;background:${stageSegmentToken(stIdx, isDom, sb.spike_count > 0)}`}
                          ></span>
                          <span class="mono" style={isDom ? "font-weight:600" : ""}>{st.tag}</span>
                          {#if isDom}
                            <span class="chip {sb.spike_count > 0 ? 'err' : 'warn'} mono">dominant</span>
                          {/if}
                        </span>
                        <span class="mono">{(wfUs / 1000).toFixed(2)}ms</span>
                        <span class="mono">{wfPct.toFixed(1)}%</span>
                        <span class="mono">
                          {(st.p50_us / 1000).toFixed(1)}/{(st.p90_us / 1000).toFixed(1)}/{(st.p99_us / 1000).toFixed(1)}/{(st.max_us / 1000).toFixed(1)}ms
                        </span>
                        <span class="mono">{(st.lifetime_max_us / 1000).toFixed(1)}ms</span>
                      </div>
                    {/each}
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiPowerRailsOpen && uiPowerRailsResult}
            {@const prRep = uiPowerRailsResult.report}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-power-rails-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Power Rails & PoE Budget ({prRep.verdict} · {prRep.passed_boards}/{prRep.total_boards} PASS · {prRep.measured_boards} measured / {prRep.synthesized_boards} synthesized)
                </span>
                <span class="chip {powerHealthChip(prRep.worst_health)} mono" data-esp-ui-power-health-pill>
                  Health {prRep.worst_health}
                </span>
                <span class="chip {prRep.total_faulted_rails > 0 ? 'err' : 'ok'} mono" data-esp-ui-power-faults-pill>
                  Faulted {prRep.total_faulted_rails}
                </span>
                <span class="chip {prRep.total_brownout_events > 0 ? 'err' : 'ok'} mono" data-esp-ui-power-brownouts-pill>
                  Brownouts {prRep.total_brownout_events}
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={runUiPowerRails}
                  data-esp-ui-power-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiPowerRailsOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              {#each prRep.boards as b (b.board)}
                {@const bLabel = unifiedUiTabs.find((t) => t.key === b.board)?.label ?? b.board}
                {@const utilWidth = Math.min(100, Math.max(0, b.poe_utilization_pct))}
                <div
                  style="display:flex;flex-direction:column;gap:6px;padding:8px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                  data-esp-ui-power-board={b.board}
                >
                  <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                    <span class="mono" style="font-weight:600">{bLabel}</span>
                    <span class="chip {b.measured ? 'info' : 'neu'} mono" title={b.measured ? "Measured directly from board power rails" : "Synthesized from board telemetry"}>
                      {b.source}
                    </span>
                    <span class="chip {powerHealthChip(b.worst_health)} mono">
                      {b.worst_health}
                    </span>
                    <span class="mono" data-esp-ui-power-poe-text>
                      {b.total_power_mw} / {b.poe_class_budget_mw} mW ({b.poe_utilization_pct.toFixed(1)}% PoE)
                    </span>
                    <div
                      style="width:88px;height:6px;border-radius:3px;background:var(--neutral-bg);overflow:hidden;border:1px solid var(--glass-border)"
                      title={`PoE utilization ${b.poe_utilization_pct.toFixed(1)}%`}
                    >
                      <div style={`width:${utilWidth}%;height:100%;background:${poeMeterToken(b.poe_utilization_pct)}`}></div>
                    </div>
                    <span class="chip {b.faulted_rail_mask > 0 ? 'err' : 'neu'} mono">
                      Mask 0x{b.faulted_rail_mask.toString(16).padStart(2, "0")}
                    </span>
                    <span class="chip {b.brownout_events > 0 || b.brownout_imminent ? 'err' : 'neu'} mono">
                      BO {b.brownout_events}{b.brownout_imminent ? "!" : ""}
                    </span>
                  </div>

                  <div class="tbl" style="font-size:11px" data-esp-ui-power-rails-table={b.board}>
                    <div
                      class="tr"
                      style="grid-template-columns:minmax(0,1fr) auto auto auto auto;min-height:22px;align-items:center;font-weight:600"
                    >
                      <span>Rail</span>
                      <span>Health</span>
                      <span class="mono">Nominal</span>
                      <span class="mono">Lowest..Peak</span>
                      <span class="mono">Power AVG/P50/P99/MAX</span>
                    </div>
                    {#each b.rails as rail (rail.name)}
                      <div
                        class="tr"
                        style="grid-template-columns:minmax(0,1fr) auto auto auto auto;min-height:24px;align-items:center"
                        data-esp-ui-power-rail={`${b.board}:${rail.name}`}
                      >
                        <span class="mono">{rail.name}{rail.critical ? " *" : ""}</span>
                        <span class="chip {powerHealthChip(rail.health)} mono">{rail.health}</span>
                        <span class="mono">{rail.nominal_mv} mV</span>
                        <span class="mono">{rail.lowest_mv}..{rail.peak_mv} mV</span>
                        <span class="mono">
                          {rail.power_mw.avg}/{rail.power_mw.p50}/{rail.power_mw.p99}/{rail.power_mw.max} mW
                        </span>
                      </div>
                    {/each}
                  </div>
                </div>
              {/each}
            </div>
          {/if}

          {#if uiCalibSessionOpen && uiCalibSessionResult}
            {@const csRep = uiCalibSessionResult.report}
            {@const csSolved = csRep.solved}
            <div style="display:flex;flex-direction:column;gap:8px" data-esp-ui-calib-session-panel>
              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Guided Calibration ({csRep.camera_id} · {csRep.state})
                </span>
                <input
                  class="inp mono"
                  style="width:76px;height:20px;font-size:11px"
                  bind:value={uiCalibSessionCameraId}
                  placeholder={csRep.camera_id}
                  aria-label="Calibration camera id"
                  data-esp-ui-calib-camera-input
                />
                <button
                  class="btn sm pri"
                  disabled={busy}
                  onclick={() => runUiCalibSession("start")}
                  data-esp-ui-calib-start-btn
                >
                  Start
                </button>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={() => runUiCalibSession("status")}
                  data-esp-ui-calib-refresh-btn
                >
                  Refresh
                </button>
                <button
                  class="btn sm"
                  disabled={busy}
                  onclick={() => runUiCalibSession("reset")}
                  data-esp-ui-calib-reset-btn
                >
                  Reset
                </button>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiCalibSessionOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>

              <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px">
                <span class="chip {csRep.session_supported ? 'info' : 'warn'} mono">
                  {csRep.session_supported ? csRep.state.toUpperCase() : "FALLBACK"}
                </span>
                <span class="chip neu mono" data-esp-ui-calib-progress>
                  Progress {csRep.progress_pct.toFixed(1)}%
                </span>
                <span class="chip neu mono" data-esp-ui-calib-shots>
                  Shots {csRep.accepted_shots}{csRep.target_shots > 0 ? `/${csRep.target_shots}` : ""} ({csRep.rejected_shots} rej)
                </span>
                <span class="chip {csRep.cells_covered > 0 ? 'ok' : 'neu'} mono" data-esp-ui-calib-cells>
                  Grid {csRep.cells_covered}/{csRep.cells_total}
                </span>
                <span
                  class="chip {csRep.scale_diversity_ok ? 'ok' : 'warn'} mono"
                  title={`scale_mask=0x${csRep.scale_mask.toString(16)} (far|mid|near)`}
                  data-esp-ui-calib-scale-badge
                >
                  Scale {csRep.scale_diversity_ok ? "OK" : "NEED"} (0x{csRep.scale_mask.toString(16)})
                </span>
                <span
                  class="chip {csRep.tilt_diversity_ok ? 'ok' : 'warn'} mono"
                  title={`tilt_mask=0x${csRep.tilt_mask.toString(16)} (pitch±|yaw±)`}
                  data-esp-ui-calib-tilt-badge
                >
                  Tilt {csRep.tilt_diversity_ok ? "OK" : "NEED"} (0x{csRep.tilt_mask.toString(16)})
                </span>
                <span
                  class="chip {csRep.converged || csRep.ready_to_solve ? 'ok' : 'neu'} mono"
                  data-esp-ui-calib-ready-badge
                >
                  {csRep.converged ? "CONVERGED" : csRep.ready_to_solve ? "READY" : "COLLECTING"}
                </span>
              </div>

              <div style="display:flex;flex-wrap:wrap;gap:12px;align-items:flex-start">
                <div style="display:flex;flex-direction:column;gap:4px">
                  <span class="kicker" style="font-size:10px">8×6 Spatial Coverage</span>
                  <div
                    style="display:grid;grid-template-columns:repeat(8,18px);gap:3px;padding:6px;border-radius:6px;background:var(--glass-strong);border:1px solid var(--glass-border)"
                    role="grid"
                    aria-label="8 by 6 spatial coverage matrix"
                    data-esp-ui-calib-grid
                  >
                    {#each [0, 1, 2, 3, 4, 5] as row (row)}
                      {#each [0, 1, 2, 3, 4, 5, 6, 7] as col (`${row}-${col}`)}
                        {@const covered = calibCellCovered(csRep.grid_mask, row, col)}
                        <div
                          title={`Cell r${row}c${col}: ${covered ? "covered" : "uncovered"}`}
                          data-esp-ui-calib-cell={`${row}-${col}`}
                          data-covered={covered ? "true" : "false"}
                          style={`width:18px;height:14px;border-radius:3px;border:1px solid ${covered ? "var(--ok)" : "var(--glass-border)"};background:${covered ? "var(--ok-bg)" : "var(--neutral-bg)"}`}
                        ></div>
                      {/each}
                    {/each}
                  </div>
                </div>

                <div style="display:flex;flex-direction:column;gap:4px;min-width:260px;flex:1">
                  <span class="kicker" style="font-size:10px">Active Solved Intrinsics</span>
                  {#if csSolved}
                    <div class="tbl" style="font-size:11px" data-esp-ui-calib-solved>
                      <div
                        class="tr"
                        style="grid-template-columns:repeat(4,minmax(0,1fr));min-height:24px;align-items:center;font-weight:600"
                      >
                        <span class="mono">fx / fy</span>
                        <span class="mono">cx / cy</span>
                        <span class="mono">k1 / k2</span>
                        <span class="mono">Reproj RMS / MAX</span>
                      </div>
                      <div
                        class="tr"
                        style="grid-template-columns:repeat(4,minmax(0,1fr));min-height:26px;align-items:center"
                      >
                        <span class="mono">{csSolved.fx.toFixed(2)} / {csSolved.fy.toFixed(2)}</span>
                        <span class="mono">{csSolved.cx.toFixed(2)} / {csSolved.cy.toFixed(2)}</span>
                        <span class="mono">{csSolved.k1.toFixed(5)} / {csSolved.k2.toFixed(5)}</span>
                        <span class="mono">
                          {csSolved.reprojection_rms_px !== undefined ? `${csSolved.reprojection_rms_px.toFixed(3)}px` : "·"}
                          {#if csSolved.reprojection_max_px !== undefined}
                            / {csSolved.reprojection_max_px.toFixed(3)}px
                          {/if}
                        </span>
                      </div>
                    </div>
                  {:else}
                    <div class="note" data-esp-ui-calib-solved-empty>
                      No active solved calibration reported by board yet.
                    </div>
                  {/if}
                </div>
              </div>
            </div>
          {/if}

          {#if uiAlertsOpen && uiAlertsResult}
            {@const alertsRep = uiAlertsResult.report}
            <div style="display:flex;flex-direction:column;gap:6px" data-esp-ui-alerts-panel>
              <div style="display:flex;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Active Alerts ({alertsRep.verdict} · {alertsRep.fatal_count} fatal · {alertsRep.critical_count} critical · {alertsRep.warning_count} warn · {alertsRep.info_count} info)
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiAlertsOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>
              {#if alertsRep.alerts.length === 0}
                <div class="note" data-esp-ui-alerts-empty>
                  No active diagnostic alerts across {count(alertsRep.total_boards, "board")}.
                </div>
              {:else}
                <div class="tbl" style="font-size:11px" data-esp-ui-alerts-table>
                  <div
                    class="tr"
                    style="grid-template-columns:auto minmax(0,0.8fr) auto auto minmax(0,2fr);min-height:24px;align-items:center;font-weight:600"
                  >
                    <span>Severity</span>
                    <span>Board</span>
                    <span>Subsystem</span>
                    <span>Code</span>
                    <span>Message</span>
                  </div>
                  {#each alertsRep.alerts as item (`${item.board}:${item.code}`)}
                    {@const aLabel = unifiedUiTabs.find((t) => t.key === item.board)?.label ?? item.board}
                    <div
                      class="tr"
                      style="grid-template-columns:auto minmax(0,0.8fr) auto auto minmax(0,2fr);min-height:26px;align-items:center"
                      data-esp-ui-alert-row={`${item.severity}:${item.code}`}
                    >
                      <span class="chip {alertSeverityChip(item.severity)} mono">
                        {item.severity.toUpperCase()}
                      </span>
                      <span class="mono" style="overflow:hidden;text-overflow:ellipsis">{aLabel}</span>
                      <span class="chip neu mono">{item.subsystem}</span>
                      <span class="mono">{item.code}</span>
                      <span style="white-space:normal;overflow-wrap:anywhere">{item.message}</span>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
          {/if}

          {#if uiSoakOpen && uiSoakResult}
            {@const soakRep = uiSoakResult.report}
            <div style="display:flex;flex-direction:column;gap:6px" data-esp-ui-soak-panel>
              <div style="display:flex;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Live 10s Telemetry Soak ({soakRep.passed_boards}/{soakRep.total} {soakRep.verdict})
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiSoakOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>
              <div class="tbl" style="font-size:11px" data-esp-ui-soak-table>
                <div
                  class="tr"
                  style="grid-template-columns:minmax(0,1fr) auto auto auto auto auto auto auto auto;min-height:24px;align-items:center;font-weight:600"
                >
                  <span>Board</span>
                  <span>Verdict</span>
                  <span class="mono">Samples</span>
                  <span class="mono">FPS</span>
                  <span class="mono">det P50/P99/MAX</span>
                  <span class="mono">loop P50/P99/MAX</span>
                  <span class="mono">Temp MAX</span>
                  <span class="mono">Mem Drop KB</span>
                  <span class="mono">Faults</span>
                </div>
                {#each soakRep.boards as sRow (sRow.label)}
                  {@const sLabel = unifiedUiTabs.find((t) => t.key === sRow.label)?.label ?? sRow.label}
                  <div
                    class="tr"
                    style="grid-template-columns:minmax(0,1fr) auto auto auto auto auto auto auto auto;min-height:26px;align-items:center"
                    data-esp-ui-soak-row={sRow.label}
                  >
                    <span class="mono" style="overflow:hidden;text-overflow:ellipsis">{sLabel}</span>
                    <span class="chip {sRow.passed ? 'ok' : 'err'} mono">{sRow.verdict}</span>
                    <span class="mono">{sRow.samples_ok}/{sRow.samples_total}</span>
                    <span class="mono">{sRow.fps ? sRow.fps.avg.toFixed(1) : "·"}</span>
                    <span class="mono">
                      {#if sRow.det_ms}
                        {sRow.det_ms.p50.toFixed(1)}/{sRow.det_ms.p99.toFixed(1)}/{sRow.det_ms.max.toFixed(1)}ms
                      {:else}
                        ·
                      {/if}
                    </span>
                    <span class="mono" data-esp-ui-soak-loop={sRow.label}>
                      {#if sRow.loop_ms}
                        {sRow.loop_ms.p50.toFixed(1)}/{sRow.loop_ms.p99.toFixed(1)}/{sRow.loop_ms.max.toFixed(1)}ms
                      {:else}
                        ·
                      {/if}
                    </span>
                    <span class="mono">{sRow.temp_c ? `${sRow.temp_c.max.toFixed(1)}°C` : "·"}</span>
                    <span class="chip {sRow.mem_drop_kb && sRow.mem_drop_kb > 0 ? 'warn' : 'neu'} mono">
                      {sRow.mem_drop_kb !== undefined ? `${sRow.mem_drop_kb} KB` : "·"}
                    </span>
                    <span class="chip {sRow.fault_ticks > 0 ? 'err' : 'ok'} mono">
                      {sRow.fault_ticks}
                    </span>
                  </div>
                  {#if sRow.failures && sRow.failures.length > 0}
                    <div class="note err" style="margin:2px 0 4px" data-esp-ui-soak-fail={sRow.label}>
                      <b>{sLabel}:</b> {sRow.failures.join(" · ")}
                    </div>
                  {/if}
                {/each}
              </div>
            </div>
          {/if}

          {#if uiBenchDiffOpen && uiBenchDiffResult}
            {@const diffRep = uiBenchDiffResult.report}
            <div style="display:flex;flex-direction:column;gap:6px" data-esp-ui-bench-diff-panel>
              <div style="display:flex;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Before vs After Firmware Delta ({diffRep.passed_boards}/{diffRep.total_boards} {diffRep.verdict})
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiBenchDiffOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>
              <div class="tbl" style="font-size:11px" data-esp-ui-bench-diff-table>
                <div
                  class="tr"
                  style="grid-template-columns:minmax(0,1fr) auto auto auto auto auto auto auto auto auto auto auto;min-height:24px;align-items:center;font-weight:600"
                >
                  <span>Board</span>
                  <span>Verdict</span>
                  <span class="mono">FPS</span>
                  <span class="mono">det AVG</span>
                  <span class="mono">det P50</span>
                  <span class="mono">det P99</span>
                  <span class="mono">det MAX</span>
                  <span class="mono">loop P99</span>
                  <span class="mono">loop MAX</span>
                  <span class="mono">Jitter MAX</span>
                  <span class="mono">Skew MAX%</span>
                  <span class="mono">Pose Flips</span>
                </div>
                {#each diffRep.rows as row (row.board)}
                  {@const rowLabel = unifiedUiTabs.find((t) => t.key === row.board)?.label ?? row.board}
                  <div
                    class="tr"
                    style="grid-template-columns:minmax(0,1fr) auto auto auto auto auto auto auto auto auto auto auto;min-height:26px;align-items:center"
                    data-esp-ui-bench-diff-row={row.board}
                  >
                    <span class="mono" style="overflow:hidden;text-overflow:ellipsis">{rowLabel}</span>
                    <span class="chip {row.passed ? 'ok' : 'err'} mono">{row.verdict}</span>
                    <span class="chip {benchDeltaTone(row.fps, true)} mono">{fmtBenchDelta(row.fps)}</span>
                    <span class="chip {benchDeltaTone(row.det_avg_ms, false)} mono">{fmtBenchDelta(row.det_avg_ms, "ms")}</span>
                    <span class="chip {benchDeltaTone(row.det_p50_ms, false)} mono">{fmtBenchDelta(row.det_p50_ms, "ms")}</span>
                    <span class="chip {benchDeltaTone(row.det_p99_ms, false)} mono">{fmtBenchDelta(row.det_p99_ms, "ms")}</span>
                    <span class="chip {benchDeltaTone(row.det_max_ms, false)} mono">{fmtBenchDelta(row.det_max_ms, "ms")}</span>
                    <span class="chip {benchDeltaTone(row.loop_p99_ms, false)} mono">{fmtBenchDelta(row.loop_p99_ms, "ms")}</span>
                    <span class="chip {benchDeltaTone(row.loop_max_ms, false)} mono">{fmtBenchDelta(row.loop_max_ms, "ms")}</span>
                    <span class="chip {benchDeltaTone(row.jitter_max_px, false)} mono">{fmtBenchDelta(row.jitter_max_px, "px", 2)}</span>
                    <span class="chip {benchDeltaTone(row.skew_max_pct, false)} mono">{fmtBenchDelta(row.skew_max_pct, "%")}</span>
                    <span
                      class="chip {row.pose_flips ? (row.pose_flips.delta > 0 || row.pose_flips.after > 0 ? 'err' : row.pose_flips.delta < 0 ? 'ok' : 'neu') : 'neu'} mono"
                    >
                      {#if row.pose_flips}
                        {row.pose_flips.before}→{row.pose_flips.after}{row.pose_flips.delta !== 0 ? ` (${row.pose_flips.delta > 0 ? "+" : ""}${row.pose_flips.delta})` : ""}
                      {:else}
                        ·
                      {/if}
                    </span>
                  </div>
                  {#if row.regressions && row.regressions.length > 0}
                    <div class="note err" style="margin:2px 0 4px" data-esp-ui-bench-diff-fail={row.board}>
                      <b>{rowLabel}:</b> {row.regressions.join(" · ")}
                    </div>
                  {/if}
                {/each}
              </div>
            </div>
          {/if}

          {#if uiDoctorOpen && uiDoctorResult}
            <div style="display:flex;flex-direction:column;gap:6px" data-esp-ui-doctor-panel>
              <div style="display:flex;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  MCU Fleet Readiness Doctor ({uiDoctorResult.passed}/{uiDoctorResult.total})
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiDoctorOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>
              <div class="tbl" style="font-size:11px" data-esp-ui-doctor-table>
                <div
                  class="tr"
                  style="grid-template-columns:minmax(0,1fr) auto auto auto auto auto auto auto auto auto;min-height:24px;align-items:center;font-weight:600"
                >
                  <span>Board</span>
                  <span>Verdict</span>
                  <span>Smoke</span>
                  <span>Calib</span>
                  <span>Record</span>
                  <span class="mono">FPS</span>
                  <span class="mono">det P50/P99/MAX</span>
                  <span class="mono">loop P50/P99/MAX</span>
                  <span class="mono">Jitter MAX</span>
                  <span class="mono">Flips</span>
                </div>
                {#each Object.entries(uiDoctorResult.results) as [dKey, dRep] (dKey)}
                  {@const tabLabel = unifiedUiTabs.find((t) => t.key === dKey)?.label ?? dKey}
                  {@const cSmoke = dRep.checks.find((c) => c.name === "ui-smoke")}
                  {@const cCalib = dRep.checks.find((c) => c.name === "ui-calib")}
                  {@const cRecord = dRep.checks.find((c) => c.name === "ui-record")}
                  <div
                    class="tr"
                    style="grid-template-columns:minmax(0,1fr) auto auto auto auto auto auto auto auto auto;min-height:26px;align-items:center"
                    data-esp-ui-doctor-row={dKey}
                  >
                    <span class="mono" style="overflow:hidden;text-overflow:ellipsis">{tabLabel}</span>
                    <span class="chip {dRep.passed ? 'ok' : 'err'} mono">
                      {dRep.passed ? "PASS" : "FAIL"}
                    </span>
                    <span class="chip {cSmoke?.passed ? 'ok' : 'err'} mono" title={cSmoke?.summary ?? ""}>
                      {cSmoke?.passed ? "PASS" : "FAIL"}
                    </span>
                    <span class="chip {cCalib?.passed ? 'ok' : 'err'} mono" title={cCalib?.summary ?? ""}>
                      {cCalib?.passed ? "PASS" : "FAIL"}
                    </span>
                    <span class="chip {cRecord?.passed ? 'ok' : 'err'} mono" title={cRecord?.summary ?? ""}>
                      {cRecord?.passed ? "PASS" : "FAIL"}
                    </span>
                    <span class="mono">
                      {dRep.telemetry?.fps !== undefined ? dRep.telemetry.fps.toFixed(1) : "·"}
                    </span>
                    <span class="mono">
                      {#if dRep.telemetry?.det_p50_ms !== undefined || dRep.telemetry?.det_p99_ms !== undefined || dRep.telemetry?.det_max_ms !== undefined}
                        {dRep.telemetry?.det_p50_ms !== undefined ? dRep.telemetry.det_p50_ms.toFixed(1) : "·"}/{dRep.telemetry?.det_p99_ms !== undefined ? dRep.telemetry.det_p99_ms.toFixed(1) : "·"}/{dRep.telemetry?.det_max_ms !== undefined ? dRep.telemetry.det_max_ms.toFixed(1) : "·"}ms
                      {:else}
                        ·
                      {/if}
                    </span>
                    <span class="mono" data-esp-ui-doctor-loop={dKey}>
                      {#if dRep.telemetry?.loop_p50_ms !== undefined || dRep.telemetry?.loop_p99_ms !== undefined || dRep.telemetry?.loop_max_ms !== undefined}
                        {dRep.telemetry?.loop_p50_ms !== undefined ? dRep.telemetry.loop_p50_ms.toFixed(1) : "·"}/{dRep.telemetry?.loop_p99_ms !== undefined ? dRep.telemetry.loop_p99_ms.toFixed(1) : "·"}/{dRep.telemetry?.loop_max_ms !== undefined ? dRep.telemetry.loop_max_ms.toFixed(1) : "·"}ms
                      {:else}
                        ·
                      {/if}
                    </span>
                    <span class="mono">
                      {dRep.record.corner_jitter_px ? `${dRep.record.corner_jitter_px.max_px.toFixed(1)}px` : "·"}
                    </span>
                    <span class="chip {dRep.record.pose_flip_count > 0 ? 'err' : 'neu'} mono">
                      {dRep.record.pose_flip_count}
                    </span>
                  </div>
                  {#if dRep.failures && dRep.failures.length > 0}
                    <div class="note err" style="margin:2px 0 4px" data-esp-ui-doctor-fail={dKey}>
                      <b>{tabLabel}:</b> {dRep.failures.join(" · ")}
                    </div>
                  {/if}
                {/each}
              </div>
            </div>
          {/if}

          {#if uiRecordOpen && uiRecordResult}
            <div style="display:flex;flex-direction:column;gap:6px" data-esp-ui-record-panel>
              <div style="display:flex;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Quad &amp; Pose Stability Audit ({uiRecordResult.passed}/{uiRecordResult.total})
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiRecordOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>
              <div class="tbl" style="font-size:11px" data-esp-ui-record-table>
                <div
                  class="tr"
                  style="grid-template-columns:minmax(0,1fr) auto auto auto auto auto auto auto;min-height:24px;align-items:center;font-weight:600"
                >
                  <span>Board</span>
                  <span>Status</span>
                  <span class="mono">Frames</span>
                  <span class="mono">Tags</span>
                  <span class="mono">Jitter P50</span>
                  <span class="mono">Jitter MAX</span>
                  <span class="mono">Skew MAX%</span>
                  <span class="mono">Flips</span>
                </div>
                {#each Object.entries(uiRecordResult.results) as [rKey, rSum] (rKey)}
                  {@const tabLabel = unifiedUiTabs.find((t) => t.key === rKey)?.label ?? rKey}
                  <div
                    class="tr"
                    style="grid-template-columns:minmax(0,1fr) auto auto auto auto auto auto auto;min-height:26px;align-items:center"
                    data-esp-ui-record-row={rKey}
                  >
                    <span class="mono" style="overflow:hidden;text-overflow:ellipsis">{tabLabel}</span>
                    <span class="chip {rSum.passed ? 'ok' : 'err'} mono">
                      {rSum.passed ? "PASS" : "FAIL"}
                    </span>
                    <span class="mono">{rSum.frames_ok}/{rSum.frames_requested}</span>
                    <span class="mono">{rSum.unique_tag_ids.length}</span>
                    <span class="mono">
                      {rSum.corner_jitter_px ? `${rSum.corner_jitter_px.p50_px.toFixed(1)}px` : "·"}
                    </span>
                    <span class="mono">
                      {rSum.corner_jitter_px ? `${rSum.corner_jitter_px.max_px.toFixed(1)}px` : "·"}
                    </span>
                    <span class="mono">
                      {rSum.opp_side_skew_pct ? `${rSum.opp_side_skew_pct.max_pct.toFixed(1)}%` : "·"}
                    </span>
                    <span class="chip {rSum.pose_flip_count > 0 ? 'err' : 'neu'} mono">
                      {rSum.pose_flip_count}
                    </span>
                  </div>
                {/each}
              </div>
            </div>
          {/if}

          {#if uiSmokeOpen && uiSmokeResult}
            <div style="display:flex;flex-direction:column;gap:6px" data-esp-ui-smoke-panel>
              <div style="display:flex;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Browser-Header UI Smoke ({uiSmokeResult.passed}/{uiSmokeResult.total})
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiSmokeOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>
              <div class="tbl" style="font-size:11px" data-esp-ui-smoke-table>
                <div
                  class="tr"
                  style="grid-template-columns:minmax(0,1fr) auto auto auto auto auto auto auto;min-height:24px;align-items:center;font-weight:600"
                >
                  <span>Board</span>
                  <span>Status</span>
                  <span class="mono">Index</span>
                  <span class="mono">Hdr RTT</span>
                  <span class="mono">API</span>
                  <span class="mono">Preview</span>
                  <span class="mono">4x Burst</span>
                  <span class="mono">Fault</span>
                </div>
                {#each Object.entries(uiSmokeResult.results) as [mKey, mRes] (mKey)}
                  {@const tabLabel = unifiedUiTabs.find((t) => t.key === mKey)?.label ?? mKey}
                  <div
                    class="tr"
                    style="grid-template-columns:minmax(0,1fr) auto auto auto auto auto auto auto;min-height:26px;align-items:center"
                    data-esp-ui-smoke-row={mKey}
                  >
                    <span class="mono" style="overflow:hidden;text-overflow:ellipsis">{tabLabel}</span>
                    <span class="chip {mRes.passed ? 'ok' : 'err'} mono">
                      {mRes.passed ? "PASS" : "FAIL"}
                    </span>
                    <span class="mono">
                      {mRes.index_ok ? `${fmtHeap(mRes.index_bytes)}${mRes.index_gzip ? " gz" : ""}` : "FAIL"}
                    </span>
                    <span class="mono">{mRes.browser_hdr_rtt_ms.toFixed(1)}ms</span>
                    <span class="mono">{mRes.api_ok_count}/{mRes.api_total}</span>
                    <span class="mono">
                      {mRes.preview_ok && mRes.preview_jpeg_bytes !== undefined ? fmtHeap(mRes.preview_jpeg_bytes) : "FAIL"}
                    </span>
                    <span class="mono">{mRes.concurrent_4_ok ? "4/4" : "FAIL"}</span>
                    <span class="mono">{mRes.fault ?? "ok"}</span>
                  </div>
                {/each}
              </div>
            </div>
          {/if}

          {#if uiSnapOpen && uiSnapResult}
            <div style="display:flex;flex-direction:column;gap:6px" data-esp-ui-snapshot-strip>
              <div style="display:flex;gap:6px;align-items:center;font-size:11px">
                <span class="kicker">
                  Live Snapshots ({uiSnapResult.succeeded}/{uiSnapResult.total})
                </span>
                <span class="grow"></span>
                <button
                  class="btn sm"
                  onclick={() => {
                    uiSnapOpen = false;
                  }}
                >
                  Collapse
                </button>
              </div>
              <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:stretch">
                {#each Object.entries(uiSnapResult.results) as [sKey, sEntry] (sKey)}
                  {@const tabLabel = unifiedUiTabs.find((t) => t.key === sKey)?.label ?? sKey}
                  <div
                    style="display:flex;flex-direction:column;gap:4px;width:196px;padding:6px;border:1px solid var(--glass-border);border-radius:6px;background:var(--bg);font-size:11px"
                    data-esp-ui-snapshot-card={sKey}
                  >
                    <div style="display:flex;gap:4px;align-items:center;justify-content:space-between">
                      <span class="mono" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">
                        {tabLabel}
                      </span>
                      {#if sEntry.fault}
                        <span class="chip err mono">FAULT: {sEntry.fault}</span>
                      {:else if sEntry.ok}
                        <span class="chip ok mono">OK</span>
                      {:else}
                        <span class="chip err mono">ERR</span>
                      {/if}
                    </div>
                    {#if sEntry.ok && sEntry.jpeg_data_url}
                      <img
                        src={sEntry.jpeg_data_url}
                        alt={`Live snapshot from ${tabLabel}`}
                        style="width:100%;height:112px;object-fit:contain;border-radius:4px;background:var(--panel)"
                      />
                      <div style="display:flex;gap:4px;flex-wrap:wrap;align-items:center">
                        {#if sEntry.tags_detected !== undefined}
                          <span class="chip neu mono">{count(sEntry.tags_detected, "tag")}</span>
                        {/if}
                        {#if sEntry.det_max_ms !== undefined}
                          <span class="chip neu mono">MAX {sEntry.det_max_ms.toFixed(1)}ms</span>
                        {/if}
                        {#if sEntry.jpeg_bytes !== undefined}
                          <span class="faint mono">{fmtHeap(sEntry.jpeg_bytes)}</span>
                        {/if}
                      </div>
                    {:else}
                      <div class="note err" style="font-size:10px">
                        {sEntry.error ?? "Snapshot capture failed"}
                      </div>
                    {/if}
                  </div>
                {/each}
              </div>
            </div>
          {/if}

          {#if uiBenchOpen}
            <div style="display:flex;flex-direction:column;gap:6px" data-esp-ui-bench-panel>
              <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center">
                <span class="kicker">Live Bench</span>
                <input
                  class="inp"
                  style="width:68px"
                  type="text"
                  bind:value={uiBenchSamples}
                  placeholder="samples"
                  title="Samples per board (1..=500)"
                  data-esp-ui-bench-samples
                />
                <input
                  class="inp"
                  style="width:76px"
                  type="text"
                  bind:value={uiBenchIntervalMs}
                  placeholder="int ms"
                  title="Interval between polls in milliseconds (0..=5000)"
                  data-esp-ui-bench-interval
                />
                <input
                  class="inp"
                  style="width:86px"
                  type="text"
                  bind:value={uiBenchMaxMs}
                  placeholder="MAX ms"
                  title="Worst-case MAX latency ceiling in ms (blank = no ceiling)"
                  data-esp-ui-bench-max-ms
                />
                <button
                  class="btn sm pri"
                  disabled={busy || !parsedUiBench}
                  onclick={runUiFleetBench}
                  data-esp-ui-bench-run
                >
                  Run Bench
                </button>
              </div>
              {#if uiBenchResult}
                <div class="tbl" style="font-size:11px" data-esp-ui-bench-table>
                  <div
                    class="tr"
                    style="grid-template-columns:minmax(0,1fr) auto auto auto auto auto auto auto auto auto;min-height:24px;align-items:center;font-weight:600"
                  >
                    <span>Board</span>
                    <span>Status</span>
                    <span class="mono">AVG</span>
                    <span class="mono">P50</span>
                    <span class="mono">P90</span>
                    <span class="mono">P99</span>
                    <span class="mono">MAX</span>
                    <span class="mono">Spike</span>
                    <span class="mono">Floor FPS</span>
                    <span class="mono">Faults</span>
                  </div>
                  {#each Object.entries(uiBenchResult.results) as [bKey, bSum] (bKey)}
                    {@const tabLabel = unifiedUiTabs.find((t) => t.key === bKey)?.label ?? bKey}
                    <div
                      class="tr"
                      style="grid-template-columns:minmax(0,1fr) auto auto auto auto auto auto auto auto auto;min-height:26px;align-items:center"
                      data-esp-ui-bench-row={bKey}
                    >
                      <span class="mono" style="overflow:hidden;text-overflow:ellipsis">{tabLabel}</span>
                      <span class="chip {bSum.passed ? 'ok' : 'err'} mono">
                        {bSum.passed ? "PASS" : "FAIL"}
                      </span>
                      <span class="mono">{bSum.det_avg_ms !== undefined ? `${bSum.det_avg_ms.toFixed(1)}ms` : "·"}</span>
                      <span class="mono">{bSum.det_p50_ms !== undefined ? `${bSum.det_p50_ms.toFixed(1)}ms` : "·"}</span>
                      <span class="mono">{bSum.det_p90_ms !== undefined ? `${bSum.det_p90_ms.toFixed(1)}ms` : "·"}</span>
                      <span class="mono">{bSum.det_p99_ms !== undefined ? `${bSum.det_p99_ms.toFixed(1)}ms` : "·"}</span>
                      <span class="mono">{bSum.det_max_ms !== undefined ? `${bSum.det_max_ms.toFixed(1)}ms` : "·"}</span>
                      <span class="mono">{bSum.spike_ratio !== undefined ? `${bSum.spike_ratio.toFixed(2)}x` : "·"}</span>
                      <span class="mono">{bSum.floor_fps !== undefined ? bSum.floor_fps.toFixed(1) : "·"}</span>
                      <span class="mono">{bSum.faulted_samples}</span>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
          {/if}

          {#if calibOpen}
            <div
              style="display:flex;gap:6px;flex-wrap:wrap;align-items:center"
              data-esp-fleet-calib-bar
            >
              <span class="kicker">Intrinsics</span>
              <input
                class="inp"
                style="width:68px"
                type="text"
                bind:value={calibWidth}
                placeholder="W"
                title="Calibration image width in pixels (16..=16384)"
                data-esp-calib-width
              />
              <input
                class="inp"
                style="width:68px"
                type="text"
                bind:value={calibHeight}
                placeholder="H"
                title="Calibration image height in pixels (16..=16384)"
                data-esp-calib-height
              />
              <input
                class="inp"
                style="width:78px"
                type="text"
                bind:value={calibFx}
                placeholder="fx"
                title="Focal length X in pixels (> 0)"
                data-esp-calib-fx
              />
              <input
                class="inp"
                style="width:78px"
                type="text"
                bind:value={calibFy}
                placeholder="fy"
                title="Focal length Y in pixels (> 0)"
                data-esp-calib-fy
              />
              <input
                class="inp"
                style="width:78px"
                type="text"
                bind:value={calibCx}
                placeholder="cx"
                title="Principal point X in pixels (> 0)"
                data-esp-calib-cx
              />
              <input
                class="inp"
                style="width:78px"
                type="text"
                bind:value={calibCy}
                placeholder="cy"
                title="Principal point Y in pixels (> 0)"
                data-esp-calib-cy
              />
              <button
                class="btn sm"
                disabled={busy || unifiedUiTabs.length === 0}
                onclick={readActiveCalibration}
                title="Read live camera intrinsics & computed H-FoV from the active board"
                data-esp-calib-read
              >
                Read Calib
              </button>
              <button
                class="btn sm pri"
                disabled={busy || !parsedCalibration}
                onclick={pushFleetCalibration}
                data-esp-calib-push
              >
                Push Calibration
              </button>
              {#if calibHfovDeg !== null}
                <span class="chip neu mono" data-esp-calib-hfov>
                  H-FoV {calibHfovDeg.toFixed(1)}°
                </span>
              {/if}
              {#if calibResult}
                <span class="chip {calibResult.ok ? 'ok' : 'warn'} mono" data-esp-calib-status>
                  {calibResult.succeeded}/{calibResult.total} calibrated
                </span>
              {/if}
            </div>
          {/if}
        {/if}

        {#if fleetReportResult}
          <div
            style="display:flex;flex-direction:column;gap:6px"
            data-esp-fleet-report-preview
          >
            <div style="display:flex;gap:6px;align-items:center;font-size:11px">
              <span class="chip {fleetReportResult.report.pass ? 'ok' : 'err'}">
                {fleetReportResult.report.pass ? "REPORT PASS" : `REPORT FAULTED (${fleetReportResult.report.faulted_count})`}
              </span>
              <span class="kicker">
                {count(fleetReportResult.report.board_count, "board")}
                {#if fleetReportResult.out_file}· saved to {fleetReportResult.out_file}{/if}
              </span>
              <span class="grow"></span>
              <button
                class="btn sm"
                onclick={() => {
                  fleetReportResult = null;
                }}
              >
                Dismiss
              </button>
            </div>
            <pre
              class="mono"
              style="margin:0;padding:8px;font-size:11px;max-height:180px;overflow:auto;border:1px solid var(--glass-border);border-radius:6px;background:var(--bg);white-space:pre-wrap"
              data-esp-fleet-report-markdown
            >{fleetReportResult.markdown}</pre>
          </div>
        {/if}

        {#if activeTunnel}
          <div
            style="display:flex;gap:8px;flex-wrap:wrap;align-items:center;font-size:11px"
            data-esp-tunnel-stats
          >
            <span class="mono">{activeTunnel.url}</span>
            <span class="kicker">·</span>
            <span class="mono">{activeTunnel.label}</span>
            <span class="kicker">·</span>
            <span class="mono">frames {activeTunnel.frames_ok}</span>
            <span class="chip {activeTunnel.crc_errors > 0 ? 'warn' : 'neu'} mono">
              crc_err {activeTunnel.crc_errors}
            </span>
            <span class="mono">TX {fmtHeap(activeTunnel.bytes_tx)}</span>
            <span class="mono">RX {fmtHeap(activeTunnel.bytes_rx)}</span>
            <span class="mono">
              streams {activeTunnel.active_streams}/{activeTunnel.total_streams}
            </span>
          </div>
          {#if activeTunnel.last_error}
            <div class="note warn" data-esp-tunnel-error>{activeTunnel.last_error}</div>
          {/if}
          {#if metricsFaultLabel(activeMetrics)}
            <div class="note err" data-esp-ui-fault-banner>
              <b>FAULT: {metricsFaultLabel(activeMetrics)}</b>
              {#if activeMetrics?.fault_detail}
                · <span class="mono">{activeMetrics.fault_detail}</span>
              {/if}
            </div>
          {/if}
          {#if activeTunnel.running}
            {#key `${activeTunnel.id}:${activeTunnel.url}:${tunnelFrameNonce}`}
              <iframe
                src={activeTunnel.url}
                title={`Device Web UI (${activeTunnel.label})`}
                style="width:100%;height:540px;border:1px solid var(--glass-border);border-radius:6px;background:var(--bg)"
                data-esp-tunnel-iframe
              ></iframe>
            {/key}
          {/if}
        {:else if activeDirectTarget}
          <div
            style="display:flex;gap:8px;flex-wrap:wrap;align-items:center;font-size:11px"
            data-esp-direct-stats
          >
            <span class="mono">{activeDirectTarget.url}</span>
            <span class="kicker">·</span>
            <span>{activeDirectTarget.label}</span>
            <span class="kicker">·</span>
            <span class="mono">direct local IP</span>
          </div>
          {#if metricsFaultLabel(activeMetrics)}
            <div class="note err" data-esp-ui-fault-banner>
              <b>FAULT: {metricsFaultLabel(activeMetrics)}</b>
              {#if activeMetrics?.fault_detail}
                · <span class="mono">{activeMetrics.fault_detail}</span>
              {/if}
            </div>
          {/if}
          {#key `${activeDirectTarget.id}:${activeDirectTarget.url}:${tunnelFrameNonce}`}
            <iframe
              src={activeDirectTarget.url}
              title={`Device Web UI (${activeDirectTarget.label})`}
              style="width:100%;height:540px;border:1px solid var(--glass-border);border-radius:6px;background:var(--bg)"
              data-esp-direct-iframe
            ></iframe>
          {/key}
        {:else}
          <div class="faint" style="font-size:11px">
            Probe or start an HMCU v1 USB-UART/Unix tunnel, or attach a direct on-device LAN / USB-NCM IP endpoint (RFC 1918 / link-local) to open multiple boards' own hosted Web UIs in one-click tabs.
          </div>
        {/if}
      </div>
    </section>

    <section class="panel" data-panel="esp-watch-log">
      <div class="ph">
        <h2>Serial log</h2>
        <span class="grow"></span>
        {#if selectedWatch}
          <span class="chip {selectedWatch.status === 'watching' ? 'info' : selectedWatch.status === 'paused' ? 'warn' : 'off'}">
            {selectedWatch.paused_by_claim ? "paused for claim" : selectedWatch.status}
          </span>
          <span class="kicker">{count(selectedWatch.lines.length, "line")} · {count(selectedWatch.reconnects, "reconnect")}</span>
        {:else}
          <span class="kicker">DTR/RTS-safe read-only</span>
        {/if}
      </div>
      <div class="pb lines" data-esp-watch-lines>
        {#if selectedWatch?.latest_fault}
          <div class="note err" style="margin-bottom:6px" data-esp-watch-fault>
            <b>SERIAL FAULT: {selectedWatch.latest_fault.code}</b>
            {#if selectedWatch.latest_fault.detail}
              · <span class="mono">{selectedWatch.latest_fault.detail}</span>
            {/if}
            {#if (selectedWatch.fault_count ?? 0) > 1}
              · <span class="mono">{count(selectedWatch.fault_count ?? 0, "fault")}</span>
            {/if}
          </div>
        {/if}
        {#if watchLines.length === 0}
          <div class="faint" style="font-size:11px">
            {isWatching ? "Waiting for serial output…" : "Press Watch to stream serial logs without resetting the board."}
          </div>
        {:else}
          {#each watchLines as rec (rec.seq)}
            <div class="ln">
              <span class="t">{clock(rec.ts_ms)}</span>
              <span class="faint">#{rec.seq}</span>
              <span>{rec.line}</span>
            </div>
          {/each}
        {/if}
      </div>
    </section>
  </div>
</Page>
