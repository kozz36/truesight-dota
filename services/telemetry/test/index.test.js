import assert from "node:assert/strict";
import { test } from "node:test";
import worker, { KEEP_SECONDS, MAX_BODY_BYTES } from "../src/index.js";

const RUN = "0123456789abcdef0123456789abcdef";
const batch = (changes = {}) => ({
  v: 1,
  app: "0.8.0-rc.2",
  os: "linux",
  run: RUN,
  messages: [{ player: { gold: 625 }, items: { slot0: { name: "item_boots" } } }],
  ...changes,
});

function environment({ allowed = true, all = true, full = false } = {}) {
  const stored = [];
  return {
    stored,
    PER_CLIENT: { limit: async () => ({ success: allowed }) },
    OVERALL: { limit: async () => ({ success: all }) },
    BATCHES: {
      put: async (key, value, options) => {
        if (full) throw new Error("quota");
        stored.push({ key, value, options });
      },
    },
  };
}

async function send(body, env = environment(), { method = "POST", path = "/v1/gsi" } = {}) {
  const init = { method, headers: { "CF-Connecting-IP": "203.0.113.9" } };
  if (method === "POST") init.body = typeof body === "string" ? body : JSON.stringify(body);
  const response = await worker.fetch(new Request(`https://example.com${path}`, init), env);
  return { status: response.status, stored: env.stored };
}

test("a batch is stored for 30 days without the address of the sender", async () => {
  const { status, stored } = await send(batch());
  assert.equal(status, 204);
  assert.equal(stored.length, 1);
  assert.match(stored[0].key, new RegExp(`^gsi/\\d{4}-\\d\\d-\\d\\d/${RUN}/[0-9a-f-]{36}$`));
  assert.deepEqual(JSON.parse(stored[0].value), batch());
  assert.deepEqual(stored[0].options, { expirationTtl: KEEP_SECONDS });
  assert.equal(KEEP_SECONDS, 2592000);
  assert.ok(!JSON.stringify(stored).includes("203.0.113.9"));
});

test("identities are refused", async () => {
  const messages = [
    { player: { steamid: "1" } },
    { player: { accountid: 5 } },
    { player_steamid: "39734273" },
    { owner_account_id: 5 },
    { player_name: "x" },
    { 'a "quoted" steamid': 1 },
    { deep: [{ x: "76561198000000001" }] },
    { deep: { note: "by 76561198000000001!" } },
  ];
  for (const message of messages) {
    const { status, stored } = await send(batch({ messages: [message] }));
    assert.equal(status, 422, JSON.stringify(message));
    assert.equal(stored.length, 0);
  }
  const escaped = JSON.stringify(batch()).replace('"gold"', '"steam\\u0069d"');
  assert.equal((await send(escaped)).status, 422);
});

test("anything that is not a batch is refused", async () => {
  const bad = [
    "",
    "{",
    "null",
    "[]",
    batch({ v: 2 }),
    batch({ extra: 1 }),
    batch({ run: "x" }),
    batch({ os: "a b" }),
    batch({ messages: [] }),
    batch({ messages: ["text"] }),
    batch({ messages: Array(201).fill({}) }),
  ];
  for (const body of bad) {
    const { status, stored } = await send(body);
    assert.equal(status, 400, JSON.stringify(body));
    assert.equal(stored.length, 0);
  }
});

test("long repetitive texts are checked quickly", async () => {
  for (const part of ["persona", '\\"', "7656119", '"steamid']) {
    const text = part.repeat(Math.floor(120000 / part.length));
    const start = performance.now();
    const { status } = await send(batch({ messages: [{ text }] }));
    assert.equal(status, 204, part);
    assert.ok(performance.now() - start < 500, part);
  }
});

test("deep nesting is refused instead of failing", async () => {
  const deep = "[".repeat(100000) + "]".repeat(100000);
  const body = JSON.stringify(batch({ messages: [{ x: 0 }] })).replace("0}]", `${deep}}]`);
  assert.equal((await send(body)).status, 400);
});

test("large bodies are cut off", async () => {
  const large = batch({ messages: [{ text: "a".repeat(MAX_BODY_BYTES) }] });
  assert.equal((await send(large)).status, 413);
});

test("limits, quota, method and path", async () => {
  assert.equal((await send(batch(), environment({ allowed: false }))).status, 429);
  assert.equal((await send(batch(), environment({ all: false }))).status, 429);
  assert.equal((await send(batch(), environment({ full: true }))).status, 503);
  assert.equal((await send(batch(), environment(), { method: "GET" })).status, 405);
  assert.equal((await send(batch(), environment(), { path: "/" })).status, 404);
});
