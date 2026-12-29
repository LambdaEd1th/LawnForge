import { serveWorker } from "../../worker-runtime.js";

const url = new URL("./pkg/wem_audio_worker.js?v=20260729-wem-audio-1", import.meta.url);
serveWorker(url, (module, kind, payload) => {
  switch (kind) {
    case "prepare": return module.prepare_audio(payload);
    case "convert": return module.convert_audio(payload);
    default: throw new Error(`Unknown WEM worker request: ${kind}`);
  }
});
