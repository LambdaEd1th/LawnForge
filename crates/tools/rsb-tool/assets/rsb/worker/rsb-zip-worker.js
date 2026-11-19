const ready = (async () => {
    const runtime = await import("./pkg/rsb_catalog_worker.js?v=6");
    await runtime.default({
        module_or_path: new URL("./pkg/rsb_catalog_worker_bg.wasm?v=6", import.meta.url),
    });
    return runtime;
})();

let zip;
let files = [];
let scratch;

async function openScratch(options) {
    if (!options) return;
    const [directory, name] = options;
    try {
        const root = await navigator.storage.getDirectory();
        const folder = await root.getDirectoryHandle(directory, { create: true });
        // A tab can close before its cleanup timer fires. Only prune
        // stale files with this application's generated scratch names.
        const before = Date.now() - 24 * 60 * 60 * 1000;
        try {
            for await (const [key, entry] of folder.entries()) {
                const match = /^(\d{13})-[0-9a-f]{32}\.zip$/.exec(key);
                if (entry.kind === "file" && match && Number(match[1]) < before) {
                    await folder.removeEntry(key).catch(() => {});
                }
            }
        } catch (_) {}
        const file = await folder.getFileHandle(name, { create: true });
        return { file, handle: await file.createSyncAccessHandle() };
    } catch (_) {
        // Private/older WebKit sessions can deny OPFS. Their Blob
        // implementation can still assemble the original export.
        return undefined;
    }
}

function writeScratch(offset, bytes) {
    if (scratch.handle.write(bytes, { at: offset }) !== bytes.byteLength) {
        throw new Error("ZIP 临时文件写入不完整");
    }
}

async function finish(layout) {
    const options = { type: "application/zip" };
    if (scratch) {
        for (const part of layout) {
            if (Array.isArray(part)) writeScratch(...part);
        }
        scratch.handle.flush();
        scratch.handle.close();
        const file = await scratch.file.getFile();
        return new Blob([file], options);
    }
    const parts = [];
    for (const part of layout) {
        if (typeof part === "number") {
            for (const blob of files[part]) parts.push(blob);
        } else {
            parts.push(part[1]);
        }
    }
    return new Blob(parts, options);
}

self.onmessage = async ({ data: { id, request: { kind, payload } } }) => {
    try {
        const runtime = await ready;
        let response = null;
        switch (kind) {
            case "zip_open":
                zip = new runtime.ExportZip();
                scratch = await openScratch(payload);
                response = !!scratch;
                break;
            case "zip_begin":
                zip.begin_file(...payload);
                if (!scratch) files.push([]);
                break;
            case "zip_chunk": {
                const offset = zip.write_chunk(payload);
                if (scratch) writeScratch(offset, payload);
                else files.at(-1).push(new Blob([payload]));
                break;
            }
            case "zip_finish": {
                response = await finish(zip.finish());
                // A browser can create a Blob wrapper before allocating
                // its backing data. Detect an unreadable ZIP here, not
                // after reporting success and clicking a broken link.
                await response.slice(0, 1).arrayBuffer();
                break;
            }
            default: throw new Error(`Unknown RSB ZIP request: ${kind}`);
        }
        self.postMessage({ id, ok: true, response });
    } catch (error) {
        self.postMessage({ id, ok: false, error: error instanceof Error ? error.message : String(error) });
    }
};
