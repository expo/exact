# Sockets & Streaming Bench (LLP 1279 Step 5b)

Self-contained release app for iPhone and Android measuring and verifying Step 5b capabilities:

1. **Verify All** — streaming HTTP response + >300 response headers, streaming request body (`body_channel`), byte-range direct file upload (`body_file_range`), direct staged file download (`save_to_file`), background transfer (`background_download`), WebSocket custom header + subprotocol + echo + close code 4001, and loopback TCP & UDP (`std::net` + `blocking`).
2. **1 GB Download** — streams 1 GiB chunk-by-chunk via `http::get(...).open()`, reporting elapsed seconds, MiB/s, and peak RSS.
3. **1 GB Upload** — streams 1 GiB via `http::put(...).body_channel_len(1 GiB)`, reporting elapsed seconds, MiB/s, and peak RSS.
4. **10,000 Small WebSocket Messages Each Way** — pipelines 10,000 round-trip messages over `socket::connect`, reporting wall time, rate, and peak RSS.
5. **100 Open WebSockets** — opens 100 simultaneous WebSockets, exchanges a message on every socket, and reports connect time, total time, and peak RSS.
6. **Latency & 200 Concurrent Requests** — measures single-request median latency (20 sequential requests), 200 concurrent 1-byte requests, and 200 concurrent 300 ms HTTP/1.1 requests.

Point **Server URL** at `http://127.0.0.1:18440` (embedded loopback server, zero setup) or at a local HTTPS/H2 + WSS server (e.g. `https://<host-ip>:8443`).

## Build

```sh
# Unsigned iPhone arm64 release (.app)
cargo run --offline -p exact-apple-tool -- build device core --app app-library/sockets-bench/app.contract

# Android release APK
(cd app-library/sockets-bench && exact build android --release)
```
