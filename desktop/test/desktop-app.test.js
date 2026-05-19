const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const test = require("node:test");

const {
  buildBoardCommand,
  getDevBoardPort,
  getDevServerUrl,
  initializeGitRepository,
  isGitRepository,
  resolveSymposiumBinary
} = require("../src/desktop-app");

test("builds a board server command for the selected repo folder", () => {
  const command = buildBoardCommand({
    binaryPath: "/tmp/Symposium.app/Contents/Resources/bin/symposium",
    repoPath: "/Users/benblum/project",
    port: 7349
  });

  assert.equal(command.command, "/tmp/Symposium.app/Contents/Resources/bin/symposium");
  assert.deepEqual(command.args, [
    "board",
    "--repo",
    "/Users/benblum/project",
    "--port",
    "7349",
    "--no-open"
  ]);
});

test("recognizes selected folders that contain a git repository", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "symposium-desktop-"));
  fs.mkdirSync(path.join(dir, ".git"));

  assert.equal(isGitRepository(dir), true);
});

test("rejects selected folders without git metadata", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "symposium-desktop-"));

  assert.equal(isGitRepository(dir), false);
});

test("resolves the packaged macOS binary from Electron resources", () => {
  const binary = resolveSymposiumBinary({
    isPackaged: true,
    resourcesPath: "/Applications/Symposium Board.app/Contents/Resources",
    appPath: "/dev/null"
  });

  assert.equal(
    binary,
    "/Applications/Symposium Board.app/Contents/Resources/bin/symposium"
  );
});

test("resolves the development binary from the repository target folder", () => {
  const binary = resolveSymposiumBinary({
    isPackaged: false,
    resourcesPath: "/unused",
    appPath: path.join(__dirname, "..")
  });

  assert.equal(binary, path.resolve(__dirname, "..", "..", "target", "debug", "symposium"));
});

test("initializes git in the selected project folder", async () => {
  const calls = [];
  const result = await initializeGitRepository("/tmp/project", {
    spawnGit: (args, options) => {
      calls.push({ args, options });
      return Promise.resolve({ ok: true, code: 0, stderr: "" });
    }
  });

  assert.deepEqual(calls, [{ args: ["init"], options: { cwd: "/tmp/project" } }]);
  assert.deepEqual(result, { ok: true, code: 0, stderr: "" });
});

test("reports git init failures without throwing", async () => {
  const result = await initializeGitRepository("/tmp/project", {
    spawnGit: () =>
      Promise.resolve({ ok: false, code: 1, stderr: "fatal: nope" })
  });

  assert.equal(result.ok, false);
  assert.equal(result.code, 1);
  assert.equal(result.stderr, "fatal: nope");
});

test("getDevServerUrl returns null when SYMPOSIUM_DEV_URL is not set", () => {
  const original = process.env.SYMPOSIUM_DEV_URL;
  delete process.env.SYMPOSIUM_DEV_URL;
  assert.equal(getDevServerUrl(), null);
  if (original !== undefined) process.env.SYMPOSIUM_DEV_URL = original;
});

test("getDevServerUrl returns the env value when SYMPOSIUM_DEV_URL is set", () => {
  const original = process.env.SYMPOSIUM_DEV_URL;
  process.env.SYMPOSIUM_DEV_URL = "http://127.0.0.1:5173";
  assert.equal(getDevServerUrl(), "http://127.0.0.1:5173");
  if (original !== undefined) {
    process.env.SYMPOSIUM_DEV_URL = original;
  } else {
    delete process.env.SYMPOSIUM_DEV_URL;
  }
});

test("getDevBoardPort returns null when SYMPOSIUM_PORT is not set", () => {
  const original = process.env.SYMPOSIUM_PORT;
  delete process.env.SYMPOSIUM_PORT;
  assert.equal(getDevBoardPort(), null);
  if (original !== undefined) process.env.SYMPOSIUM_PORT = original;
});

test("getDevBoardPort returns the parsed port when SYMPOSIUM_PORT is set", () => {
  const original = process.env.SYMPOSIUM_PORT;
  process.env.SYMPOSIUM_PORT = "7349";
  assert.equal(getDevBoardPort(), 7349);
  if (original !== undefined) {
    process.env.SYMPOSIUM_PORT = original;
  } else {
    delete process.env.SYMPOSIUM_PORT;
  }
});
