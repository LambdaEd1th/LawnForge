import { serveWorker } from "../../worker-runtime.js";

const url = new URL("./pkg/__MODULE__.js", import.meta.url);
serveWorker(url, (module, kind, payload) => {
  switch (kind) {
    case "prepare": return module.prepare_smf(payload);
    case "rebuild": return module.rebuild_smf(payload);
    default: throw new Error(`Unknown SMF worker request: ${kind}`);
  }
});
