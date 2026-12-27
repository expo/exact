/*core{*/
const ENDINGS = {
  // A browser does not say whether the person closed the sheet or has no passkey here.
  NotAllowedError: "cancelled",
  AbortError: "cancelled",
  InvalidStateError: "exists",
  NotSupportedError: "unsupported",
  ConstraintError: "unsupported",
  SecurityError: "refused",
};
const failure = (code, message) => Object.assign(Error(message), {code});
const answer = (status, rest) => ({status, credential: null, prf: null, message: null, ...rest});
const base64url = bytes => bytes ? btoa(String.fromCharCode(...new Uint8Array(bytes)))
  .replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "") : null;

/*}else{*//*}core*/
export function implementation({root}) {
  const doc = root.ownerDocument;
  const win = doc.defaultView;
  /*core{*/
  const supported = () => Boolean(win.PublicKeyCredential?.parseCreationOptionsFromJSON);
  let open = null;

  async function ceremony(method, parse, args, signal) {
    const {options} = args;
    let wanted, publicKey;
    try {
      const json = JSON.parse(options);
      const prf = json.extensions?.prf;
      if (method === "create" && prf?.evalByCredential) throw Error();
      wanted = prf && (method === "create" || prf.eval || Object.keys(prf.evalByCredential ?? {}).length > 0);
      if (supported()) publicKey = win.PublicKeyCredential[parse](json);
    } catch {
      throw failure("invalidArgument", "Pass the text of the server's WebAuthn options.");
    }
    if (!publicKey) return answer("unsupported");
    if (doc.hidden || win.navigator.userActivation?.isActive === false) throw Error("A press has to start this.");
    if (open) throw failure("busy", "Another passkey request is open.");
    const mine = open = new AbortController();
    const cancel = () => mine.abort();
    signal?.addEventListener("abort", cancel, {once: true});
    let made;
    try {
      if (signal?.aborted) cancel();
      const request = {publicKey, signal: mine.signal};
      /*immediate{*/
      if (method === "get" && args.preferImmediatelyAvailableCredentials === true) {
        // Unsupported dictionary members are silently ignored by browsers.
        let capabilities;
        try {
          capabilities = await win.PublicKeyCredential.getClientCapabilities();
        } catch {
          return answer("unsupported");
        }
        if (capabilities.immediateGet !== true) return answer("unsupported");
        request.uiMode = "immediate";
      }
      /*}else{*//*}immediate*/
      if (mine.signal.aborted) throw Error("Cancelled");
      made = await win.navigator.credentials[method](request);
    } catch (error) {
      if (mine.signal.aborted) throw Error("Cancelled");
      // The browser found a value that parsed but means nothing, such as a wrong key of evalByCredential.
      if (error.name === "SyntaxError" || error.name === "TypeError") throw failure("invalidArgument", error.message);
      const status = ENDINGS[error.name];
      if (!status) throw error;
      return answer(status, {message: status === "refused" ? error.message : null});
    } finally {
      signal?.removeEventListener("abort", cancel);
      open = null;
    }
    const credential = made.toJSON();
    const output = made.getClientExtensionResults().prf;
    // The app posts the credential to its server, which must not learn the outputs (WebAuthn 10.1.4).
    const extensions = credential.clientExtensionResults;
    if (extensions?.prf) extensions.prf = {enabled: extensions.prf.enabled};
    return answer("completed", {
      credential: JSON.stringify(credential),
      prf: wanted ? {
        enabled: Boolean(output?.enabled ?? output?.results),
        first: base64url(output?.results?.first),
        second: base64url(output?.results?.second),
      } : null,
    });
  }

  /*}else{*//*}core*/
  return {
    /*details{*/
    async signalCurrentUserDetails({rpId, userId, name, displayName}) {
      const client = win.PublicKeyCredential;
      if (!client?.signalCurrentUserDetails || displayName == null) return {status: "unknown"};
      try {
        await client.signalCurrentUserDetails({rpId, userId, name, displayName});
        return {status: "submitted"};
      } catch {
        return {status: "refused"};
      }
    },
    /*}else{*//*}details*/
    /*capabilities{*/
    async getClientCapabilities() {
      const client = win.PublicKeyCredential;
      let available;
      try {
        available = (await client?.getClientCapabilities?.())?.userVerifyingPlatformAuthenticator;
      } catch {
        // The older probe may still be available.
      }
      if (typeof available !== "boolean") {
        try {
          available = await client?.isUserVerifyingPlatformAuthenticatorAvailable?.();
        } catch {
          available = null;
        }
      }
      return {
        deviceSecure: null,
        providerConfigured: null,
        preparationError: null,
        userVerifyingPlatformAuthenticator: typeof available === "boolean" ? available : null,
      };
    },
    /*}else{*//*}capabilities*/
    /*core{*/
    isSupported: async () => supported(),
    create: (args, signal) => ceremony("create", "parseCreationOptionsFromJSON", args, signal),
    get: (args, signal) => ceremony("get", "parseRequestOptionsFromJSON", args, signal),
    destroy: () => open?.abort(),
    /*}else{*//*}core*/
  };
}
