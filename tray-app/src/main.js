const { invoke } = window.__TAURI__.core;

const apiKeyInput = document.getElementById("api-key");
const budgetInput = document.getElementById("budget");
const refreshInput = document.getElementById("refresh");
const statusEl = document.getElementById("status");
const form = document.getElementById("settings-form");

async function loadSettings() {
  const settings = await invoke("get_settings");
  if (settings.admin_api_key) apiKeyInput.value = settings.admin_api_key;
  if (settings.budget_usd != null) budgetInput.value = settings.budget_usd;
  refreshInput.value = settings.refresh_secs ?? 300;
}

form.addEventListener("submit", async (e) => {
  e.preventDefault();
  statusEl.textContent = "Saving…";
  try {
    await invoke("save_settings", {
      settings: {
        admin_api_key: apiKeyInput.value.trim() || null,
        budget_usd: budgetInput.value === "" ? null : Number(budgetInput.value),
        refresh_secs: Number(refreshInput.value) || 300,
      },
    });
    statusEl.textContent = "Saved. Refreshing tray…";
  } catch (err) {
    statusEl.textContent = `Failed to save: ${err}`;
  }
});

loadSettings();
