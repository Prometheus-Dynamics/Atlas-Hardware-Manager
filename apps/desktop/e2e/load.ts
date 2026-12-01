// How much slower than an idle computer this run may be: the load per CPU this run may use (its
// affinity, so a gate's taskset counts), at least 1. Every bound of the click tests is multiplied by
// it, so a bound only ends a test that hangs and never one that a neighbour's compile slowed down.
import { availableParallelism, loadavg } from "node:os";

const [one = 0, five = 0] = loadavg();
export const LOAD_FACTOR = Math.max(1, Math.max(one, five) / availableParallelism());
