import { search } from '../constants/search.ts';

export const ASK_PATH = '/ask';
export const NLWEB_VERSION = '0.55';
const SEARCH_URL = `https://${search.appId}-dsn.algolia.net/1/indexes/${search.index}/query`;
const RESULT_LIMIT = 10;
const MAX_QUERY_LENGTH = 512;
const MAX_BODY_LENGTH = 16384;
const LEVELS = ['lvl0', 'lvl1', 'lvl2', 'lvl3', 'lvl4', 'lvl5', 'lvl6'];
const CORS = {
  'Access-Control-Allow-Origin': '*',
  'Access-Control-Allow-Methods': 'GET, POST, OPTIONS',
  'Access-Control-Allow-Headers': 'Content-Type, Accept',
};

type Hit = { url: string; hierarchy: Record<string, string | null>; description?: string; content?: string | null };
type Question = { text: string; streaming: boolean };
type FailureCode = 'INVALID_QUERY' | 'NO_RESULTS' | 'INTERNAL_ERROR';
type Item = Record<string, string>;

const answerMeta = { response_type: 'answer', response_format: 'conversational_search', version: NLWEB_VERSION };
const failureBody = (code: FailureCode, message: string) => ({ _meta: { response_type: 'failure', version: NLWEB_VERSION }, error: { code, message } });

function respond(status: number, type: string, body: string | null, extra: Record<string, string> = {}) {
  return new Response(body, { status, headers: { 'Content-Type': type, 'Cache-Control': 'no-store', ...CORS, ...extra } });
}

const json = (status: number, body: unknown) => respond(status, 'application/json; charset=utf-8', JSON.stringify(body));

function eventStream(results: Item[], failure?: ReturnType<typeof failureBody>) {
  const event = (name: string, data: unknown) => `event: ${name}\ndata: ${JSON.stringify(data)}\n\n`;
  const meta = failure ? failure._meta : answerMeta;
  const body = [
    event('start', { _meta: { ...meta, streaming: true } }),
    ...results.map((item, index) => event('result', { index, item })),
    ...(failure ? [event('error', failure)] : []),
    event('complete', { _meta: meta }),
  ].join('');
  return respond(200, 'text/event-stream; charset=utf-8', body);
}

async function questionIn(request: Request, url: URL): Promise<Question | string> {
  const acceptsEvents = /(^|,)\s*text\/event-stream/i.test(request.headers.get('Accept') ?? '');
  if (request.method === 'GET') {
    const text = url.searchParams.get('query') ?? url.searchParams.get('q') ?? '';
    const streaming = url.searchParams.get('streaming');
    return { text, streaming: streaming === null ? acceptsEvents : streaming === 'true' };
  }
  const raw = await request.text();
  if (raw.length > MAX_BODY_LENGTH) return `The request body is longer than ${MAX_BODY_LENGTH} characters.`;
  let body: { query?: unknown; prefer?: { streaming?: unknown } };
  try {
    body = JSON.parse(raw);
  } catch {
    return 'The request body is not JSON. Send {"query": {"text": "<question>"}}.';
  }
  const query = body?.query;
  const text = typeof query === 'string' ? query : (query as { text?: unknown } | undefined)?.text;
  if (typeof text !== 'string') return 'The request body has no query.text string. Send {"query": {"text": "<question>"}}.';
  const preferred = body.prefer?.streaming;
  return { text, streaming: typeof preferred === 'boolean' ? preferred : acceptsEvents };
}

function itemFrom(hit: Hit): Item {
  return {
    '@type': 'TechArticle',
    name: LEVELS.map(level => hit.hierarchy[level]).filter(Boolean).join(' > '),
    url: hit.url,
    ...(hit.description && { description: hit.description }),
    ...(hit.content && { text: hit.content }),
  };
}

async function searchDocs(text: string): Promise<Item[]> {
  const response = await fetch(SEARCH_URL, {
    method: 'POST',
    headers: { 'X-Algolia-Application-Id': search.appId, 'X-Algolia-API-Key': search.searchKey },
    body: JSON.stringify({ query: text, hitsPerPage: RESULT_LIMIT, attributesToRetrieve: ['hierarchy', 'url', 'description', 'content'], attributesToHighlight: [], attributesToSnippet: [] }),
  });
  if (!response.ok) throw new Error(`Search answered ${response.status}.`);
  return ((await response.json()) as { hits: Hit[] }).hits.map(itemFrom);
}

export async function ask(request: Request, url: URL): Promise<Response> {
  if (request.method === 'OPTIONS') return respond(204, 'text/plain; charset=utf-8', null);
  if (request.method !== 'GET' && request.method !== 'POST') {
    return respond(405, 'text/plain; charset=utf-8', 'Use POST /ask with a JSON body, or GET /ask?query=<question>.\n', { Allow: 'GET, POST, OPTIONS' });
  }
  const question = await questionIn(request, url);
  if (typeof question === 'string') return json(400, failureBody('INVALID_QUERY', question));
  const text = question.text.trim();
  if (!text) return json(400, failureBody('INVALID_QUERY', 'The query is empty.'));
  if (text.length > MAX_QUERY_LENGTH) return json(400, failureBody('INVALID_QUERY', `The query is longer than ${MAX_QUERY_LENGTH} characters.`));

  let results: Item[];
  try {
    results = await searchDocs(text);
  } catch {
    const failure = failureBody('INTERNAL_ERROR', 'The documentation search is unavailable. Try again later.');
    return question.streaming ? eventStream([], failure) : json(500, failure);
  }
  if (results.length === 0) {
    const failure = failureBody('NO_RESULTS', `No documentation matches "${text}".`);
    return question.streaming ? eventStream([], failure) : json(200, failure);
  }
  return question.streaming ? eventStream(results) : json(200, { _meta: answerMeta, results });
}
