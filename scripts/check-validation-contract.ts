#!/usr/bin/env node
// Keeps the public JSON Schema, its TypeSpec peer and the route bindings coherent.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

type Schema = {
  contractVersion: string;
  routeAuthority: string;
  visibility: string;
  $defs: Record<string, { $id: string; oneOf?: { $ref: string }[] }>;
};
type Bindings = {
  contractVersion: string;
  routeAuthority: string;
  bindings: Record<string, string>[];
};

const PUBLIC_NAMES = ['PageQuery', 'ProblemDetails', 'RequestMeta'];
const PUBLIC_UNION = 'PublicValidationContract';
const PRIVATE_NAMES = ['TrustedActor', 'ServerRequestContext', 'InternalCommand'];

const read = (path: string): string => readFileSync(resolve(import.meta.dirname, '../validation', path), 'utf8');
const schema: Schema = JSON.parse(read('public-contracts.v1.json'));
const typespec = read('typespec/validation.tsp');
const bindings: Bindings = JSON.parse(read('route-bindings.v1.json'));

assert.equal(schema.contractVersion, 'ores.validation.v1');
assert.equal(schema.visibility, 'public');
assert.deepEqual(Object.keys(schema.$defs).sort(), [...PUBLIC_NAMES, PUBLIC_UNION].sort());
assert.equal(bindings.contractVersion, schema.contractVersion);
assert.ok(schema.routeAuthority, 'the schema names no routeAuthority');
assert.equal(bindings.routeAuthority, schema.routeAuthority);

for (const name of PUBLIC_NAMES) {
  assert.ok(typespec.includes(`model ${name}`), `missing TypeSpec peer model: ${name}`);
  assert.equal(schema.$defs[name]!.$id, name);
}
assert.ok(typespec.includes(`union ${PUBLIC_UNION}`), 'aggregate must be emitted, not ignored as an alias');
const union = schema.$defs[PUBLIC_UNION]!;
assert.equal(union.$id, PUBLIC_UNION);
assert.deepEqual(union.oneOf?.map((item) => item.$ref).sort(), PUBLIC_NAMES);

const serialized = JSON.stringify(schema);
for (const name of PRIVATE_NAMES) {
  assert.ok(!serialized.includes(name) && !typespec.includes(name), `private model leaked: ${name}`);
}

assert.ok(Array.isArray(bindings.bindings), 'bindings must be an array');
for (const binding of bindings.bindings) {
  assert.ok(binding.operationId?.trim(), 'a route binding has no operationId');
  for (const field of ['requestSchema', 'responseSchema', 'errorSchema']) {
    if (field in binding) {
      assert.ok(PUBLIC_NAMES.includes(binding[field]!), `${binding.operationId}.${field} is not a public model`);
    }
  }
}
console.log('public validation authorities and route bindings are coherent');
