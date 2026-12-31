// Run the guide's app tests through the same two commands an author uses.
import { expect, test } from 'bun:test';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { webPublisher } from '../../../../web/tests/support/browser.mjs';

const guide = name => readFileSync(join(import.meta.dir, '../../../../docs/site/pages', name + '.md'), 'utf8');
function block(heading, kind, page = 'typescript', index = 1) {
  const section = guide(page).split('\n### ' + heading + '\n')[1].split('\n### ')[0];
  return section.split('```' + kind + '\n')[index].split('```\n')[0];
}
const address = 'happy-animal-123.convex.cloud';
const answer = `answer socket "wss://${address}/" with convex`;
const api = `import { anyApi, type FunctionReference as F } from "convex/server"
type Tokens = { accessToken: string; refreshToken: string }
export const api = anyApi as unknown as {
  messages: {
    list: F<"query", "public", { channel: string }, string[]>
    send: F<"mutation", "public", { channel: string }, null>
  }
  files: {
    generateUploadUrl: F<"mutation", "public", {}, string>
    save: F<"mutation", "public", { storageId: string }, null>
  }
  auth: {
    signInWithUsernamePassword: F<"mutation", "public", { username: string; password: string },
      { status: "complete"; tokens: Tokens } | { status: "error"; userError: { error: string } }>
    refreshSession: F<"mutation", "public", { refreshToken: string }, { kind: "rotated"; tokens: Tokens } | { kind: "noSession" }>
    signOut: F<"mutation", "public", { refreshToken: string }, null>
  }
}
`;

// `refusal` is what a test that must fail reports.
function run(heading, sources, cases, files = {}, { hosts = [[], ['web']], refusal } = {}) {
  const app = mkdtempSync(join(tmpdir(), 'exact-stand-in-'));
  try {
    const manifest = JSON.parse(block('Use Convex', 'json'));
    if (sources) manifest.dataActor.sources = sources;
    mkdirSync(join(app, 'convex/_generated'), { recursive: true });
    cpSync(join(process.env.SDK_MATRIX, 'node_modules/convex'), join(app, 'node_modules/convex'), { recursive: true });
    const contents = {
      'app.json': JSON.stringify(manifest), 'convex/_generated/api.ts': api,
      'app.contract': block(heading, 'contract app.contract'), 'app.ts': block(heading, 'ts app.ts'),
      'app.test.contract': cases, ...files,
    };
    for (const [path, content] of Object.entries(contents)) writeFileSync(join(app, path), content);
    for (const args of hosts) {
      const result = Bun.spawnSync([webPublisher(process.env.EXACT_BIN), 'test', ...args], {
        cwd: app, env: { ...process.env, CONVEX_URL: 'https://' + address },
      });
      const report = result.stdout.toString() + result.stderr.toString();
      expect(result.exitCode, report).toBe(refusal ? 1 : 0);
      if (refusal) expect(report).toContain(refusal);
    }
  } finally {
    rmSync(app, { recursive: true, force: true });
  }
}

test('a second writer, refused writes and drops on either side of a commit', () => {
  const cases = block('Test a Convex deployment', 'contract-test', 'testing');
  run('Use Convex', null, cases + `
test "The request never arrived":
  ${answer} {
    "queries":{"messages:list":{"table":"messages","field":"body"}},
    "mutations":{"messages:send":{"insert":"messages","set":{"body":"Again"}}},
    "dropBefore":"messages:send"
  }
  tap "send"
  expect state sent == none
  clock +3000
  expect state sent == "ok"
  expect state list == ["Again"]
  reload
  expect state list == ["Again"]
  expect state sent == none
`);
});

test('the deployment expires a token and accepts the replacement', () => {
  const token = n => 'e30.' + Buffer.from(JSON.stringify({ iat: 1000, exp: 1060, n })).toString('base64url') + '.fixture';
  const tokens = n => ({ accessToken: token(n), refreshToken: 'refresh' + n });
  const config = {
    tokens: { [token(1)]: 'one', [token(2)]: 'one' },
    queries: { 'messages:list': { table: 'messages', field: 'body', private: true } },
    mutations: {
      'auth:signInWithUsernamePassword': { result: { status: 'complete', tokens: tokens(1) } },
      'auth:refreshSession': { args: { refreshToken: 'refresh1' }, result: { kind: 'rotated', tokens: tokens(2) } },
      'messages:send': { insert: 'messages' },
    },
  };
  run('Sign in to Convex', ['messages', 'connection', 'account', 'resume', 'signIn', 'signOut'], `
test "Refresh an expired token":
  ${answer} ${JSON.stringify(config)}
  tap "enter"
  expect state account.signedIn == true
  ${answer} {"mutation":"messages:send","identity":"one","args":{"channel":"general","body":"Mine"}}
  expect state list == ["Mine"]
  ${answer} {"expire":"${token(1)}"}
  clock +3000
  ${answer} {"mutation":"messages:send","identity":"two","args":{"channel":"general","body":"Hidden"}}
  ${answer} {"mutation":"messages:send","identity":"one","args":{"channel":"general","body":"New"}}
  expect state account.signedIn == true
  expect state list == ["Mine","New"]
`);
});

test('a picked file arrives byte for byte and its storage ID goes to the mutation', () => {
  const cases = block('Test a Convex deployment', 'contract-test', 'testing', 2);
  run('Send a file to Convex', ['attach', 'sent'], cases, { 'photo.png': Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=', 'base64') });
});

test('two clients with the same request number see the commit while the writer reconnects', () => {
  const sources = ['messages', 'mirror', 'send', 'other'];
  const app = block('Use Convex', 'ts app.ts').replace('export const { connection } = client', `
const second = convex(import.meta.env.CONVEX_URL)
export const mirror = (channel: string) => second.live(api.messages.list, { channel })
export async function other(channel: string) {
  await second.mutation(api.messages.send, { channel })
  return "ok"
}`);
  run('Use Convex', sources, `
test "Each client writes once":
  ${answer} {
    "queries":{"messages:list":{"table":"messages","field":"channel"}},
    "mutations":{"messages:send":{"insert":"messages"}},
    "dropAfter":"messages:send"
  }
  tap "first"
  expect state left == []
  expect state right == ["general"]
  tap "second"
  expect state right == ["general","general"]
  clock +3000
  expect state left == ["general","general"]
  expect state right == ["general","general"]
  expect state first == "ok"
  expect state second == "ok"
`, {
    'app.ts': app,
    'app.contract': `component App:
  resource left = messages("general") as shape string[] else empty()
  resource right = mirror("general") as shape string[] else empty()
  mutation first as shape string
  mutation second as shape string
  action one:
    send first = send("general")
  action two:
    send second = other("general")
  view:
    column:
      text left.length
      text right.length
      button "First" press=one testId="first"
      button "Second" press=two testId="second"
`,
  });
});

const sending = body => block('Use Convex', 'ts app.ts').replace(/export async function send[\s\S]*?\n}/, `export async function send(channel: string) {
${body}
}`);

test('a browser step waits for what the app does after another client writes', () => {
  // Only the page has `crypto.subtle`, which takes longer than the two frames that deliver a reply.
  run('Use Convex', null, `
test "Answer the first message":
  ${answer} {
    "queries":{"messages:list":{"table":"messages","field":"channel"}},
    "mutations":{"messages:send":{"insert":"messages"}}
  }
  tap "send"
  expect state sent == none
  ${answer} {"mutation":"messages:send","args":{"channel":"general"}}
  expect state sent == "ok"
  expect state list == ["general","general"]
`, {
    'app.ts': sending(`  const live = client.live(api.messages.list, { channel }) as AsyncIterator<string[]>
  while ((await live.next()).value.length === 0);
  void live.return?.()
  const key = await crypto.subtle.importKey("raw", new Uint8Array(8), "PBKDF2", false, ["deriveBits"])
  await crypto.subtle.deriveBits({ name: "PBKDF2", hash: "SHA-512", salt: new Uint8Array(8), iterations: 1000000 }, key, 256)
  await client.mutation(api.messages.send, { channel })
  return "ok"`),
  }, { hosts: [['web']] });
});

test('a binary frame is refused by name', () => {
  run('Use Convex', null, `
test "Send bytes":
  ${answer} {"queries":{"messages:list":{"table":"messages"}}}
  tap "send"
`, {
    'app.ts': sending(`  const socket = new WebSocket("wss://${address}/")
  socket.onopen = () => socket.send(new Uint8Array([1]))
  return channel`),
  }, { refusal: 'Convex expects a text frame' });
});
