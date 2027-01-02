#!/usr/bin/env node
// Generates the typed route clients from route-maps/zed-api.route-map.json.
//
//   node scripts/generate-zed-api-routes.ts [--check]
//
// The generator (HTTP / TCP / WebSocket call frames) is `scripts/generate-routes.py`
// of github.com/oresoftware/api-docs, so running this still needs python3. It looks
// for that checkout at $ZED_API_DOCS, then at the usual local codes paths.
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';

function fail(message: string): never {
  console.error(message);
  process.exit(1);
}

const { values } = parseArgs({ options: { check: { type: 'boolean', default: false } } });
const root = resolve(import.meta.dirname, '..');
const map = join(root, 'route-maps', 'zed-api.route-map.json');
if (!existsSync(map)) fail(`missing route map: ${map}`);

const codes = join(homedir(), 'codes');
const generator = [process.env.ZED_API_DOCS, join(codes, 'ores', 'api-docs'), join(codes, 'oresoftware', 'api-docs')]
  .filter((path) => typeof path === 'string')
  .filter(Boolean)
  .map((path) => join(path, 'scripts', 'generate-routes.py'))
  .find((path) => existsSync(path));
if (!generator) fail('oresoftware/api-docs not found; set ZED_API_DOCS to that checkout');

const args = [generator, '--map', map, '--out', join(root, 'generated'), ...(values.check ? ['--check'] : [])];
const result = spawnSync('python3', args, { stdio: 'inherit' });
if (result.error) fail(`cannot run python3: ${result.error.message}`);
process.exitCode = result.status ?? 1;
