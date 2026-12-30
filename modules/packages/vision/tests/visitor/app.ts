import { fetch } from "exact:http"
export const grants = "net.fetch https://uploads.example.com\nfs.read app:/tmp/picked"
export function sendPhoto(path: string): number {
  return fetch("https://uploads.example.com/visitor", {
    method: "PUT", headers: {"Content-Type": "image/png"}, exactBodyFrom: path
  }).status
}
