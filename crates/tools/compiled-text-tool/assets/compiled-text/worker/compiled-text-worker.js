import { serveWorker } from "../../worker-runtime.js";

const url = new URL("./pkg/compiled_text_worker.js?v=20260824-compiled-text-1", import.meta.url);
serveWorker(url, (module, kind, payload) => {
  switch (kind) {
    case "decode": return module.decode_compiled_text(payload);
    case "encode": return module.encode_compiled_text(payload);
    default: throw new Error(`Unknown Compiled Text worker request: ${kind}`);
  }
});
