import { redirects } from '../constants/redirects.ts';
import { search } from '../constants/search.ts';
import { site } from '../constants/site.ts';

export const MCP_PATH = '/mcp';
export const SERVER_CARD_PATH = `${MCP_PATH}/server-card`;

const MODERN_VERSION = '2026-07-28';
const LEGACY_VERSIONS = ['2025-11-25', '2025-06-18', '2025-03-26'];
const SUPPORTED_VERSIONS = [MODERN_VERSION, ...LEGACY_VERSIONS];
const PROTOCOL_VERSION_KEY = 'io.modelcontextprotocol/protocolVersion';
const SERVER_INFO_KEY = 'io.modelcontextprotocol/serverInfo';
const PARSE_ERROR = -32700;
const INVALID_REQUEST = -32600;
const METHOD_NOT_FOUND = -32601;
const INVALID_PARAMS = -32602;
const INTERNAL_ERROR = -32603;
const HEADER_MISMATCH = -32020;
const UNSUPPORTED_PROTOCOL_VERSION = -32022;
const MAX_BODY_LENGTH = 16384;
const MAX_QUERY_LENGTH = 512;
const LIST_TTL_MS = 3_600_000;
const SEARCH_URL = `https://${search.appId}-dsn.algolia.net/1/indexes/${search.index}/query`;
const LEVELS = ['lvl0', 'lvl1', 'lvl2', 'lvl3', 'lvl4', 'lvl5', 'lvl6'];
const JSON_TYPE = 'application/json; charset=utf-8';
const ENDPOINT_CORS = {
  'Access-Control-Allow-Origin': '*',
  'Access-Control-Allow-Methods': 'POST, OPTIONS',
  'Access-Control-Allow-Headers': 'Content-Type, Accept, MCP-Protocol-Version, Mcp-Method, Mcp-Name',
};
const CARD_CORS = {
  'Access-Control-Allow-Origin': '*',
  'Access-Control-Allow-Methods': 'GET',
  'Access-Control-Allow-Headers': 'Content-Type, If-None-Match',
  'Access-Control-Expose-Headers': 'ETag',
};

const SERVER = {
  name: 'dev.expo.exact/docs',
  title: 'Exact Docs',
  version: '1.0.0',
  description: 'Search the Exact docs, read a page as Markdown, and get the index of every page.',
};
const INSTRUCTIONS =
  'Answers questions about Exact, the agent-native, all-platform app framework from Expo. Find pages with search_docs, then read one with get_page_markdown. get_site_overview returns llms.txt, which lists every page. Before writing an Exact app, read /start-site for a website or /start for any other app.';
const CAPABILITIES = { tools: {} };
const READ_ONLY = { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false };

type Assets = { fetch(request: Request): Promise<Response> };
type Context = { origin: string; assets: Assets; paths: ReadonlySet<string> };
type Params = Record<string, unknown>;
type Message = { jsonrpc: '2.0'; id?: string | number; method: string; params?: Params };
type Hit = { url: string; hierarchy: Record<string, string | null> };
type Tool = {
  name: string;
  title: string;
  description: string;
  inputSchema: Record<string, unknown>;
  annotations: Record<string, unknown>;
  answer(args: Params, context: Context): Promise<string>;
};

class RpcError extends Error {
  status: number;
  code: number;
  data?: object;
  constructor(status: number, code: number, message: string, data?: object) {
    super(message);
    this.status = status;
    this.code = code;
    this.data = data;
  }
}

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value);

const isMessage = (value: unknown): value is Message =>
  isObject(value) &&
  value.jsonrpc === '2.0' &&
  typeof value.method === 'string' &&
  (value.id === undefined || typeof value.id === 'string' || typeof value.id === 'number') &&
  (value.params === undefined || isObject(value.params));

function parsedJson(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

function decodedHeader(value: string) {
  const encoded = /^=\?base64\?(.*)\?=$/.exec(value)?.[1];
  if (encoded === undefined) return value;
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(Uint8Array.from(atob(encoded), c => c.charCodeAt(0)));
  } catch {
    return null;
  }
}

const serverInfo = (origin: string) => ({ ...SERVER, websiteUrl: `${origin}/agents` });

const serverCard = (origin: string) => ({
  $schema: 'https://static.modelcontextprotocol.io/schemas/v1/server-card.schema.json',
  ...serverInfo(origin),
  repository: { url: 'https://github.com/expo/exact', source: 'github', subfolder: 'docs/site' },
  remotes: [{ type: 'streamable-http', url: `${origin}${MCP_PATH}`, supportedProtocolVersions: SUPPORTED_VERSIONS }],
});

async function searchSections(query: string, limit: number) {
  const response = await fetch(SEARCH_URL, {
    method: 'POST',
    headers: { 'X-Algolia-Application-Id': search.appId, 'X-Algolia-API-Key': search.workerKey },
    body: JSON.stringify({
      query,
      hitsPerPage: limit,
      removeWordsIfNoResults: 'lastWords',
      removeStopWords: ['en'],
      queryLanguages: ['en'],
      analytics: false,
      attributesToRetrieve: ['hierarchy', 'url'],
      attributesToHighlight: [],
      attributesToSnippet: [],
    }),
  }).catch(() => null);
  if (!response?.ok) throw new Error('The documentation search is unavailable. Try again later.');
  return ((await response.json()) as { hits: Hit[] }).hits.map(hit => {
    const url = new URL(hit.url);
    return { title: LEVELS.map(level => hit.hierarchy[level]).filter(Boolean).join(' > '), path: `${url.pathname}${url.hash}`, url: hit.url };
  });
}

async function textAt({ assets, origin }: Context, path: string) {
  const response = await assets.fetch(new Request(new URL(path, origin)));
  if (!response.ok) throw new Error(`${path} answered ${response.status}. Try again later.`);
  return await response.text();
}

function pagePath(given: string, { origin, paths }: Context) {
  const url = (given.startsWith('/') || /^https?:\/\//i.test(given)) && URL.canParse(given, origin) ? new URL(given, origin) : null;
  if (!url || ![origin, site.origin].includes(url.origin)) throw new Error(`path must start with "/", such as /recipes/website, or be a URL of these docs.`);
  const asked = url.pathname.replace(/\/index\.html$/, '/').replace(/\.(html|md)$/, '').replace(/(.)\/+$/, '$1');
  const page = redirects[asked] ?? (asked === '/index' ? '/' : asked);
  if (!paths.has(page)) throw new Error(`No page is at ${asked}. search_docs and get_site_overview give the paths of the pages.`);
  return page;
}

const TOOLS: Tool[] = [
  {
    name: 'search_docs',
    title: 'Search Exact docs',
    description:
      'Searches the Exact docs. Use it first, to find the pages that answer a question. Returns the matching sections as JSON, each with a title, a path and a URL: pass a path to get_page_markdown to read the page. A query that matches no page returns an empty list.',
    inputSchema: {
      type: 'object',
      properties: {
        query: { type: 'string', minLength: 1, maxLength: MAX_QUERY_LENGTH, description: 'What to search for, in a few words, such as "deep link" or "tabs".' },
        limit: { type: 'integer', minimum: 1, maximum: 20, default: 10, description: 'How many sections to return, from 1 to 20. The default is 10.' },
      },
      required: ['query'],
      additionalProperties: false,
    },
    annotations: { title: 'Search Exact docs', ...READ_ONLY },
    async answer({ query, limit = 10 }) {
      if (typeof query !== 'string' || !query.trim()) throw new Error('query must be a non-empty string, such as "deep link".');
      if (query.length > MAX_QUERY_LENGTH) throw new Error(`query must be at most ${MAX_QUERY_LENGTH} characters.`);
      if (typeof limit !== 'number' || !Number.isInteger(limit) || limit < 1 || limit > 20) throw new Error('limit must be a whole number from 1 to 20.');
      return JSON.stringify(await searchSections(query.trim(), limit));
    },
  },
  {
    name: 'get_page_markdown',
    title: 'Get Exact docs page as Markdown',
    description:
      'Returns one page of the Exact docs as Markdown, with its title, description and date of last change in frontmatter. Use it to read a page that search_docs or get_site_overview found.',
    inputSchema: {
      type: 'object',
      properties: {
        path: {
          type: 'string',
          minLength: 1,
          description: 'The page to read: a path that starts with "/", such as /recipes/website, or a URL of these docs. A fragment such as #a-section is ignored.',
        },
      },
      required: ['path'],
      additionalProperties: false,
    },
    annotations: { title: 'Get Exact docs page as Markdown', ...READ_ONLY },
    async answer({ path }, context) {
      if (typeof path !== 'string' || !path) throw new Error('path must be a page path, such as /recipes/website.');
      const page = pagePath(path, context);
      return textAt(context, `${page === '/' ? '/index' : page}.md`);
    },
  },
  {
    name: 'get_site_overview',
    title: 'Get Exact docs overview',
    description:
      'Returns llms.txt: the index of every page of the Exact docs, grouped by section, each with its Markdown URL and a one-line description. Use it to see what the docs cover, or when search_docs finds nothing.',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
    annotations: { title: 'Get Exact docs overview', ...READ_ONLY },
    answer: (_args, context) => textAt(context, '/llms.txt'),
  },
];

const TOOL_LIST = TOOLS.map(({ answer, ...definition }) => definition);

async function callTool(params: Params, context: Context) {
  const tool = TOOLS.find(candidate => candidate.name === params.name);
  if (!tool) throw new RpcError(200, INVALID_PARAMS, `No tool is named ${JSON.stringify(params.name)}. The tools: ${TOOLS.map(({ name }) => name).join(', ')}.`);
  const args = params.arguments ?? {};
  if (!isObject(args)) throw new RpcError(200, INVALID_PARAMS, 'arguments must be an object.');
  try {
    return { content: [{ type: 'text', text: await tool.answer(args, context) }] };
  } catch (error) {
    return { content: [{ type: 'text', text: error instanceof Error ? error.message : String(error) }], isError: true };
  }
}

const unsupportedVersion = (requested: unknown) =>
  new RpcError(400, UNSUPPORTED_PROTOCOL_VERSION, `Unsupported protocol version. This server supports ${SUPPORTED_VERSIONS.join(', ')}.`, { supported: SUPPORTED_VERSIONS, requested });

const unknownMethod = (status: number, method: string) => new RpcError(status, METHOD_NOT_FOUND, `This server does not answer ${method}.`);

async function legacyResult(request: Request, method: string, params: Params, context: Context) {
  const version = request.headers.get('MCP-Protocol-Version');
  if (version !== null && !LEGACY_VERSIONS.includes(version)) throw unsupportedVersion(version);
  if (method === 'initialize') {
    const asked = params.protocolVersion;
    const protocolVersion = typeof asked === 'string' && LEGACY_VERSIONS.includes(asked) ? asked : LEGACY_VERSIONS[0];
    return { protocolVersion, capabilities: CAPABILITIES, serverInfo: serverInfo(context.origin), instructions: INSTRUCTIONS };
  }
  if (method === 'ping') return {};
  if (method === 'tools/list') return { tools: TOOL_LIST };
  if (method === 'tools/call') return callTool(params, context);
  throw unknownMethod(200, method);
}

function headerMismatch(request: Request, method: string, params: Params, version: unknown) {
  const mirrored: [string, unknown][] = [['MCP-Protocol-Version', version], ['Mcp-Method', method]];
  if (method === 'tools/call') mirrored.push(['Mcp-Name', params.name]);
  for (const [name, bodyValue] of mirrored) {
    const sent = request.headers.get(name);
    if (sent === null) return `The ${name} header is missing.`;
    if (decodedHeader(sent) !== bodyValue) return `The ${name} header ${JSON.stringify(sent)} does not match the body's ${JSON.stringify(bodyValue)}.`;
  }
}

async function modernResult(request: Request, method: string, params: Params, version: unknown, context: Context) {
  const mismatch = headerMismatch(request, method, params, version);
  if (mismatch) throw new RpcError(400, HEADER_MISMATCH, mismatch);
  if (version !== MODERN_VERSION) throw unsupportedVersion(version);
  const complete = { resultType: 'complete', _meta: { [SERVER_INFO_KEY]: serverInfo(context.origin) } };
  const cacheable = { ttlMs: LIST_TTL_MS, cacheScope: 'public' };
  if (method === 'server/discover') return { ...complete, ...cacheable, supportedVersions: SUPPORTED_VERSIONS, capabilities: CAPABILITIES, instructions: INSTRUCTIONS };
  if (method === 'tools/list') return { ...complete, ...cacheable, tools: TOOL_LIST };
  if (method === 'tools/call') return { ...complete, ...(await callTool(params, context)) };
  throw unknownMethod(404, method);
}

function reply(status: number, body?: object, headers: Record<string, string> = {}) {
  const type = body ? { 'Content-Type': JSON_TYPE } : {};
  return new Response(body ? JSON.stringify(body) : null, { status, headers: { ...type, 'Cache-Control': 'no-store', ...ENDPOINT_CORS, ...headers } });
}

const errorReply = (id: string | number | null, { status, code, message, data }: RpcError) =>
  reply(status, { jsonrpc: '2.0', id, error: { code, message, ...(data && { data }) } });

export async function serveMcp(request: Request, url: URL, assets: Assets, paths: ReadonlySet<string>): Promise<Response> {
  if (request.method === 'OPTIONS') return reply(204);
  if (request.method !== 'POST') return reply(405, undefined, { Allow: 'POST, OPTIONS' });
  const raw = await request.text();
  if (raw.length > MAX_BODY_LENGTH) return errorReply(null, new RpcError(413, INVALID_REQUEST, `The body is longer than ${MAX_BODY_LENGTH} characters.`));
  const message = parsedJson(raw);
  if (message === undefined) return errorReply(null, new RpcError(400, PARSE_ERROR, 'The body is not JSON. Send one JSON-RPC 2.0 request.'));
  if (!isMessage(message)) {
    return errorReply(null, new RpcError(400, INVALID_REQUEST, 'The body is not a JSON-RPC 2.0 request. Send one object with "jsonrpc": "2.0", an "id", a "method" and its "params".'));
  }
  if (message.id === undefined) return reply(202);
  const params = message.params ?? {};
  const version = isObject(params._meta) ? params._meta[PROTOCOL_VERSION_KEY] : undefined;
  const modern = version !== undefined || request.headers.get('MCP-Protocol-Version') === MODERN_VERSION;
  const context = { origin: url.origin, assets, paths };
  try {
    const result = modern ? await modernResult(request, message.method, params, version, context) : await legacyResult(request, message.method, params, context);
    return reply(200, { jsonrpc: '2.0', id: message.id, result });
  } catch (error) {
    return errorReply(message.id, error instanceof RpcError ? error : new RpcError(500, INTERNAL_ERROR, 'The server could not answer. Try again.'));
  }
}

export function serveServerCard(request: Request, url: URL): Response {
  if (request.method === 'OPTIONS') return new Response(null, { status: 204, headers: CARD_CORS });
  if (request.method !== 'GET' && request.method !== 'HEAD') return new Response(null, { status: 405, headers: { ...CARD_CORS, Allow: 'GET, HEAD, OPTIONS' } });
  const body = request.method === 'HEAD' ? null : `${JSON.stringify(serverCard(url.origin), null, 2)}\n`;
  return new Response(body, { headers: { ...CARD_CORS, 'Content-Type': 'application/mcp-server-card+json', 'Cache-Control': 'public, max-age=3600' } });
}
