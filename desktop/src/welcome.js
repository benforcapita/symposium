const button = document.getElementById("open-project");
const status = document.getElementById("status");

button.addEventListener("click", async () => {
  status.textContent = "Opening project...";
  const result = await window.symposiumDesktop.openProject();
  if (result?.canceled) {
    status.textContent = "";
    return;
  }
  if (result?.ok === false) {
    if (result.error === "git_init_declined") {
      status.textContent = "Git initialization was cancelled.";
    } else if (result.error === "git_init_failed") {
      status.textContent = "Could not initialize Git in this folder.";
    } else {
      status.textContent = "Could not open this project folder.";
    }
    return;
  }
  status.textContent = "Starting board...";
});

window.symposiumDesktop.onServerExit((payload) => {
  status.textContent = `Board server stopped${payload?.code ? ` with code ${payload.code}` : ""}.`;
});
