const { spawn } = require('node:child_process');
const { statSync } = require('node:fs');
const { basename, join, resolve } = require('node:path');
const { createInterface } = require('node:readline');
const { parseArgs } = require('node:util');
const { baseUrl, groups, suitesFor, testEnv } = require('./web-test-config.cjs');

let server;
let suite;
for (const [signal, status] of [['SIGINT', 130], ['SIGTERM', 143]]) {
  process.once(signal, () => {
    suite?.kill(signal);
    server?.kill();
    process.exit(status);
  });
}

async function servePackage(path) {
  const folder = resolve(path);
  if (!basename(folder) || !statSync(join(folder, 'index.html'), { throwIfNoEntry: false })?.isFile()) {
    throw new Error(`Expected an existing Web package with index.html: ${folder}`);
  }
  const prefix = `/${encodeURIComponent(basename(folder))}/`;
  // Mount exactly this package (not its parent) at its Pages-style path.
  // Python's static handler preserves the same MIME handling as the CI server.
  const script = `
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import sys

folder, prefix = sys.argv[1:]
class Package(SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=folder, **kwargs)

    def send_head(self):
        if not self.path.startswith(prefix):
            self.send_error(404)
            return None
        self.path = self.path[len(prefix) - 1:]
        return super().send_head()

    def log_message(self, *args):
        pass

with ThreadingHTTPServer(('127.0.0.1', 0), Package) as server:
    print(server.server_port, flush=True)
    server.serve_forever()
`;
  server = spawn('python3', ['-u', '-c', script, folder, prefix], { stdio: ['ignore', 'pipe', 'inherit'] });
  const port = await new Promise((ok, reject) => {
    const lines = createInterface({ input: server.stdout });
    lines.once('line', line => {
      lines.close();
      if (/^[1-9]\d*$/.test(line)) ok(line);
      else reject(new Error(`Unexpected server port: ${line}`));
    });
    server.once('error', reject);
    server.once('exit', code => reject(new Error(`Package server exited (${code})`)));
  });
  return `http://127.0.0.1:${port}${prefix}`;
}

(async () => {
  const { positionals, values } = parseArgs({
    allowPositionals: true,
    options: { dist: { type: 'string' }, list: { type: 'boolean' } },
  });
  if (positionals.length > 1) throw new Error('Usage: test-nsh-web.sh [group-or-suite] [--dist <package>] [--list]');
  if (values.list) {
    const entries = positionals.length ? [[positionals[0], suitesFor(positionals[0])]] : groups;
    for (const [name, commands] of entries) console.log(`${name}: ${commands.join(' ')}`);
    return;
  }
  const commands = suitesFor(positionals[0]);
  const env = testEnv(process.env);
  try {
    env.UI_TEST_URL = values.dist ? await servePackage(values.dist) : baseUrl(env.UI_TEST_URL);
    console.log(`Testing ${env.UI_TEST_URL} (${env.NSH_TEST_BROWSER || 'chromium and webkit'})`);
    for (const name of commands) {
      console.log(`> ${name}`);
      suite = spawn(process.execPath, [join(__dirname, `${name}.cjs`)], { cwd: __dirname, env, stdio: 'inherit' });
      const code = await new Promise((ok, reject) => {
        suite.once('error', reject);
        suite.once('exit', code => ok(code ?? 1));
      });
      suite = undefined;
      if (code !== 0) {
        process.exitCode = code;
        break;
      }
    }
  } finally {
    server?.kill();
  }
})().catch(error => {
  console.error(error.message);
  process.exitCode = 1;
});
