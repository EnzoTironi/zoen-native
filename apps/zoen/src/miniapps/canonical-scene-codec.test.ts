import assert from 'node:assert/strict';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

test('the standalone scene codec can be bundled without the frame host', async () => {
  const { metafile } = await build({
    absWorkingDir: fileURLToPath(new URL('.', import.meta.url)),
    entryPoints: ['canonical-scene-codec.ts'],
    bundle: true,
    metafile: true,
    write: false,
  });
  assert.ok(!Object.hasOwn(metafile.inputs, 'canonical-scene.ts'));
});
