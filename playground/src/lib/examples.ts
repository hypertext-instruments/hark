// The examples are those of the book, whose tests check them.

import attacks from "../../../book/src/cookbook/attacks.md?raw";
import errors from "../../../book/src/cookbook/errors.md?raw";
import headers from "../../../book/src/cookbook/headers.md?raw";
import malicious from "../../../book/src/cookbook/malicious.md?raw";
import secrets from "../../../book/src/cookbook/secrets.md?raw";
import speed from "../../../book/src/cookbook/speed.md?raw";
import cookbookHar from "../../../book/src/examples/cookbook.har?url&no-inline";
import first from "../../../book/src/examples/first.hark?raw";
import shopHar from "../../../book/src/examples/shop.har?url&no-inline";
import token from "../../../book/src/examples/token.hark?raw";
import { recipes } from "./cookbook.ts";

export const RECORDINGS = {
  shop: { name: "shop.har", url: shopHar },
  cookbook: { name: "cookbook.har", url: cookbookHar },
};

export type RecordingId = keyof typeof RECORDINGS;

export const isRecordingId = (id: string | undefined): id is RecordingId =>
  id !== undefined && Object.hasOwn(RECORDINGS, id);

export interface Example {
  title: string;
  group: string;
  rules: string;
  recording: RecordingId;
}

const cookbook = (title: string, page: string): Example => ({
  title,
  group: "Cookbook",
  rules: recipes(page),
  recording: "cookbook",
});

export const EXAMPLES: Example[] = [
  { title: "Token in a URL", group: "First steps", rules: token, recording: "shop" },
  { title: "Server error", group: "First steps", rules: first, recording: "shop" },
  cookbook("Secrets and private data", secrets),
  cookbook("Cookies and headers", headers),
  cookbook("Attacks", attacks),
  cookbook("Malicious pages", malicious),
  cookbook("Slow pages", speed),
  cookbook("Errors", errors),
];
