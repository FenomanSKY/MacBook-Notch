// Simulasikan batas IPC Tauri. Panel dan elemen audio menjalankan kode produksi.
export function installFocusSoundIpc(mode) {
  let next = 0;
  let token;
  const listeners = new Map();
  const commands = [];
  const publish = payload => {
    for (const handler of listeners.values()) handler({ event: "focus-yt-status", id: 1, payload: { token, ...payload } });
  };
  window.__qaSound = { commands, publish };
  window.isTauri = true;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_, id) => listeners.delete(id) };
  window.__TAURI_INTERNALS__ = {
    transformCallback(callback) { listeners.set(++next, callback); return next; },
    async invoke(command, args) {
      commands.push([command, args]);
      if (command === "plugin:event|listen") return args.handler;
      if (command === "yt_mini_open") {
        token = args.config.token;
        queueMicrotask(() => publish({ state: "connected" }));
        return mode === "timer" ? 1 : null;
      }
      if (command === "plugin:event|emit_to") {
        const action = args.payload.action;
        if (action === "start" || action === "play") {
          setTimeout(() => publish(mode === "error" ? { state: "error", code: 153 } : { state: "playing" }), 25);
        }
        if (action === "pause") publish({ state: "paused" });
        if (action === "stop") publish({ state: "closed" });
      }
      if (command === "yt_video_title") return args.id === "abcdefghijk" ? "Studi malam" : null;
    },
  };
}
