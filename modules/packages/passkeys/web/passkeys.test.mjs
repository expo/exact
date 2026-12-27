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
