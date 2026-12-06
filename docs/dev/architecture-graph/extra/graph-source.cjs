const cp = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path').posix;
const root = path.resolve('work/zoen');
const ts = require(
  process.env.ZOEN_GRAPH_TYPESCRIPT ||
    root + '/apps/zoen/node_modules/typescript',
);
const revision = process.argv[2];
const git = (args, opts = {}) =>
  cp.execFileSync('git', args, {
    cwd: root,
    maxBuffer: 100 * 1024 ** 2,
    ...opts,
  });
const tracked = new Set(
  git(['ls-tree', '-rz', '--name-only', revision], { encoding: 'utf8' })
    .split('\0')
    .filter(Boolean),
);
const files = [...tracked].filter(
  (p) =>
    !p.startsWith('docs/dev/architecture-graph/') &&
    /\.(?:[cm]?[jt]sx?)$/.test(p),
);
const manifests = [...tracked].filter((p) =>
  /^(?:apps|packages|infra|miniapps|tools|scripts)\/.*\/package.json$/.test(p),
);
const blobs = git(['cat-file', '--batch'], {
  input:
    [...files, ...manifests].map((p) => revision + ':' + p).join('\n') + '\n',
});
const content = new Map();
let offset = 0;
for (const file of [...files, ...manifests]) {
  const end = blobs.indexOf(10, offset),
    size = Number(blobs.toString('utf8', offset, end).split(' ')[2]);
  content.set(file, blobs.toString('utf8', end + 1, end + 1 + size));
  offset = end + size + 2;
}
const packages = manifests.map((file) => [
  path.dirname(file),
  JSON.parse(content.get(file)),
]);
const resolutions = new Map();
function resolve(from, name, platform) {
  let base;
  if (name.startsWith('.')) base = path.join(path.dirname(from), name);
  else if (name.startsWith('@/assets/') && from.startsWith('apps/zoen/'))
    base = 'apps/zoen/assets/' + name.slice(9);
  else if (name.startsWith('@/') && from.startsWith('apps/zoen/'))
    base = 'apps/zoen/src/' + name.slice(2);
  else {
    const found = packages.find(
      ([dir, p]) =>
        p.name && (name === p.name || name.startsWith(p.name + '/')),
    );
    if (!found) return ['external', name];
    const [dir, p] = found,
      sub = name.slice(p.name.length),
      entry =
        p.exports?.[sub ? '.' + sub : '.'] ?? (sub ? sub.slice(1) : p.main);
    if (typeof entry !== 'string') return ['unresolved', name];
    base = path.join(dir, entry);
  }
  const key = platform + '|' + base;
  if (resolutions.has(key)) return resolutions.get(key);
  const suffixes =
    platform === 'node'
      ? ['']
      : platform === 'web'
        ? ['.web', '']
        : ['.' + platform, '.native', ''];
  const ext = path.extname(base),
    items = [base];
  const extensions = [
    'js',
    'jsx',
    'json',
    'ts',
    'tsx',
    'mjs',
    'cjs',
    'mts',
    'cts',
  ];
  if (
    ![
      '.js',
      '.jsx',
      '.json',
      '.ts',
      '.tsx',
      '.mjs',
      '.cjs',
      '.mts',
      '.cts',
      '.css',
      '.png',
      '.svg',
      '.wasm',
    ].includes(ext)
  ) {
    for (const stem of [base, base + '/index'])
      for (const e of extensions)
        for (const suff of suffixes) items.push(stem + suff + '.' + e);
  } else if (/\.[cm]?jsx?$/.test(ext)) {
    for (const e of ['ts', 'tsx', 'mts', 'cts'])
      items.push(base.slice(0, -ext.length) + '.' + e);
  }
  const target = items.find((p) => tracked.has(p));
  let result = target ? ['local', target] : ['unresolved', base];
  if (!target && base.includes('/node_modules/'))
    result = ['installed-path', base];
  if (!target && base.endsWith('/core/zoen_web_core.js'))
    result = ['generated', base];
  if (!target && ext === '.png') {
    const variants = [2, 3]
      .map((scale) => base.slice(0, -4) + '@' + scale + 'x.png')
      .filter((p) => tracked.has(p));
    if (variants.length) result = ['density-assets', variants.join('|')];
  }
  resolutions.set(key, result);
  return result;
}
const rows = [],
  dynamic = [],
  modules = [],
  duplicates = [],
  bodies = new Map();
for (const file of files) {
  const src = content.get(file);
  const ast = ts.createSourceFile(file, src, ts.ScriptTarget.Latest, true);
  const statements = [];
  function walk(n) {
    let kind, spec;
    if (ts.isImportDeclaration(n) || ts.isExportDeclaration(n)) {
      kind = 'static';
      spec = n.moduleSpecifier;
      if (n.isTypeOnly || n.importClause?.isTypeOnly) kind = 'type';
    }
    if (
      ts.isCallExpression(n) &&
      (n.expression.kind === ts.SyntaxKind.ImportKeyword ||
        (ts.isIdentifier(n.expression) && n.expression.text === 'require'))
    ) {
      kind =
        n.expression.kind === ts.SyntaxKind.ImportKeyword
          ? 'dynamic'
          : 'require';
      spec = n.arguments[0];
      if (!spec || !ts.isStringLiteralLike(spec)) {
        dynamic.push([
          file,
          ast.getLineAndCharacterOfPosition(n.getStart()).line + 1,
          kind,
        ]);
        spec = null;
      }
    }
    if (spec && ts.isStringLiteralLike(spec))
      statements.push([
        kind,
        spec.text,
        ast.getLineAndCharacterOfPosition(n.getStart()).line + 1,
      ]);
    if (
      ts.isFunctionDeclaration(n) &&
      n.name &&
      n.body &&
      !/test|spec|fixture/i.test(file)
    ) {
      const body = n.body.getText(ast);
      if (n.body.statements.length >= 3 && body.length >= 180) {
        const others = bodies.get(body) || [];
        others.push([
          file,
          n.name.text,
          ast.getLineAndCharacterOfPosition(n.getStart()).line + 1,
        ]);
        bodies.set(body, others);
      }
    }
    ts.forEachChild(n, walk);
  }
  walk(ast);
  // transpileModule removes unused and inferred type imports just as standalone TS transpilation does.
  let emitted;
  if (
    /\.[cm]?tsx?$/.test(file) &&
    !file.endsWith('.d.ts') &&
    statements.some(([k]) => k === 'static')
  ) {
    const js = ts.transpileModule(src, {
      fileName: file,
      compilerOptions: {
        module: ts.ModuleKind.ESNext,
        target: ts.ScriptTarget.ESNext,
        jsx: ts.JsxEmit.Preserve,
      },
    }).outputText;
    emitted = new Set(
      ts
        .createSourceFile(
          'module.js',
          js,
          ts.ScriptTarget.Latest,
          true,
          ts.ScriptKind.JSX,
        )
        .statements.map((n) => n.moduleSpecifier?.text)
        .filter(Boolean),
    );
  }
  const test =
    /(?:\.(?:test|spec)\.|\/(?:tests?|__tests__|fixtures?|e2e|acceptance|transport-tests|browser-tests)\/)/.test(
      file,
    );
  modules.push([file, test]);
  for (let [kind, name, line] of statements) {
    if (kind === 'static' && emitted && !emitted.has(name)) kind = 'erased';
    for (const platform of file.startsWith('apps/zoen/')
      ? ['ios', 'android', 'web']
      : ['node']) {
      const [status, to] = resolve(file, name, platform);
      rows.push([platform, file, to, kind, line, status, name]);
    }
  }
}
for (const [, members] of bodies)
  if (members.length > 1) duplicates.push(members);
fs.writeFileSync(
  process.env.ZOEN_GRAPH_SOURCES || 'work/graph-source.json',
  JSON.stringify({
    revision,
    typescript: ts.version,
    packages,
    modules,
    rows,
    dynamic,
    duplicates,
  }),
);
