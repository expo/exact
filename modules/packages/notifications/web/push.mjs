/*local{*/import { implementation as reminders, hasDotSegmentTraversal, validateReminder } from "./notifications.mjs";
/*}else{*//*}local*/
const worker = new URL("../push-worker.js", import.meta.url); // One address for every release.

function refusal(code, message) {
  throw Object.assign(Error(`${code}: ${message}`), {code});
}

/*registration{*/
// The worker's scope is its own directory. serviceWorker.ready would wait
// for a worker controlling the page, possibly an unrelated offline shell.
async function registration(create) {
  const workers = navigator.serviceWorker;
  const scope = new URL(".", worker).href;
  // getRegistration(url) can miss a competing worker during installation.
  const existing = (await workers.getRegistrations()).find(reg => reg.scope === scope);
  if (existing) {
    for (const script of [existing.active, existing.waiting, existing.installing]) {
      if (script && script.scriptURL !== worker.href) {
        refusal("Unavailable", "Another service worker owns the notifications directory");
      }
    }
  } else if (!create) {
    return null;
  }
  const reg = create ? await workers.register(worker) : existing;
  const script = reg.active ?? reg.installing ?? reg.waiting;
  while (script?.state !== "activated") {
    if (!script || script.state === "redundant") refusal("Unavailable", "The push worker failed to install");
    await new Promise(resolve => script.addEventListener("statechange", resolve, {once: true}));
  }
  return reg;
}

// One call at a time.
function turns() {
  let last = Promise.resolve();
  return run => {
    const call = last.then(run);
    last = call.catch(() => {});
    return call;
  };
}
/*}else{*//*}registration*/

/*status{*/
function notificationStatus() {
  const permission = globalThis.Notification?.permission;
  return {
    available: permission !== undefined,
    state: permission === "default" ? "prompt" : permission ?? "denied",
  };
}
/*}else{*//*}status*/

/*push{*/
async function managerFor(create) {
  const reg = await registration(create);
  if (!reg) return null;
  if (!reg.pushManager) refusal("Unavailable", "The browser does not support Web Push");
  return reg.pushManager;
}

function subscription(sub) {
  if (!sub) return null;
  const token = JSON.stringify(sub);
  if (new TextEncoder().encode(token).length > 4096) refusal("Unavailable", "Push token exceeds 4096 bytes");
  return {token, apnsEnvironment: null, provider: null};
}

function requirePush() {
  if (!globalThis.navigator?.serviceWorker || !globalThis.PushManager || !globalThis.Notification) {
    refusal("Unavailable", "Use a secure context with Web Push support");
  }
}
/*}else{*//*}push*/

export function implementation(context) {
  /*local{*/const local = reminders(context);
  /*}else{*//*}local*/
  let destroyed = false;/*events{*/
  const stops = new Set();/*}else{*//*}events*//*push{*/
  // A person can turn push off again while the browser still asks.
  const inTurn = turns();/*}else{*//*}push*//*route{*/
  // The page and the worker show reminders with one id. The later call replaces the earlier one.
  const remind = turns();/*}else{*//*}route*/
  function active(signal) {
    if (destroyed || signal?.aborted) refusal("Cancelled", "The call or its notification session ended");
  }

  return {
    /*local{*/...local,
    /*}else{*//*}local*/
    /*status{*/notificationStatus,
    /*}else{*//*}status*/
    /*permission{*/async requestNotificationPermission(_, signal) {
      active(signal);
      if (!globalThis.Notification) refusal("Unavailable", "Use a secure context with notifications");
      if (globalThis.navigator?.userActivation?.isActive === false || globalThis.document?.hidden) {
        refusal("PermissionDenied", "Ask from a button press");
      }
      if (Notification.permission === "default") {
        await Notification.requestPermission();
        active(signal);
      }
      return notificationStatus();
    },
    /*}else{*//*}permission*/
    /*route{*/scheduleLocal: (args, signal) => remind(async () => {
      active(signal);
      const tag = "exact.app." + args.id;
      if (args.tapUrl == null) {
        const shown = await local.scheduleLocal(args, signal);
        // A browser that blocks workers shows no reminder with a path.
        const reg = await navigator.serviceWorker?.getRegistration(new URL(".", worker)).catch(() => {});
        for (const note of await reg?.getNotifications({tag}) ?? []) note.close();
        return shown;
      }
      validateReminder(args);
      const path = args.tapUrl;
      if (!path.startsWith("/") || path.startsWith("//") || /[\x00-\x1f\x7f\\\s]/.test(path) ||
          new TextEncoder().encode(path).length > 2048 || hasDotSegmentTraversal(path.split(/[?#]/)[0])) {
        refusal("InvalidArgument", "Use a local path for tapUrl");
      }
      if (!navigator.serviceWorker || !globalThis.Notification) {
        refusal("Unavailable", "A reminder with a path needs service worker notifications");
      }
      if (args.requestPermission && Notification.permission === "default" &&
          navigator.userActivation?.isActive !== false && !document.hidden) {
        await Notification.requestPermission();
        active(signal);
      }
      if (Notification.permission !== "granted") refusal("PermissionDenied", "Allow notifications in site settings");
      const reg = await registration(true);
      active(signal);
      const navigate = new URL("../.." + path, worker).href;
      await reg.showNotification(args.title, {
        body: args.body ?? "", tag, data: {local: true, navigate},
      });
      if (!destroyed) local.cancelLocal(args);
    }),
    /*}else{*//*}route*/
    /*push{*/pushSubscription: (_, signal) => inTurn(async () => {
      active(signal);
      requirePush();
      const manager = await managerFor(false);
      const sub = await manager?.getSubscription();
      active(signal);
      return subscription(sub);
    }),
    subscribePush: (_, signal) => inTurn(async () => {
      active(signal);
      requirePush();
      const applicationServerKey = context.config["web.vapidPublicKey"];
      let permission = Notification.permission;
      if (permission === "default" && navigator.userActivation?.isActive !== false) {
        permission = await Notification.requestPermission();
      }
      active(signal);
      if (permission !== "granted") refusal("PermissionDenied", "Allow notifications in site settings");
      const manager = await managerFor(true);
      active(signal);
      try {
        const sub = await manager.subscribe({userVisibleOnly: true, applicationServerKey});
        active();
        return subscription(sub);
      } catch (error) {
        if (error.name === "NotAllowedError") refusal("PermissionDenied", error.message);
        if (error.name === "InvalidAccessError") refusal("InvalidVapidKey", error.message);
        throw error;
      }
    }),
    unsubscribePush: () => inTurn(async () => {
      active();
      requirePush();
      const manager = await managerFor(false);
      const sub = await manager?.getSubscription();
      active();
      if (!sub || !await sub.unsubscribe()) refusal("NotSubscribed", "No active push subscription");
    }),
    /*}else{*//*}push*/
    /*events{*/async *pushEvents({signal}) {
      active();
      const channel = new BroadcastChannel(worker.href);
      const pending = [];
      let wake, overflow = false;
      const stop = () => {
        if (!stops.delete(stop)) return;
        signal.removeEventListener("abort", stop);
        channel.close();
        wake?.();
      };
      stops.add(stop);
      signal.addEventListener("abort", stop, {once: true});
      channel.onmessage = ({data}) => {
        if (pending.length === 128) {
          overflow = true;
          return stop();
        }
        pending.push(data);
        wake?.();
      };
      try {
        while (!destroyed && !signal.aborted) {
          if (overflow) throw Error("OverflowError");
          if (pending.length) yield pending.shift();
          else await new Promise(resolve => { wake = resolve; });
        }
      } finally {
        stop();
      }
    },
    /*}else{*//*}events*/
    destroy() {
      destroyed = true;/*events{*/
      for (const stop of stops) stop();/*}else{*//*}events*/
      /*local{*/return local.destroy();/*}else{*//*}local*/
    },
  };
}
