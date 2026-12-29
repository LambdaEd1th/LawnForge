import { serveWorker } from "../../worker-runtime.js";

const url = new URL("./pkg/smf_worker.js?v=20260822-smf-1", import.meta.url);
serveWorker(url, (module, kind, payload) => {
  switch (kind) {
    case "prepare": return module.prepare_smf(payload);
    case "rebuild": return module.rebuild_smf(payload);
    default: throw new Error(`Unknown SMF worker request: ${kind}`);
  }
});
