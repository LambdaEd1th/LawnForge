import { serveWorker } from "../../worker-runtime.js";

const url = new URL("./pkg/__MODULE__.js", import.meta.url);
serveWorker(url, (module, kind, payload) => module.archive_task(kind, payload));
