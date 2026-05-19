const { app, BrowserWindow, dialog, ipcMain, Menu, session } = require("electron");
const { spawn } = require("node:child_process");
const http = require("node:http");
const path = require("node:path");

const {
  buildBoardCommand,
  findFreePort,
  getDevBoardPort,
  getDevServerUrl,
  initializeGitRepository,
  isGitRepository,
  resolveSymposiumBinary
} = require("./desktop-app");

let mainWindow;
let boardProcess;

async function createWindow() {
  mainWindow = new BrowserWindow({
    width: 1280,
    height: 860,
    minWidth: 980,
    minHeight: 680,
    title: "Symposium Board",
    icon: path.join(__dirname, "icon.png"),
    backgroundColor: "#151713",
    webPreferences: {
      contextIsolation: true,
      nodeIntegration: false,
      preload: path.join(__dirname, "preload.js")
    }
  });

  Menu.setApplicationMenu(buildMenu());

  // In dev mode, skip the welcome screen and open directly
  const devUrl = getDevServerUrl();
  if (devUrl) {
    const devPort = getDevBoardPort();
    const repoPath = process.cwd();
    mainWindow.setTitle(`Symposium Board (dev) - ${path.basename(repoPath)}`);
    await waitForBoard(devPort);
    await mainWindow.loadURL(devUrl);
    return;
  }

  await mainWindow.loadFile(path.join(__dirname, "welcome.html"));
}

function buildMenu() {
  return Menu.buildFromTemplate([
    {
      label: "Symposium Board",
      submenu: [{ role: "about" }, { type: "separator" }, { role: "quit" }]
    },
    {
      label: "File",
      submenu: [
        {
          label: "Open Folder...",
          accelerator: "CommandOrControl+O",
          click: () => openProjectFromDialog()
        },
        { type: "separator" },
        { role: "close" }
      ]
    },
    {
      label: "View",
      submenu: [{ role: "reload" }, { role: "toggleDevTools" }, { type: "separator" }, { role: "resetZoom" }, { role: "zoomIn" }, { role: "zoomOut" }]
    }
  ]);
}

async function openProjectFromDialog() {
  const result = await dialog.showOpenDialog(mainWindow, {
    title: "Open Project Folder",
    properties: ["openDirectory"]
  });

  if (result.canceled || result.filePaths.length === 0) {
    return { canceled: true };
  }

  return openProject(result.filePaths[0]);
}

async function openProject(repoPath) {
  if (!isGitRepository(repoPath)) {
    const choice = await dialog.showMessageBox(mainWindow, {
      type: "question",
      title: "Not a Git Repository",
      message: "This folder is not a Git repository.",
      detail: `${repoPath} does not contain .git metadata. Initialize Git here?`,
      buttons: ["Initialize Git", "Cancel"],
      defaultId: 0,
      cancelId: 1
    });

    if (choice.response === 1) {
      return { ok: false, error: "git_init_declined" };
    }

    const initResult = await initializeGitRepository(repoPath);
    if (!initResult.ok) {
      await dialog.showMessageBox(mainWindow, {
        type: "error",
        title: "Git Initialization Failed",
        message: "Could not initialize Git in this folder.",
        detail: initResult.stderr || `git init exited with code ${initResult.code}`
      });
      return { ok: false, error: "git_init_failed" };
    }
  }

  // In dev mode, use the already-running board server (no spawning needed)
  const devUrl = getDevServerUrl();
  if (devUrl) {
    const devPort = getDevBoardPort();
    await waitForBoard(devPort);
    await mainWindow.loadURL(devUrl);
    mainWindow.setTitle(`Symposium Board (dev) - ${path.basename(repoPath)}`);
    return { ok: true, port: devPort, repoPath };
  }

  stopBoardProcess();
  const port = await findFreePort();
  const binaryPath = resolveSymposiumBinary({
    isPackaged: app.isPackaged,
    resourcesPath: process.resourcesPath,
    appPath: app.getAppPath()
  });
  const command = buildBoardCommand({ binaryPath, repoPath, port });

  boardProcess = spawn(command.command, command.args, {
    cwd: repoPath,
    stdio: ["ignore", "pipe", "pipe"]
  });

  let stderr = "";
  boardProcess.stderr.on("data", (chunk) => {
    stderr += chunk.toString();
  });
  boardProcess.once("exit", async (code) => {
    if (mainWindow && !mainWindow.isDestroyed()) {
      await mainWindow.webContents.send("symposium:server-exit", { code, stderr });
    }
  });

  await waitForBoard(port);
  await mainWindow.loadURL(`http://127.0.0.1:${port}`);
  mainWindow.setTitle(`Symposium Board - ${path.basename(repoPath)}`);
  return { ok: true, port, repoPath };
}

function waitForBoard(port) {
  const deadline = Date.now() + 10_000;

  return new Promise((resolve, reject) => {
    const poll = () => {
      const request = http.get(`http://127.0.0.1:${port}/api/board`, (response) => {
        response.resume();
        if (response.statusCode === 200) {
          resolve();
          return;
        }
        retry();
      });
      request.on("error", retry);
    };

    const retry = () => {
      if (Date.now() > deadline) {
        reject(new Error(`Timed out waiting for Symposium board server on port ${port}`));
        return;
      }
      setTimeout(poll, 150);
    };

    poll();
  });
}

function stopBoardProcess() {
  if (boardProcess && !boardProcess.killed) {
    boardProcess.kill();
  }
  boardProcess = undefined;
}

ipcMain.handle("symposium:open-project", () => openProjectFromDialog());

app.whenReady().then(() => {
  // Set Content Security Policy for all renderer processes
  session.defaultSession.webRequest.onHeadersReceived((details, callback) => {
    callback({
      responseHeaders: {
        ...details.responseHeaders,
        "Content-Security-Policy": [
          "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self' http://127.0.0.1:*; img-src 'self' data:; font-src 'self'"
        ]
      }
    });
  });
  createWindow();
});

app.on("window-all-closed", () => {
  stopBoardProcess();
  if (process.platform !== "darwin") {
    app.quit();
  }
});

app.on("before-quit", stopBoardProcess);

app.on("activate", () => {
  if (BrowserWindow.getAllWindows().length === 0) {
    createWindow();
  }
});
