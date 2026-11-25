const scanner = (async () => {
    const runtime = await import("./pkg/rsb_catalog_worker.js?v=7");
    await runtime.default({
        module_or_path: new URL("./pkg/rsb_catalog_worker_bg.wasm?v=7", import.meta.url),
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
            case "external_manifest":
                response = job.external_manifest(payload[0], new Uint8Array(await payload[1].arrayBuffer()));
                break;
            case "packet": job.packet(...payload); break;
            case "warning": job.warning(payload); break;
            case "finish":
                if (!(payload instanceof Uint8Array)) {
                    throw new Error("资源目录 Worker 未收到二进制数据");
                }
                response = job.finish(payload);
                break;
            case "next": response = job.next_batch(); break;
            case "definition_add": job.definition_add(...payload); break;
            case "definition_apply": response = job.definition_apply(...payload); break;
            case "definition_next": response = job.definition_next(); break;
            case "repack": response = job.repack(...payload); break;
            case "save_plan": response = job.save_plan(...payload); break;
            default: throw new Error(`Unknown resource catalog request: ${kind}`);
        }
        const buffers = (Array.isArray(response) ? response : [response])
            .filter(value => value instanceof Uint8Array)
            .map(value => value.buffer);
        self.postMessage({ id, ok: true, response }, buffers);
    } catch (error) {
        self.postMessage({
            id,
            ok: false,
            error: error instanceof Error ? error.message : String(error),
        });
    }
};
