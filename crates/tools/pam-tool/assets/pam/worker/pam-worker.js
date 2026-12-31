import { loadWorker } from "../../worker-runtime.js";

const url = new URL("./pkg/__MODULE__.js", import.meta.url);
const runtime = loadWorker(url).then(module => new module.ExportSession());
// Initialization can fail before the first request reaches the worker. The
// request still observes the original failure by awaiting this same promise.
runtime.catch(() => {});

self.onmessage = async ({ data: { id, request } }) => {
  try {
    const response = await (await runtime).perform(request);
    const transfers = response.bytes instanceof Uint8Array
      ? [response.bytes.buffer]
      : [];
    self.postMessage({ id, ok: true, response }, transfers);
  } catch (error) {
    self.postMessage({
      id,
      ok: false,
      error: error instanceof Error ? error.message : String(error),
    });
  }
};
