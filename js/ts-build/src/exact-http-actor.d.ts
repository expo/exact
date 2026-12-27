declare module "exact:http" {
  /** The actor returns a promise. A one-shot mutation outside the actor returns synchronously. */
  export function fetch(url: string, options: RequestOptions): Promise<Response> | Response;
  /**
   * The bytes of the pending `exactBodyFrom` that have gone out, for another source of the
   * actor to read. `undefined` while the actor sends no file.
   */
  export function uploadProgress(): { readonly loaded: number; readonly total: number } | undefined;
}

declare module "exact:fetch" {
  import type { RequestOptions, Response } from "exact:http"
  interface Body extends AsyncIterable<Uint8Array> {
    getReader(): {
      read(): Promise<IteratorResult<Uint8Array, undefined>>
      cancel(reason?: unknown): Promise<void>
    }
    cancel(reason?: unknown): Promise<void>
  }
  /** Read to the end or cancel to release one of the actor's eight requests. */
  export function fetch(url: string, options?: Omit<RequestOptions, "exactBodyTo">):
    Promise<Omit<Response, "body" | "exactBodyTo"> & { readonly body: Body }>
}
