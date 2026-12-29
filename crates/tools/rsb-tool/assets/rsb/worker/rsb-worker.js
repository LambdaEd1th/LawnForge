import { serveWorker } from "../../worker-runtime.js";

const url = new URL("./pkg/rsb_preview_worker.js?v=20261119-resource-image-v2", import.meta.url);
serveWorker(url, (module, kind, payload) => {
  switch (kind) {
    case "unpack": return module.unpack_packet_preview(payload);
    case "encode": return module.encode_texture_preview(payload);
    case "preview": return module.decode_preview(payload);
    case "resource_image": return module.render_resource_png(payload);
    case "replace_resource_image": return module.edit_resource_image(payload);
    default: throw new Error(`Unknown RSB worker request: ${kind}`);
  }
});
