// Puts rules into the part of an address after `#`, which browsers do not send to servers.

export interface Shared {
  rules: string;
  /** The example recording to open. A recording of the user's own is never in a link. */
  recording?: string;
}

/** A link can come from anyone, so what it unpacks to has a limit. */
const MAX_RULES = 1_000_000;

async function pipe(bytes: Uint8Array<ArrayBuffer>, through: GenericTransformStream) {
  const output: Uint8Array[] = [];
  let size = 0;
  const stream: ReadableStream<Uint8Array> = new Blob([bytes]).stream().pipeThrough(through);
  const reader = stream.getReader();
  for (let part = await reader.read(); !part.done; part = await reader.read()) {
    size += part.value.length;
    if (size > MAX_RULES) {
      await reader.cancel();
      throw new Error("The rules in this link are too long.");
    }
    output.push(part.value);
  }
  return new Uint8Array(await new Blob(output as BlobPart[]).arrayBuffer());
}

export async function encodeLink({ rules, recording }: Shared): Promise<string> {
  const bytes = new TextEncoder().encode(rules);
  if (bytes.length > MAX_RULES) throw new Error("The rules are too long for a link.");
  const packed = await pipe(bytes, new CompressionStream("deflate-raw"));
  let binary = "";
  for (const byte of packed) binary += String.fromCharCode(byte);
  const text = btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
  return `#rules=${text}${recording ? `&recording=${encodeURIComponent(recording)}` : ""}`;
}

/** What a link holds, or nothing if it is not one of `encodeLink`. Throws if it is damaged. */
export async function decodeLink(hash: string): Promise<Shared | undefined> {
  const fields = new URLSearchParams(hash.replace(/^#/, ""));
  const packed = fields.get("rules");
  if (!packed) return undefined;
  const binary = atob(packed.replaceAll("-", "+").replaceAll("_", "/"));
  const bytes = Uint8Array.from(binary, (char) => char.charCodeAt(0));
  const plain = await pipe(bytes, new DecompressionStream("deflate-raw"));
  const recording = fields.get("recording") ?? undefined;
  return { rules: new TextDecoder().decode(plain), ...(recording && { recording }) };
}
