import { getItem, listKeys, removeItem, setItem } from "local/kv-storage";

export async function saveDraft(key: string, value: string): Promise<boolean> {
  return setItem({ key, value, persistent: false });
}

export async function loadDraft(key: string): Promise<string> {
  return (await getItem({ key, persistent: false })) ?? "";
}

export async function savePreference(key: string, value: string): Promise<boolean> {
  return setItem({ key, value, persistent: true });
}

export async function loadPreference(key: string): Promise<string> {
  return (await getItem({ key, persistent: true })) ?? "";
}

export async function clearPreference(key: string): Promise<boolean> {
  return removeItem({ key, persistent: true });
}

export async function listPreferences(prefix: string): Promise<string[]> {
  return listKeys({ prefix, persistent: true });
}
