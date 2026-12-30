# Receive an incoming call on iOS

[Select a call transport](../../AUTHORING.md#bring-a-call-transport-to-ios)
that requires both `device.calls` and `media.microphone`. Keep those grants
and the microphone purpose. Add `@exact/calls` to the app's packages and
`app.launch` and `device.calls-push` to its grants. Enable Push Notifications
for the app ID and sign a new build with a matching provisioning profile.

Keep one resource on the root component. In the
[example transport](tests/ios/modules/transport/module.contract),
`signalCall` is an asynchronous operation that takes the call ID and kind.
Use it to start signaling on `answer`, reject the call on `decline` and release
media on `end`. Key the task on both fields so two incoming calls with
different IDs each reach the transport.

```contract
use callEvents, CallEvent from "@exact/calls"
use signalCall from "local/transport"

component App:
  resource event = callEvents() as shape CallEvent
  task follow when event.id != "" key=`${event.id}/${event.kind}`:
    change(forward)
  action forward:
    signalCall(id=event.id, kind=event.kind)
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
inside the PushKit callback. In a standalone app, the first valid call
starts a session at `/` if no window has opened. The first window takes
over that session and its subscription. If the session fails to open, the
host logs the failure and ends the call as failed once CallKit accepts it.
Apps with local or account collections and Canvas apps open their session
with the first scene. Their events stay queued until then.

Before the first scene, use a Contract action that calls the Swift module
directly, as above. Make any network request in that module. The carriers
for `app.ts`, app Rust queries and Contract HTTP requests start with the
scene. Wait for CallKit to activate audio before starting the microphone.
[Forward activation and deactivation](../../AUTHORING.md#bring-a-call-transport-to-ios)
to the media engine.

Each call event carries `id`, `displayName` and `video`.
An `incoming` event is followed by `decline` or by `answer` and then `end`.
A report failure or provider reset can also end a call before answer.
An invalid UUID, blank name, missing field, nonboolean video value or
duplicate active call produces a separate failed report and no app event.

Only one window can read `callEvents`. Another window or a second
subscription gets `busy`. After cancellation, the first window can
subscribe again and read the next queued event.

The queue holds 32 events, including space reserved for each active
call's remaining actions and one slot for a token. When full, a new token
supersedes the last unread token. If there is no room for a new call
and its actions, the host still reports it to CallKit and immediately
ends it as failed. The app receives no events for that call.

The queue lives in the launched process. Test on a signed iPhone with the
app process stopped and the phone locked. Try Answer and End, then Decline
on a second call. Check on your server that each action arrived once with
the expected ID before unlocking. Open the app and check that no action
runs again.
