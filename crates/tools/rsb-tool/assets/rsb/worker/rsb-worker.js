import { serveWorker } from "../../worker-runtime.js";

const url = new URL("./pkg/__MODULE__.js", import.meta.url);
serveWorker(url, (module, kind, payload) => {
  switch (kind) {
    case "decode_section": return module.decode_section(...payload);
    case "unpack": return module.unpack_packet_preview(payload);
    case "encode": return module.encode_texture_preview(payload);
    case "preview": return module.decode_preview(payload);
    case "raster": return module.render_raster_png(payload);
    case "resource_image": return module.render_resource_png(payload);
    case "replace_resource_image": return module.edit_resource_image(payload);
    default: throw new Error(`Unknown RSB worker request: ${kind}`);
  }
});
