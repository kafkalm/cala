// Keep Pi's settings, extensions and sessions; replace only its model connection.
import {existsSync, realpathSync, readFileSync} from 'node:fs';
import {delimiter, dirname, join} from 'node:path';
import {pathToFileURL} from 'node:url';
const binary = process.argv[2];
const executable = binary.includes('/') ? binary : (process.env.PATH ?? '').split(delimiter).map(p => join(p, binary)).find(existsSync);
if (!executable) throw new Error('Install @openma/pi-acp to use Pi');
const adapter = await import(pathToFileURL(join(dirname(realpathSync(executable)), 'index.js')).href);
const settings = adapter.resolveSettings([]);
await adapter.loadPiHost({explicit: settings.piPackageDir});
const dir = process.env.CALA_PI_GATEWAY_DIR;
const runtime = await adapter.piSdk.ModelRuntime.create({authPath:join(dir, 'auth.json'), modelsPath:join(dir, 'models.json')});
const connection = JSON.parse(readFileSync(join(dir, 'models.json'), 'utf8')).providers.cala;
connection.models = connection.models.map(model => {
  const builtin = runtime.getModel('openai-codex', model.id);
  const metadata = {};
  for (const key of ['contextWindow', 'maxTokens', 'compat', 'inputLimits']) {
    if (builtin?.[key] !== undefined) metadata[key] = builtin[key];
  }
  return {...runtime.getModel('cala', model.id), ...metadata, ...model};
});
runtime.registerProvider('cala', connection);
await runtime.getAvailable('cala');
const server = adapter.serve({settings});
server.agent.modelRuntime = () => Promise.resolve(runtime);
await server.closed;
