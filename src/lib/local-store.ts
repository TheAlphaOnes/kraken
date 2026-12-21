/** Keeps larger values than localStorage can, such as notes with pictures. */
const STORE = "values";

let database: Promise<IDBDatabase> | null = null;

function result<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

function openDatabase(): Promise<IDBDatabase> {
  const request = indexedDB.open("kraken", 1);
  request.onupgradeneeded = () => request.result.createObjectStore(STORE);
  return result(request);
}

async function store(mode: IDBTransactionMode): Promise<IDBObjectStore> {
  database ??= openDatabase();
  return (await database).transaction(STORE, mode).objectStore(STORE);
}

export async function readValue<T>(key: string): Promise<T | undefined> {
  return result<T | undefined>((await store("readonly")).get(key));
}

export async function writeValue(key: string, value: unknown): Promise<void> {
  await result((await store("readwrite")).put(value, key));
}
