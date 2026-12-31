import { loadWorker } from "../../worker-runtime.js";

const url = new URL("./pkg/__MODULE__.js", import.meta.url);
let ready;

function errorMessage(error) {
  return error instanceof Error ? error.message : String(error);
}

async function dispatch(message) {
  const runtime = await (ready ??= loadWorker(url));

  if (message.kind === "mode-switch") {
    return runtime.rton_worker_mode_switch(message.request);
  }
  if (message.kind === "parse") {
    return runtime.rton_worker_parse(message.request);
  }
  if (message.kind === "rton-size") {
    return runtime.rton_worker_rton_size(message.request);
  }
  if (message.kind === "text-surface") {
    return runtime.rton_worker_text_surface(message.request);
  }
  if (message.kind === "text-surface-file") {
    const buffer = await message.file.arrayBuffer();
    return runtime.rton_worker_text_surface({
      bytes: new Uint8Array(buffer),
      format: message.format,
    });
  }
  if (message.kind === "inspect") {
    return runtime.rton_worker_inspect(message.request);
  }
  if (message.kind === "crypto") {
    const bytes = message.request?.bytes;
    if (!(bytes instanceof Uint8Array)) throw new Error("Missing encrypted RTON byte snapshot");
    if (bytes.byteLength > runtime.rton_worker_crypto_limit(message.request.operation)) {
      throw new Error("Web encrypted RTON processing supports up to 64 MiB before wrapper padding");
    }
    return runtime.rton_worker_crypto(message.request);
  }
  if (message.kind === "hex-search") {
    return runtime.rton_worker_hex_search(message.request);
  }
  if (message.kind === "batch-zip-start") {
    return runtime.rton_worker_batch_zip_start(message.request);
  }
  if (message.kind === "batch-zip-push") {
    const limit = runtime.rton_worker_batch_zip_source_limit();
    let bytes = message.bytes;
    if (message.file) {
      if (message.file.size > limit) return { error: "RTON batch source exceeds 32 MiB" };
      try {
        bytes = new Uint8Array(await message.file.arrayBuffer());
      } catch (error) {
        return { error: errorMessage(error) };
      }
    }
    if (!(bytes instanceof Uint8Array)) throw new Error("Missing RTON batch source snapshot");
    if (bytes.byteLength > limit) return { error: "RTON batch source exceeds 32 MiB" };
    if (message.original && message.original.byteLength > limit) {
      return { error: "RTON batch source exceeds 32 MiB" };
    }
    return runtime.rton_worker_batch_zip_push({
      original: message.original,
      path: message.path,
      bytes,
      format: message.format,
    });
  }
  if (message.kind === "batch-zip-finish") {
    // Blobs can be structured-cloned as handles. The UI downloads it without
    // flattening the ZIP into its Rust memory or creating a second Blob.
    const { bytes } = runtime.rton_worker_batch_zip_finish();
    return new Blob([bytes], { type: "application/zip" });
  }
  throw new Error(`Unknown RTON worker request: ${message.kind}`);
}

self.onmessage = async (event) => {
  const id = event.data.id;
  try {
    const response = await dispatch(event.data);
    const bytes = response?.surface?.RtonBytes;
    const transfer = bytes instanceof Uint8Array ? [bytes.buffer] : [];
    self.postMessage({ id, ok: true, response }, transfer);
  } catch (error) {
    self.postMessage({ id, ok: false, error: errorMessage(error) });
  }
};
