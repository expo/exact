declare module "exact:http" {
  export interface RequestOptions {
    method?: string;
    /** A header the transport sets itself, such as `host` or `content-length`, is refused. */
    headers?: Record<string, string>;
    body?: string | ArrayBuffer | ArrayBufferView;
    /**
     * An app file to send instead of `body`, or the bytes of it from `start` (0) up to `end`
     * (the end of the file). The host reads it while it sends it. `grants` needs an
     * `fs.read` line that covers the path. A range past the end of the file sends nothing.
     */
    exactBodyFrom?: string | { path: string; start?: number; end?: number };
    /**
     * An `app:/` file path to stream the response body into instead of buffering it in `body`.
     * `grants` needs an `fs.write` line that covers the path.
     */
    exactBodyTo?: string;
  }
  export interface Response {
    readonly status: number;
    /** Lowercase names map to the values reported by the transport, joined with `, `. */
    readonly headers: Readonly<Record<string, string | undefined>>;
    /** Each `Set-Cookie` value on its own, with its attributes. Empty when there is none. */
    readonly setCookies: readonly string[];
    /** The whole body, held in the call's heap. */
    readonly body: ArrayBuffer;
    /** The `app:/` path the response body was streamed into when `exactBodyTo` was set. */
    readonly exactBodyTo?: string;
  }
}
