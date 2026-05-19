const fs = require("node:fs");
const net = require("node:net");
const path = require("node:path");
const { spawn } = require("node:child_process");

function buildBoardCommand({ binaryPath, repoPath, port }) {
  return {
    command: binaryPath,
    args: ["board", "--repo", repoPath, "--port", String(port), "--no-open"]
  };
}

function isGitRepository(repoPath) {
  return fs.existsSync(path.join(repoPath, ".git"));
}

function spawnGit(args, options) {
  return new Promise((resolve) => {
    const child = spawn("git", args, {
      cwd: options.cwd,
      stdio: ["ignore", "ignore", "pipe"]
    });
    let stderr = "";
    child.stderr.on("data", (chunk) => {
      stderr += chunk.toString();
    });
    child.once("error", (error) => {
      resolve({ ok: false, code: null, stderr: error.message });
    });
    child.once("exit", (code) => {
      resolve({ ok: code === 0, code, stderr });
    });
  });
}

async function initializeGitRepository(repoPath, options = {}) {
  const runGit = options.spawnGit ?? spawnGit;
  return runGit(["init"], { cwd: repoPath });
}

function resolveSymposiumBinary({ isPackaged, resourcesPath, appPath }) {
  if (isPackaged) {
    return path.join(resourcesPath, "bin", "symposium");
  }

  return path.resolve(appPath, "..", "target", "debug", "symposium");
}

/** In dev mode (SYMPOSIUM_DEV_URL), skip spawning the binary and use the Vite dev server. Returns null when not in dev mode. */
function getDevServerUrl() {
  return process.env.SYMPOSIUM_DEV_URL || null;
}

/** In dev mode, returns the already-running board server port (SYMPOSIUM_PORT). */
function getDevBoardPort() {
  const port = process.env.SYMPOSIUM_PORT;
  return port ? parseInt(port, 10) : null;
}

function findFreePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      server.close(() => resolve(address.port));
    });
  });
}

module.exports = {
  buildBoardCommand,
  findFreePort,
  getDevBoardPort,
  getDevServerUrl,
  initializeGitRepository,
  isGitRepository,
  resolveSymposiumBinary
};
