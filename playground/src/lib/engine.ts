// Calls the workers.

import wasmUrl from "../../../crates/hark-wasm/pkg/hark_bg.wasm?url";
import type { Call, Kind, Reply, Requests } from "./protocol.ts";
// Inline, because such a worker keeps to the content security policy of the page. One from a
// file of its own would not.
import HarkWorker from "./worker.ts?worker&inline";

interface Waiting {
  resolve: (answer: never) => void;
  reject: (error: Error) => void;
}

/** What a call ends with if `stop` was called. */
export class Stopped extends Error {}

/** One worker, which does one thing at a time. */
class Channel {
  #module: Promise<WebAssembly.Module>;
  #worker: Promise<Worker> | undefined;
  #waiting = new Map<number, Waiting>();
  #last = 0;

  constructor(module: Promise<WebAssembly.Module>) {
    this.#module = module;
  }

  async call<K extends Kind>(kind: K, ask: Requests[K]["ask"]): Promise<Requests[K]["answer"]> {
    const id = (this.#last += 1);
    const answer = new Promise<Requests[K]["answer"]>((resolve, reject) => {
      this.#waiting.set(id, { resolve, reject });
    });
    this.#start().then(
      (worker) => {
        if (this.#waiting.has(id)) worker.postMessage({ id, kind, ask } as Call);
      },
      (error: Error) => this.#end(error),
    );
    return answer;
  }

  /** Ends everything that runs or waits. The next call gets a new worker. */
  stop(): void {
    this.#worker?.then(
      (worker) => worker.terminate(),
      () => {},
    );
    this.#end(new Stopped());
  }

  #end(error: Error): void {
    this.#worker = undefined;
    for (const { reject } of this.#waiting.values()) reject(error);
    this.#waiting.clear();
  }

  #start(): Promise<Worker> {
    this.#worker ??= this.#module.then((module) => {
      const worker = new HarkWorker();
      worker.onmessage = ({ data }: MessageEvent<Reply>) => {
        const waiting = this.#waiting.get(data.id);
        this.#waiting.delete(data.id);
        if ("error" in data) waiting?.reject(new Error(data.error));
        else waiting?.resolve(data.answer as never);
      };
      worker.onerror = (event) => {
        worker.terminate();
        this.#end(new Error(event.message || "HARK stopped unexpectedly."));
      };
      worker.postMessage(module);
      return worker;
    });
    return this.#worker;
  }
}

const load = async () => WebAssembly.compileStreaming(fetch(wasmUrl));

/** `tools` answers quickly, and `scanner` can be stopped without losing what `tools` knows. */
export function startEngine() {
  const module = load();
  return { loaded: module, tools: new Channel(module), scanner: new Channel(module) };
}
