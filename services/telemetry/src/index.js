// Receives the test data that users of TrueSight Dota agreed to send, and forgets it after 30 days.
// There is no way to read the data back over HTTP; see README.md.

export const MAX_BODY_BYTES = 256 * 1024;
export const KEEP_SECONDS = 30 * 24 * 60 * 60;
const MAX_MESSAGES = 200;

// The app removes identities before sending. This refuses data from an app that failed to.
const IDENTITY_KEY = /steam_?id|account_?id|player_?name|persona/i;
const STEAM_ID = /(?<!\d)7656119\d{10}(?!\d)/;

const reply = (status) => new Response(null, { status, headers: { "Cache-Control": "no-store" } });

/** The body as text, or `null` as soon as it is larger than allowed. */
async function readBounded(request) {
  if (!request.body) return "";
  const decoder = new TextDecoder();
  let text = "";
  let size = 0;
  for await (const chunk of request.body) {
    size += chunk.byteLength;
    if (size > MAX_BODY_BYTES) return null;
    text += decoder.decode(chunk, { stream: true });
  }
  return text + decoder.decode();
}

const isShort = (value) => typeof value === "string" && /^[\w.+-]{1,40}$/.test(value);
const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

/** Whether `batch` is what version 1 of the app sends, and nothing else. */
export function isBatch(batch) {
  return (
    isObject(batch) &&
    Object.keys(batch).sort().join() === "app,messages,os,run,v" &&
    batch.v === 1 &&
    isShort(batch.app) &&
    isShort(batch.os) &&
    typeof batch.run === "string" &&
    /^[0-9a-f]{32}$/.test(batch.run) &&
    Array.isArray(batch.messages) &&
    batch.messages.length > 0 &&
    batch.messages.length <= MAX_MESSAGES &&
    batch.messages.every(isObject)
  );
}

export default {
  async fetch(request, env) {
    if (new URL(request.url).pathname !== "/v1/gsi") return reply(404);
    if (request.method !== "POST") return reply(405);

    const client = request.headers.get("CF-Connecting-IP") ?? "unknown";
    if (!(await env.PER_CLIENT.limit({ key: client })).success) return reply(429);
    if (!(await env.OVERALL.limit({ key: "all" })).success) return reply(429);

    const text = await readBounded(request);
    if (text === null) return reply(413);
    let clean;
    let identified = false;
    let run;
    try {
      const batch = JSON.parse(text);
      if (!isBatch(batch)) return reply(400);
      // Checked on the parsed data, so escapes cannot hide anything.
      clean = JSON.stringify(batch, (key, value) => {
        identified ||= IDENTITY_KEY.test(key);
        return value;
      });
      run = batch.run;
    } catch {
      // Not JSON, or nested too deeply to write it again.
      return reply(400);
    }
    if (identified || STEAM_ID.test(clean)) return reply(422);

    const day = new Date().toISOString().slice(0, 10);
    try {
      await env.BATCHES.put(`gsi/${day}/${run}/${crypto.randomUUID()}`, clean, {
        expirationTtl: KEEP_SECONDS,
      });
    } catch {
      // Usually the daily write quota. The app waits before it tries again.
      return reply(503);
    }
    return reply(204);
  },
};
