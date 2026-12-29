import { serveWorker } from "../../worker-runtime.js";

const url = new URL("./pkg/archive_worker.js?v=2", import.meta.url);
serveWorker(url, (module, kind, payload) => module.archive_task(kind, payload));
