import { buildBinaryResourceManifest } from "../../tools/miniapp-build/binary-resource-manifest.mjs";

await buildBinaryResourceManifest("gridcraft", process.argv.slice(2), {
  name: "GridCraft",
  seedPath: new URL("./seed.json", import.meta.url),
  revisionError: "The configured Grid engine revision changed",
});
