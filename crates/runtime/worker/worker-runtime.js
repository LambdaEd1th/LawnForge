// The loaders are staged beside the JS and Wasm produced by wasm-pack.
// Keep the query string on both imports, including in deployments below a subpath.
export async function loadWorker(url) {
  const wasm = new URL(url);
  wasm.pathname = wasm.pathname.replace(/\.js$/, "_bg.wasm");
  const module = await import(url.href);
  await module.default({ module_or_path: wasm });
  return module;
}

// Only the next independent request retries a failed import.
export function serveWorker(url, dispatch) {
  let runtime;
  self.onmessage = async ({ data: { id, request } }) => {
    try {
      runtime ??= loadWorker(url).catch(error => {
        runtime = undefined;
        throw error;
      });
      // These handlers are synchronous after initialization, preserving FIFO
      // ordering for archive sessions even when several messages wait on load.
      const module = await runtime;
      const response = dispatch(module, request.kind, request.payload);
      self.postMessage({ id, ok: true, response }, [...transferables(response)]);
    } catch (error) {
      self.postMessage({ id, ok: false, error: error instanceof Error ? error.message : String(error) });
    }
  };
}

// wasm-bindgen returns owned buffers. Multiple views can share a buffer, which
// can appear only once in the transfer list.
function transferables(value, buffers = new Set()) {
  if (ArrayBuffer.isView(value)) {
    buffers.add(value.buffer);
  } else if (value instanceof ArrayBuffer) {
    buffers.add(value);
  } else if (value && typeof value === "object") {
    for (const item of Object.values(value)) transferables(item, buffers);
  }
  return buffers;
}
