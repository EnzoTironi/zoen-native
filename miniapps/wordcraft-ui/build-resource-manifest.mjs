import { buildBinaryResourceManifest } from "../../tools/miniapp-build/binary-resource-manifest.mjs";

await buildBinaryResourceManifest("wordcraft", process.argv.slice(2), {
  name: "WordCraft",
  revisionError: "The configured Word engine revision changed",
});
