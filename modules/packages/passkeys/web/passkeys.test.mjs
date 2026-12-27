import { expect, test } from "bun:test";
import { implementation } from "./passkeys.mjs";

function probe(PublicKeyCredential) {
  const root = {ownerDocument: {defaultView: {PublicKeyCredential}}};
  return implementation({root}).getClientCapabilities();
}

test("an explicit false survives a conflicting legacy probe", async () => {
  expect(await probe({
    getClientCapabilities: async () => ({userVerifyingPlatformAuthenticator: false}),
    isUserVerifyingPlatformAuthenticatorAvailable: async () => true,
  })).toEqual({deviceSecure: null, preparationError: null, providerConfigured: null, userVerifyingPlatformAuthenticator: false});
});

test("older browsers can report the authenticator independently", async () => {
  for (const getClientCapabilities of [undefined, async () => ({}), async () => { throw Error(); }]) {
    const answer = await probe({getClientCapabilities, isUserVerifyingPlatformAuthenticatorAvailable: async () => true});
    expect(answer.userVerifyingPlatformAuthenticator).toBe(true);
  }
});

test("an absent or refused probe leaves every fact unknown", async () => {
  for (const client of [undefined, {isUserVerifyingPlatformAuthenticatorAvailable: async () => { throw Error(); }}]) {
    expect(await probe(client)).toEqual({deviceSecure: null, preparationError: null, providerConfigured: null, userVerifyingPlatformAuthenticator: null});
  }
});

const details = {rpId: "example.org", userId: "AQID", name: "new-login", displayName: "New name"};

function update(client, args = details) {
  const root = {ownerDocument: {defaultView: {PublicKeyCredential: client}}};
  return implementation({root}).signalCurrentUserDetails(args);
}

test("signal both names without a sheet or a claim that the account changed", async () => {
  const sent = [];
  const client = {async signalCurrentUserDetails(request) { sent.push(request); }};
  expect(await update(client)).toEqual({status: "submitted"});
  expect(await update(client, {...details, displayName: null})).toEqual({status: "unknown"});
  expect(sent).toEqual([details]);
});

test("a missing signal API and a rejected signal are different", async () => {
  expect(await update({})).toEqual({status: "unknown"});
  expect(await update({async signalCurrentUserDetails() { throw Error(details.name); }}))
    .toEqual({status: "refused"});
});
