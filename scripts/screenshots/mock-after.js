// Runs after app.js: shows the live meter's "recovered" readout for the demo sweep.
setTimeout(() => {
  const d = window.__DEMO__;
  startRecovery(d.before, d.sweepT, d.estimate, false);
  recovery.until = 0; // measuring window is over
  renderLive();
}, 400);

// The Dashboard's "Ready to free" normally waits for the background scans; run them now.
setTimeout(() => { scanOnce("disk", scanDisk).then(renderReady); scanOnce("browser", scanBrowsers).then(renderReady); }, 300);

// ?why=<pid> opens the "Why is this busy?" panel (for screenshots)
if (new URLSearchParams(location.search).get("why")) setTimeout(() => processWhy(Number(new URLSearchParams(location.search).get("why")), document.querySelector("[data-why]")), 900);

// ?view=excluded opens a list filter (for screenshots)
if (new URLSearchParams(location.search).get("view")) setTimeout(() => document.querySelector(`[data-disk-view="${new URLSearchParams(location.search).get("view")}"]`)?.click(), 1200);

// ?scrollto=chats scrolls Dev Disk to the Claude Code chats section (for the chat history guide)
if (new URLSearchParams(location.search).get("scrollto") === "chats") setTimeout(() => [...document.querySelectorAll("tr.group")].find((r) => r.textContent.includes("🗂️"))?.scrollIntoView({ block: "start" }), 1500);

// ?scan=finders runs the three Find scans (for screenshots)
if (new URLSearchParams(location.search).get("scan") === "finders") setTimeout(() => { document.querySelectorAll("[data-fd-scan]").forEach((b) => b.click()); document.getElementById("fd-space-scan")?.click(); document.getElementById("fd-move-scan")?.click(); }, 600);
