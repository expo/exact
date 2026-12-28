# Receive an incoming call on iOS

[Select a call transport](../../AUTHORING.md#bring-a-call-transport-to-ios)
that requires both `device.calls` and `media.microphone`. Keep those grants
and the microphone purpose. Add `@exact/calls` to the app's packages and
`app.launch` and `device.calls-push` to its grants. Enable Push Notifications
for the app ID and sign a new build with a matching provisioning profile.

Keep one resource on the root component so it can read every event in order.

```contract
use callEvents, CallEvent from "@exact/calls"
component App:
  resource event = callEvents() as shape CallEvent
  view:
    text event.kind
```

Keep the transport in use in the same app. When `event.kind` is `token`,
send `event.token` to your server over an authenticated connection.
It is the hexadecimal VoIP token. An empty token revokes the registration.
Use the APNs environment for the build, push type `voip`, topic
`<bundle id>.voip` and expiration `0`. Send a fresh UUID for every call.

```json
{
  "aps": {},
  "exact-call": {
    "id": "04d6934d-e146-488f-b671-5bb609bfdf29",
    "displayName": "Front desk",
    "video": false
  }
}
```

The host [reports the call to CallKit](https://developer.apple.com/documentation/pushkit/responding-to-voip-notifications-from-pushkit)
inside the PushKit callback. The first window receives the events queued
since launch. Each call event carries `id`, `displayName` and `video`.
An `incoming` event is followed by `decline` or by `answer` and then `end`.
A report failure or provider reset can also end a call before answer.
An invalid UUID, blank name, missing field, nonboolean video value or
duplicate active call produces a separate failed report and no app event.

The queue lives in the launched process. The resource runs when the app
session starts. It does not start media or run app logic on a locked phone
by itself. Test on a signed iPhone with the app process stopped and the
phone locked. Try Answer and End, then Decline on a second call. Check the
event order and IDs when the app opens.
