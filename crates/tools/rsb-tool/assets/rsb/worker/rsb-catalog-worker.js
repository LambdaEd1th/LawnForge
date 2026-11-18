const scanner = (async () => {
    const runtime = await import("./pkg/rsb_catalog_worker.js?v=1");
    await runtime.default({
        module_or_path: new URL("./pkg/rsb_catalog_worker_bg.wasm?v=1", import.meta.url),
    });
    return new runtime.Scanner();
})();

self.onmessage = async ({ data: { id, request } }) => {
    try {
        const job = await scanner;
        const { kind, payload } = request;
        let response = null;
        switch (kind) {
            case "embedded": job.embedded(payload); break;
            case "manifest": job.manifest(...payload); break;
            case "packet": job.packet(...payload); break;
            case "warning": job.warning(payload); break;
            case "finish": response = job.finish(payload); break;
            case "next": response = job.next_batch(); break;
            default: throw new Error(`Unknown resource catalog request: ${kind}`);
        }
        self.postMessage({ id, ok: true, response }, response ? [response.buffer] : []);
    } catch (error) {
        self.postMessage({
            id,
            ok: false,
            error: error instanceof Error ? error.message : String(error),
        });
    }
};
