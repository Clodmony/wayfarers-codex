// The test drivers' headless browser: a process group of its own, stopped as
// a whole on every way out of the driver, so none outlives a test run.
// A second small process watches the driver for the way out it cannot see
// (SIGKILL). Linux only (reads /proc), like the scripts that use it.
import { spawn } from "node:child_process";
import { readFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";

const SELF = fileURLToPath(import.meta.url);
const sleepSync = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
const signal = (pid, name) => { try { process.kill(pid, name); } catch { /* gone */ } };

// Live processes of the browser: its group, and whatever else carries
// exactly this profile's --user-data-dir (some rewrite their command line
// into one string, so arguments are matched between NULs or spaces).
function running(group, profile) {
  const flag = ` --user-data-dir=${profile} `;
  const found = [];
  for (const name of readdirSync("/proc")) {
    const pid = Number(name);
    if (!pid || pid === process.pid) continue;
    try {
      const stat = readFileSync(`/proc/${pid}/stat`, "utf8");
      const [state, , pgrp] = stat.slice(stat.lastIndexOf(")") + 2).split(" ");
      if (state === "Z" || state === "X") continue;
      if (Number(pgrp) === group || ` ${readFileSync(`/proc/${pid}/cmdline`, "utf8").replaceAll("\0", " ")} `.includes(flag)) found.push(pid);
    } catch { /* ended meanwhile */ }
  }
  return found;
}

// Asks the browser to close (as before, so the profile is written out), then
// kills what is left and waits until it is gone. Synchronous: it also runs
// in the process's "exit" event.
function stop(group, profile) {
  if (running(group, profile).includes(group)) signal(group, "SIGTERM");
  for (let i = 0; i < 100; i++) {
    const left = running(group, profile);
    if (!left.length) return;
    if (i >= 30) {
      signal(-group, "SIGKILL");
      for (const pid of left) signal(pid, "SIGKILL");
    }
    sleepSync(100);
  }
  console.error(`headless-browser: still running: ${running(group, profile).join(" ")}`);
}

// Starts the browser (args must hold --user-data-dir=<profile>). The caller
// reads proc.stderr for the DevTools port and may call kill() when done.
export function launchBrowser(browser, profile, args, env = process.env) {
  const proc = spawn(browser, args, { stdio: ["ignore", "ignore", "pipe"], detached: true, env });
  let stopped = !proc.pid;
  const kill = () => {
    if (stopped) return;
    stopped = true;
    stop(proc.pid, profile);
  };
  process.on("exit", kill);
  // Also unhandled rejections; node then reports the error and exits as usual.
  process.on("uncaughtExceptionMonitor", kill);
  for (const name of ["SIGINT", "SIGTERM", "SIGHUP"]) {
    // Stop the browser, then die of the same signal as without a handler.
    process.once(name, () => { kill(); process.kill(process.pid, name); });
  }
  if (proc.pid) {
    // Its stdin closes when this process ends, however it ends.
    const watch = spawn(process.execPath, [SELF, "--watch", String(proc.pid), profile],
      { stdio: ["pipe", "ignore", "ignore"], detached: true });
    watch.unref();
    watch.stdin.unref();
  }
  return { proc, kill };
}

if (process.argv[1] === SELF && process.argv[2] === "--watch") {
  const [group, profile] = [Number(process.argv[3]), process.argv[4]];
  process.stdin.on("end", () => stop(group, profile)).resume();
}
