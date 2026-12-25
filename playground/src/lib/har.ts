// Reads a recording for display. The scanner reads the file on its own, so nothing here can
// change what matches.

/** What the list shows about a request. */
export interface Summary {
  index: number;
  method: string;
  url: string;
  status: number;
  type: string;
  time: number;
}

/** A place that patterns search, with its bytes as the scanner counts them. */
export interface Place {
  /** As `target` in a report. */
  target: string;
  label: string;
  bytes: Uint8Array;
}

export interface Section {
  title: string;
  places: Place[];
}

type Json = Record<string, unknown>;

const encoder = new TextEncoder();

const isObject = (value: unknown): value is Json =>
  typeof value === "object" && value !== null && !Array.isArray(value);
const object = (value: unknown): Json => (isObject(value) ? value : {});
const objects = (value: unknown): Json[] => (Array.isArray(value) ? value.map(object) : []);
const string = (value: unknown): string => (typeof value === "string" ? value : "");
const number = (value: unknown): number => (typeof value === "number" ? value : 0);

/** The entries of a HAR file. Throws if it is not one. */
export function parseEntries(bytes: ArrayBuffer): Json[] {
  let har: unknown;
  try {
    har = JSON.parse(new TextDecoder().decode(bytes));
  } catch (error) {
    throw new Error(`This is not a HAR file: ${(error as Error).message}`);
  }
  const { entries } = object(object(har).log);
  if (!Array.isArray(entries)) throw new Error("This is not a HAR file: it has no `log.entries`.");
  return entries.map(object);
}

export function summarize(entry: Json, index: number): Summary {
  const request = object(entry.request);
  const response = object(entry.response);
  return {
    index,
    method: string(request.method),
    url: string(request.url),
    status: number(response.status),
    type: string(object(response.content).mimeType).split(";")[0]!.trim(),
    time: number(entry.time),
  };
}

function fromBase64(text: string): Uint8Array | undefined {
  try {
    const plain = text.replace(/\s/g, "").replaceAll("-", "+").replaceAll("_", "/");
    return Uint8Array.from(atob(plain), (char) => char.charCodeAt(0));
  } catch {
    return undefined;
  }
}

/** See "Bodies and decoding" in docs/spec.md. */
function responseBody(content: Json): Uint8Array | undefined {
  if (typeof content.text !== "string") return undefined;
  if (string(content.encoding).toLowerCase() !== "base64") return encoder.encode(content.text);
  const bytes = fromBase64(content.text);
  const charset = /;\s*charset\s*=\s*"?([^";\s]+)/i.exec(string(content.mimeType))?.[1];
  if (!bytes || !charset) return bytes;
  try {
    const decoder = new TextDecoder(charset, { ignoreBOM: true });
    return decoder.encoding === "utf-8" ? bytes : encoder.encode(decoder.decode(bytes));
  } catch {
    return bytes;
  }
}

const formEncode = (text: string): string =>
  encodeURIComponent(text)
    .replace(/[!'()~]/g, (char) => `%${char.charCodeAt(0).toString(16).toUpperCase()}`)
    .replaceAll("%20", "+");

function requestBody(postData: Json): Uint8Array | undefined {
  if (typeof postData.text === "string") return encoder.encode(postData.text);
  if (!Array.isArray(postData.params)) return undefined;
  const pairs = objects(postData.params).map(
    ({ name, value }) => `${formEncode(string(name))}=${formEncode(string(value))}`,
  );
  return encoder.encode(pairs.join("&"));
}

function named(list: unknown, target: string, separator: string): Place[] {
  return objects(list).map(({ name, value }, index) => ({
    target: `${target}[${index}]`,
    label: "",
    bytes: encoder.encode(`${string(name)}${separator}${string(value)}`),
  }));
}

const body = (target: string, bytes: Uint8Array | undefined): Place[] =>
  bytes?.length ? [{ target, label: "", bytes }] : [];

/** What a pattern without `in` searches, and so what the request view always shows. */
export function sections(entry: Json): Section[] {
  const request = object(entry.request);
  const response = object(entry.response);
  const messages = objects(entry._webSocketMessages).map((message, index) => {
    const data = string(message.data);
    return {
      target: `_webSocketMessages[${index}].data`,
      label: string(message.type),
      bytes: (message.opcode === 2 && fromBase64(data)) || encoder.encode(data),
    };
  });
  const url = { target: "request.url", label: "", bytes: encoder.encode(string(request.url)) };
  return [
    { title: "URL", places: [url] },
    { title: "Request headers", places: named(request.headers, "request.headers", ": ") },
    { title: "Request body", places: body("request.body", requestBody(object(request.postData))) },
    { title: "Response headers", places: named(response.headers, "response.headers", ": ") },
    {
      title: "Response body",
      places: body("response.body", responseBody(object(response.content))),
    },
    { title: "WebSocket messages", places: messages },
  ].filter(({ places }) => places.length > 0);
}

/** A place that is not in `sections`, such as `response.content.mimeType`, if its text is known. */
export function otherPlace(entry: Json, target: string): Place | undefined {
  const place = (text: string): Place => ({ target, label: target, bytes: encoder.encode(text) });
  const item = /^(.*)\[(\d+)\]$/.exec(target);
  if (item) {
    const list = lookup(entry, item[1]!);
    const { name, value } = object(Array.isArray(list) ? list[Number(item[2])] : undefined);
    return typeof name === "string" ? place(`${name}=${string(value)}`) : undefined;
  }
  const found = lookup(entry, target);
  if (typeof found === "string") return place(found);
  const part = /^(.*)\.(\w+)$/.exec(target);
  const url = part && lookup(entry, part[1]!);
  const text = typeof url === "string" ? urlPart(url, part![2]!) : undefined;
  return text === undefined ? undefined : place(text);
}

function lookup(entry: Json, path: string): unknown {
  let value: unknown = entry;
  for (const [, name, index] of path.matchAll(/([^.[\]]+)|\[(\d+)\]/g)) {
    if (index !== undefined) value = Array.isArray(value) ? value[Number(index)] : undefined;
    else value = isObject(value) && Object.hasOwn(value, name!) ? value[name!] : undefined;
  }
  return value;
}

function urlPart(url: string, name: string): string | undefined {
  const parts =
    /^[^:/?#]+:\/\/(?:[^/?#]*@)?([^/?#:]*|\[[^\]]*\])(?::\d*)?([^?#]*)(?:\?([^#]*))?(?:#(.*))?$/s;
  const [, host, path, query, fragment] = parts.exec(url) ?? [];
  if (host === undefined) return undefined;
  if (name === "host") return host.toLowerCase().replace(/\.$/, "");
  if (name === "path") return path;
  if (name === "query") return query;
  if (name === "fragment") return fragment;
  return undefined;
}

/**
 * Where to show a match: in one of `places`, or nowhere if it is in another place. A lookup such
 * as `request.headers["cookie"]` reports the value alone, and the list shows it after its name.
 */
export function locate(
  places: Place[],
  { target, offset }: { target: string; offset: number },
): { place: Place; offset: number } | undefined {
  const place = places.find((place) => place.target === target);
  if (place) return { place, offset };
  const item = /^((?:request|response)\.headers\[\d+\])\.value$/.exec(target)?.[1];
  const header = item && places.find((place) => place.target === item);
  if (!header) return undefined;
  const colon = header.bytes.findIndex(
    (byte, at) => byte === 0x3a && header.bytes[at + 1] === 0x20,
  );
  return { place: header, offset: offset + colon + 2 };
}
