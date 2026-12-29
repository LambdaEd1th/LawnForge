async function initialize() {
  const runtime = await import("./pkg/rton_editor_worker.js");
  await runtime.default();
  return runtime;
}

let ready;

function errorMessage(error) {
  return error instanceof Error ? error.message : String(error);
}

function collectTransferables(value, transfer = [], seen = new Set()) {
  if (value === null || typeof value !== "object") return transfer;
  if (ArrayBuffer.isView(value)) {
    const buffer = value.buffer;
    if (buffer instanceof ArrayBuffer && !seen.has(buffer)) {
      seen.add(buffer);
      transfer.push(buffer);
    }
    return transfer;
  }
  if (value instanceof ArrayBuffer && !seen.has(value)) {
    seen.add(value);
    transfer.push(value);
  }
  return transfer;
}

async function dispatch(message) {
  const runtime = await (ready ??= initialize());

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
  if (message.kind === "open-text") {
    return runtime.rton_worker_open_text(message.request);
  }
  if (message.kind === "open-text-file") {
    const buffer = await message.file.arrayBuffer();
    return runtime.rton_worker_open_text({
      bytes: new Uint8Array(buffer),
      format: message.format,
      search_query: message.search_query ?? "",
    });
  }
  if (message.kind === "tree") {
    return runtime.rton_worker_tree(message.request);
  }
  if (message.kind === "value-search") {
    return runtime.rton_worker_value_search(message.request);
  }
  if (message.kind === "locate-text") {
    return runtime.rton_worker_locate_text(message.request);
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
  if (message.kind === "text-search") {
    return runtime.rton_worker_text_search(message.request);
  }
  if (message.kind === "hex-search") {
    return runtime.rton_worker_hex_search(message.request);
  }
  if (message.kind === "release-document") {
    return runtime.rton_worker_release_document(message.request);
  }
  if (message.kind === "batch") {
    return runtime.rton_worker_batch(message.request);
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
    return runtime.rton_worker_batch_zip_push({
      path: message.path,
      source: { Bytes: { bytes, format: message.format } },
    });
  }
  if (message.kind === "batch-zip-finish") {
    // Blobs can be structured-cloned as handles. The UI downloads it without
    // flattening the ZIP into its Rust memory or creating a second Blob.
    const { bytes } = runtime.rton_worker_batch_zip_finish();
    return new Blob([bytes], { type: "application/zip" });
  }
  return runtime.rton_worker_mode_switch(message.request);
}

self.onmessage = async (event) => {
  const id = event.data.id;
  try {
    const response = await dispatch(event.data);
    const transfer = [];
    collectTransferables(response?.surface?.RtonBytes, transfer);
    for (const item of response?.results ?? []) {
      collectTransferables(item.bytes, transfer);
    }
    self.postMessage({ id, ok: true, response }, transfer);
  } catch (error) {
    self.postMessage({ id, ok: false, error: errorMessage(error) });
  }
};
