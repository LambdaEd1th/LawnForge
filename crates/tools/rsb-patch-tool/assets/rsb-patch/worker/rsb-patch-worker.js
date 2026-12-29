import { serveWorker } from "../../worker-runtime.js";

const url = new URL("./pkg/rsb_patch_worker.js?v=20260822-rsb-patch-1", import.meta.url);
serveWorker(url, (module, kind, payload) => {
  switch (kind) {
    case "inspect": return module.inspect_rsb_patch(payload);
    case "create": return module.create_rsb_patch(payload);
    case "apply": return module.apply_rsb_patch(payload);
    default: throw new Error(`Unknown RSBPatch worker request: ${kind}`);
  }
});
